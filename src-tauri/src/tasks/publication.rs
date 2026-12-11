//! Local Skill publication. Callers own preparation, backups and task lifetime.
use super::{expert_packs, install::InstallTarget, uninstall::UninstallPlan};
use crate::tr;
use crate::{
    baseline::{BaselineStore, fingerprint_folder},
    error::AppError,
    expert_packs::records::{Records as PackRecords, WorkflowInstallation},
    inventory::AttachmentMode,
    marketplace::records::{Installation, Records as MarketplaceRecords},
    paths::AppPaths,
    scope_layout::ScopeLayout,
};
use std::{fs, io, os::unix::fs::MetadataExt, path::Path};

/// Confirmed local facts shared by marketplace installation and update.
#[derive(Debug, Clone)]
pub(crate) struct Plan {
    pub name: String,
    pub coordinate: crate::marketplace::Coordinate,
    pub layout: ScopeLayout,
    pub targets: Vec<InstallTarget>,
    pub previous: Option<Installation>,
    pub previous_paths: Option<UninstallPlan>,
    pub previous_fingerprint: Option<String>,
}

/// Source adapters supply staging checks and records; publication owns local
/// revalidation, replacement, baselines and Agent attachments.
pub(super) trait MarketplaceInstallation {
    fn publication(&self) -> &Plan;
    fn check_staged(&self) -> Result<(), AppError>;
    fn installation(&self, content_hash: String) -> Installation;
}

pub(super) fn check(
    paths: &AppPaths,
    layout: &ScopeLayout,
    source: &dyn MarketplaceInstallation,
) -> Result<(), AppError> {
    source.check_staged()?;
    let plan = source.publication();
    layout.ensure_mutation_ready()?;
    layout.lock()?;
    if MarketplaceRecords::read(&layout.lock_path)?
        .skills
        .values()
        .any(|record| record.coordinate == plan.coordinate && record.name != plan.name)
    {
        return Err(AppError::skill_conflict(
            &plan.name,
            tr!("task.publish.already_installed"),
        ));
    }
    if layout.scope != plan.layout.scope
        || layout.root != plan.layout.root
        || layout.project.as_ref().map(|p| &p.check_revision)
            != plan.layout.project.as_ref().map(|p| &p.check_revision)
    {
        return Err(AppError::batch_target_changed(
            tr!("task.publish.project_dir_changed"),
        ));
    }
    if MarketplaceRecords::read(&layout.lock_path)?
        .skills
        .get(&plan.name)
        != plan.previous.as_ref()
    {
        return Err(AppError::cli_command_changed());
    }
    if let Some(previous) = &plan.previous_paths {
        let current =
            super::uninstall::plan_uninstall(paths, layout, &layout.scope.skill_id(&plan.name))?;
        if &current != previous
            || Some(
                fingerprint_folder(&layout.canonical_dir.join(&plan.name))
                    .map_err(AppError::skill_fingerprint_failed)?
                    .content_hash,
            ) != plan.previous_fingerprint
        {
            return Err(AppError::batch_target_changed(
                tr!("task.publish.local_changed"),
            ));
        }
    } else if let Some(error) =
        super::install::conflicts_for(paths, layout, &[plan.name.clone()], None)?
    {
        return Err(error);
    }
    let ids = plan
        .targets
        .iter()
        .map(|t| t.id.clone())
        .collect::<Vec<_>>();
    // Updates may retain attachments to agents no longer detected. Their
    // concrete path state is validated by the captured uninstall plan.
    if plan.previous.is_none() {
        let (_, targets) = super::install::validate_selected_agents(paths, layout, &ids)?;
        if targets != plan.targets {
            return Err(AppError::cli_command_changed());
        }
        let located = crate::inventory::LocatedSkill {
            primary_path: Some(layout.canonical_dir.join(&plan.name)),
            name: plan.name.clone(),
            management: crate::inventory::ManagementState::Managed,
            canonical_path: Some(layout.canonical_dir.join(&plan.name)),
            lock_entry: Some(source.installation(String::new()).entry()),
            attachments: vec![],
        };
        let agents = if layout.is_global() {
            layout.agents.clone()
        } else {
            layout.install_targets(&crate::inventory::detected_agent_dirs(paths))
        };
        for target in plan
            .targets
            .iter()
            .filter(|t| t.needs_attachment(&layout.canonical_dir))
        {
            crate::attachment_target::resolve_publication_attach(
                &layout.canonical_dir,
                &located,
                &agents,
                &target.id,
                crate::attachment_target::TargetContext::for_layout(layout),
                false,
            )?;
        }
    }
    if let Some(root) = layout.project_root() {
        crate::project_path::resolve(
            &layout.canonical_dir,
            root,
            crate::project_path::Existence::AllowMissing,
        )
        .map_err(|e| AppError::path_invalid(format!("{e:?}")))?;
    }
    if fs::symlink_metadata(&layout.canonical_dir).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(AppError::path_invalid(tr!("task.expert.canonical_symlink")));
    }
    Ok(())
}

pub(super) enum Publication<'a> {
    Marketplace {
        plan: &'a dyn MarketplaceInstallation,
        root: &'a Path,
    },
    Workflow {
        plan: &'a expert_packs::Plan,
        unit: &'a expert_packs::Unit,
    },
}

#[derive(Debug)]
pub(super) struct Outcome {
    pub result: Result<(), AppError>,
    pub warnings: Vec<AppError>,
}

impl From<Result<(), AppError>> for Outcome {
    fn from(result: Result<(), AppError>) -> Self {
        Self {
            result,
            warnings: vec![],
        }
    }
}

pub(super) fn publish(paths: &AppPaths, publication: Publication<'_>) -> Outcome {
    let mut warnings = vec![];
    let result = publish_inner(paths, &publication, &mut warnings);
    Outcome { result, warnings }
}

fn publish_inner(
    paths: &AppPaths,
    publication: &Publication<'_>,
    warnings: &mut Vec<AppError>,
) -> Result<(), AppError> {
    let (layout, name, targets, prefix) = match publication {
        Publication::Marketplace { plan, .. } => {
            let registry = crate::projects::ProjectRegistry::new(paths.clone());
            let layout =
                ScopeLayout::resolve_detected(paths, &registry, &plan.publication().layout.scope)?;
            check(paths, &layout, *plan)?;
            (
                layout,
                plan.publication().name.as_str(),
                plan.publication().targets.as_slice(),
                ".marketplace-",
            )
        }
        Publication::Workflow { plan, unit } => {
            // Reused workflows need only their missing attachments; their
            // independent source record and baseline must not be rewritten.
            if unit.expected.is_some() {
                return attach(paths, &plan.layout, &unit.name, &plan.targets, &|| {
                    plan.check_scope(&plan.layout)
                });
            }
            (
                plan.layout.clone(),
                unit.name.as_str(),
                plan.targets.as_slice(),
                ".pack-",
            )
        }
    };
    fs::create_dir_all(&layout.canonical_dir)
        .map_err(|e| AppError::verify_failed(e.to_string()))?;
    // Prepare on the target volume before replacing anything. No-overwrite
    // renames retain the existing publication and backup recovery semantics.
    let stage = tempfile::Builder::new()
        .prefix(prefix)
        .tempdir_in(&layout.canonical_dir)
        .map_err(|e| AppError::verify_failed(e.to_string()))?;
    let candidate = stage.path().join("candidate");
    match publication {
        Publication::Marketplace { root, .. } => crate::backup::copy_tree(root, &candidate),
        Publication::Workflow { plan, .. } => fs::create_dir(&candidate).and_then(|()| {
            fs::write(
                candidate.join("SKILL.md"),
                &plan.snapshot.installed_workflow,
            )
        }),
    }
    .map_err(|e| AppError::verify_failed(e.to_string()))?;

    let canonical = layout.canonical_dir.join(name);
    let previous = stage.path().join("previous");
    let replacement = match publication {
        Publication::Marketplace { plan, .. } => {
            let replacement = if plan.publication().previous.is_some() {
                let metadata = fs::symlink_metadata(&candidate)
                    .map_err(|e| AppError::verify_failed(e.to_string()))?;
                let fingerprint = fingerprint_folder(&candidate)
                    .map_err(AppError::skill_fingerprint_failed)?;
                Some((metadata, fingerprint.content_hash))
            } else {
                None
            };
            check(paths, &layout, *plan)?;
            if replacement.is_some() {
                crate::fsutil::rename_directory_new(&canonical, &previous)
                    .map_err(|e| AppError::verify_failed(e.to_string()))?;
            }
            replacement
        }
        Publication::Workflow { plan, unit } => {
            plan.check_unit(paths, &layout, unit)?;
            None
        }
    };
    let mut promoted = false;
    let committed = (|| {
        crate::fsutil::rename_directory_new(&candidate, &canonical)
            .map_err(|e| AppError::verify_failed(e.to_string()))?;
        promoted = true;
        let fingerprint = fingerprint_folder(&canonical).map_err(AppError::skill_fingerprint_failed)?;
        let installed = match publication {
            Publication::Marketplace { plan, .. } => {
                let installed = plan.installation(fingerprint.content_hash.clone());
                let mut records = MarketplaceRecords::read(&layout.lock_path)?;
                if records.skills.get(name) != plan.publication().previous.as_ref() {
                    return Err(AppError::verify_failed(tr!("task.publish.record_changed")));
                }
                records.skills.insert(name.into(), installed.clone());
                records.save(&layout.lock_path)?;
                Some(installed)
            }
            Publication::Workflow { plan, .. } => {
                let mut records = PackRecords::read(&layout.lock_path)?;
                records.workflows.insert(
                    name.into(),
                    WorkflowInstallation {
                        name: name.into(),
                        slug: plan.snapshot.slug.clone(),
                        markdown: plan.snapshot.installed_workflow.clone(),
                        content_hash: fingerprint.content_hash.clone(),
                        installed_at: httpdate::fmt_http_date(std::time::SystemTime::now()),
                    },
                );
                records.save(&layout.lock_path)?;
                None
            }
        };
        Ok((fingerprint, installed))
    })();
    let (fingerprint, installed) = match committed {
        Ok(result) => result,
        Err(error) => {
            if let Some((metadata, hash)) = &replacement
                && let Err(restore_error) = restore_previous(
                    &canonical,
                    &candidate,
                    &previous,
                    promoted.then_some((metadata, hash.as_str())),
                )
            {
                let recovery = stage.keep().join("previous");
                warnings.push(AppError::verify_failed(tr!(
                    "task.publish.restore_failed",
                    path = recovery.display(),
                    error = restore_error
                )));
            }
            return Err(error);
        }
    };
    // Baselines describe the published content even if attachments later fail.
    // A warning survives any subsequent terminal failure in the same outcome.
    if let Err(error) =
        BaselineStore::for_scope(paths, &layout.scope).record(name, &canonical, &fingerprint, true)
    {
        warnings.push(crate::baseline::write_warning(error));
    }

    if let Publication::Marketplace { plan, .. } = publication
        && let Some(previous) = plan.publication().previous_paths.as_ref()
    {
        for attachment in &previous.attachments {
            if attachment.mode == AttachmentMode::Copy {
                fs::remove_dir_all(&attachment.path)
                    .map_err(|e| AppError::agent_attach_failed(e.to_string()))?;
            }
        }
    }
    // The old-installation checks above cannot run after its source record has
    // changed. Attachments retain each caller's narrower write-time guard.
    attach(paths, &layout, name, targets, &|| match publication {
        Publication::Marketplace { .. } => layout.ensure_mutation_ready(),
        Publication::Workflow { plan, .. } => plan.check_scope(&layout),
    })?;
    if let Some(installed) = installed
        && (MarketplaceRecords::read(&layout.lock_path)?
            .skills
            .get(name)
            != Some(&installed)
            || crate::marketplace::original_name(
                &fs::read_to_string(canonical.join("SKILL.md"))
                    .map_err(|e| AppError::verify_failed(e.to_string()))?,
            )? != name)
    {
        return Err(AppError::verify_failed(tr!("task.publish.verify_failed")));
    }
    Ok(())
}

fn restore_previous(
    canonical: &Path,
    candidate: &Path,
    previous: &Path,
    promoted: Option<(&fs::Metadata, &str)>,
) -> io::Result<()> {
    if let Some((expected, hash)) = promoted {
        let current = fs::symlink_metadata(canonical)?;
        if !current.is_dir()
            || (current.dev(), current.ino()) != (expected.dev(), expected.ino())
            || fingerprint_folder(canonical)?.content_hash != hash
        {
            return Err(io::Error::other(tr!("task.publish.promoted_changed")));
        }
        crate::fsutil::rename_directory_new(canonical, candidate)?;
    }
    crate::fsutil::rename_directory_new(previous, canonical)
}

pub(super) fn attach(
    paths: &AppPaths,
    layout: &ScopeLayout,
    name: &str,
    targets: &[InstallTarget],
    before_write: &dyn Fn() -> Result<(), AppError>,
) -> Result<(), AppError> {
    let canonical = layout.canonical_dir.join(name);
    for target in targets
        .iter()
        .filter(|t| t.needs_attachment(&layout.canonical_dir))
    {
        let destination = target.skills_dir.join(name);
        if fs::symlink_metadata(&destination).is_ok_and(|m| m.file_type().is_symlink())
            && fs::canonicalize(&destination).ok() == fs::canonicalize(&canonical).ok()
        {
            continue;
        }
        crate::attach::attach_publication_checked(
            paths,
            layout,
            &layout.scope.skill_id(name),
            &target.id,
            before_write,
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
