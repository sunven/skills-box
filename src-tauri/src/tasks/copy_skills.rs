//! Copy a Skill's current content into its destination Scope.
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use super::batch::{
    BatchAction, BatchPlan, BatchPreview, BatchRequest, BatchTarget, PlannedTarget,
};
use crate::attachment_target::{self, TargetContext};
use crate::baseline::{BaselineStore, LocalModification};
use crate::error::AppError;
use crate::inventory::{self, AgentDir, AttachmentMode, LocatedSkill, ManagementState};
use crate::lock::LockEntry;
use crate::paths::AppPaths;
use crate::project_path::{self, Existence};
use crate::projects::ProjectRegistry;
use crate::scope_layout::ScopeLayout;
use crate::tr;
use crate::update::content_hash::HashVersion;

#[derive(Debug, Clone)]
pub struct CopyPlan {
    pub layout: ScopeLayout,
    destination_paths: DestinationPaths,
    root_identity: String,
    source_root_identity: String,
    project_hash_version: Option<HashVersion>,
    timestamp: Option<String>,
    skills: BTreeMap<String, CopySkill>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct DestinationPaths {
    canonical_dir: PathBuf,
    lock_path: PathBuf,
}

#[derive(Debug, Clone)]
struct CopySkill {
    source: PathBuf,
    source_identity: String,
    content: String,
    destination: PathBuf,
    physical_destination: PathBuf,
    entry: Option<LockEntry>,
    destination_entry: Option<LockEntry>,
    destination_identity: Option<String>,
    existed: bool,
}

pub fn plan(
    paths: &AppPaths,
    source: &ScopeLayout,
    request: BatchRequest,
    id: String,
    original: Option<&CopyPlan>,
) -> Result<BatchPlan, AppError> {
    let detected = inventory::detected_agent_dirs(paths);
    let layout = match request.action {
        BatchAction::CopyToProject if source.is_global() => {
            let root = request
                .project_root
                .as_deref()
                .ok_or_else(|| AppError::project_invalid_root(tr!("task.copy.project_required")))?;
            let pending = original.and_then(|copy| copy.layout.project.as_ref());
            let project = ProjectRegistry::new(paths.clone()).preview_root(root, pending)?;
            ScopeLayout::project(paths, project)
        }
        BatchAction::CopyToGlobal if !source.is_global() && request.project_root.is_none() => {
            ScopeLayout::global(paths, detected.clone())
        }
        BatchAction::CopyToGlobal => {
            return Err(AppError::path_invalid(tr!("task.copy.project_only")));
        }
        _ => return Err(AppError::path_invalid(tr!("task.copy.global_only"))),
    };
    if request.skill_ids.is_empty() || request.skill_ids.len() > 10_000 {
        return Err(AppError::skill_invalid_name(tr!(
            "task.copy.skill_required"
        )));
    }
    if request.agent_ids.len() > 200
        || request.agent_ids.iter().collect::<HashSet<_>>().len() != request.agent_ids.len()
    {
        return Err(AppError::skill_invalid_name(tr!(
            "task.copy.agents_invalid"
        )));
    }
    let destination_paths = destination_paths(&layout, source)?;
    let source_catalog = source.catalog(paths)?;
    let destination_catalog = layout.catalog(paths)?;
    let project_hash_version = project_hash_version(&layout)?;
    let timestamp = layout.is_global().then(|| {
        original
            .and_then(|copy| copy.timestamp.clone())
            .unwrap_or_else(|| {
                chrono::DateTime::<chrono::Utc>::from(std::time::SystemTime::now())
                    .to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
            })
    });
    let agents = layout.install_targets(&detected);
    let mut skills = BTreeMap::new();
    let mut targets = Vec::new();
    let mut seen = HashSet::new();
    for skill_id in &request.skill_ids {
        let name = source.scope.parse_skill_id(skill_id)?;
        super::install::validate_skill_name(name)?;
        if !seen.insert(name) {
            return Err(AppError::skill_invalid_name(tr!(
                "task.copy.skill_duplicate"
            )));
        }
        let mut local = LocalModification::Unknown;
        let inspected: Result<CopySkill, AppError> = (|| {
            let located = inventory::locate_in_catalog(&source_catalog, name)
                .ok_or_else(|| AppError::batch_target_changed(tr!("task.copy.skill_missing")))?;
            let directory_name = located.directory_name();
            let destination_entry = destination_catalog.lock.get(name).cloned();
            if directory_is_reserved(&destination_catalog.lock, name, &directory_name) {
                return Err(AppError::batch_target_changed(tr!(
                    "task.copy.name_conflict"
                )));
            }
            let destination_skill = inventory::locate_in_catalog(&destination_catalog, name);
            let destination = if layout.is_global() {
                destination_skill
                    .as_ref()
                    .and_then(|skill| skill.canonical_path.clone())
                    .unwrap_or_else(|| layout.canonical_dir.join(&directory_name))
            } else {
                layout.canonical_dir.join(&directory_name)
            };
            let existed = match fs::symlink_metadata(&destination) {
                Ok(metadata) => {
                    if layout.is_global() && metadata.file_type().is_symlink() {
                        return Err(AppError::batch_target_changed(tr!(
                            "task.copy.destination_link"
                        )));
                    }
                    if layout.is_global()
                        && destination_skill
                            .as_ref()
                            .is_none_or(|skill| skill.canonical_path.is_none())
                    {
                        return Err(AppError::batch_target_changed(tr!(
                            "task.copy.name_conflict"
                        )));
                    }
                    true
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => false,
                Err(error) => return Err(AppError::path_invalid(error.to_string())),
            };
            let physical_destination = ensure_inside(&layout, &destination)?;
            let (source_path, content) = source_content(source, &located, &physical_destination)?;
            let fingerprint = crate::baseline::fingerprint_folder(&source_path)
                .map_err(AppError::skill_fingerprint_failed)?;
            if let Some(baseline) = BaselineStore::for_scope(paths, &source.scope).load(name)
                && baseline.path == source_path.to_string_lossy()
            {
                local = if baseline.content_hash != fingerprint.content_hash {
                    LocalModification::Modified
                } else if baseline.verified {
                    LocalModification::Clean
                } else {
                    LocalModification::Unknown
                };
            }
            if existed {
                if tree_fingerprint(&destination, TreeCheck::Existing)? != content {
                    return Err(AppError::batch_target_changed(tr!(
                        "task.copy.name_conflict"
                    )));
                }
            } else if destination_entry.is_some() {
                return Err(AppError::batch_target_changed(tr!(
                    "task.copy.record_conflict"
                )));
            } else if destination_skill.is_some()
                || (layout.is_global()
                    && agent_copy_exists(&destination_catalog, name, &directory_name))
            {
                return Err(AppError::batch_target_changed(tr!(
                    "task.copy.agent_conflict"
                )));
            }
            let mut entry = located.lock_entry;
            if !existed && let Some(entry) = &mut entry {
                entry.installed_at = timestamp.clone();
                entry.updated_at = timestamp.clone();
                entry.plugin_name = None;
                entry.source_base_url = None;
                entry.well_known_digest = None;
                entry.skill_folder_hash =
                    comparable_hash(&source_path, project_hash_version, entry)?;
            }
            Ok(CopySkill {
                source_identity: identity(&source_path)?,
                source: source_path,
                content,
                entry,
                destination_identity: existed.then(|| identity(&destination)).transpose()?,
                destination,
                physical_destination,
                destination_entry,
                existed,
            })
        })();
        let source_reason = inspected.as_ref().err().map(reason);
        let mut operations = vec![None];
        operations.extend(request.agent_ids.iter().map(|s| Some(s.as_str())));
        for agent_id in operations {
            let key = serde_json::to_string(&(skill_id, agent_id)).expect("string tuple");
            if request
                .target_keys
                .as_ref()
                .is_some_and(|keys| !keys.contains(&key))
            {
                continue;
            }
            let agent = agent_id.and_then(|id| agents.iter().find(|a| a.id == id));
            let mut target = BatchTarget {
                reason: source_reason.clone(),
                local_modification: local,
                paths: vec![match &inspected {
                    Ok(skill) => paths.display(&skill.destination),
                    Err(_) => paths.display(&layout.canonical_dir.join(name)),
                }],
                operation: Some(if agent_id.is_some() { "attach" } else { "copy" }.into()),
                ..BatchTarget::new(
                    skill_id,
                    name,
                    agent_id,
                    agent_id
                        .map(|id| agent.map_or_else(|| id.to_string(), |a| a.display_name.clone())),
                )
            };
            let mut fingerprint = String::new();
            if let Ok(skill) = &inspected {
                if let Some(agent_id) = agent_id {
                    let entry = if skill.existed {
                        &skill.destination_entry
                    } else {
                        &skill.entry
                    };
                    if entry.is_none() {
                        target.reason = Some(tr!("task.copy.unmanaged_attach_blocked"));
                    } else {
                        let located = if skill.existed {
                            inventory::locate_in_catalog(&destination_catalog, name)
                        } else {
                            Some(LocatedSkill {
                                name: name.into(),
                                management: ManagementState::Managed,
                                lock_entry: skill.entry.clone(),
                                canonical_path: Some(skill.destination.clone()),
                                primary_path: Some(skill.destination.clone()),
                                attachments: Vec::new(),
                            })
                        };
                        let resolution = located
                            .ok_or_else(|| {
                                AppError::batch_target_changed(tr!("task.copy.copy_missing"))
                            })
                            .and_then(|located| {
                                attachment(source, &layout, &located, &agents, agent_id)
                            });
                        match resolution {
                            Ok(resolved) => {
                                target.paths = vec![paths.display(&resolved.target)];
                                fingerprint = attachment_identity(&resolved);
                                target.eligible = true;
                            }
                            Err(error) => target.reason = Some(reason(&error)),
                        }
                    }
                } else if skill.existed {
                    target.reason = Some(tr!("task.copy.reused_same_content").into());
                } else {
                    target.eligible = true;
                    if let Some(entry) = &skill.entry {
                        if layout.is_global()
                            && entry
                                .skill_path
                                .as_deref()
                                .is_none_or(|path| path.trim().is_empty())
                        {
                            target.reason = Some(tr!("task.copy.missing_skill_path"));
                        } else if entry.skill_folder_hash.is_empty() {
                            target.reason = Some(tr!("task.copy.uncomparable_filename"));
                        }
                    }
                }
                fingerprint.push_str(&format!(
                    "{:?}|{}|{:?}",
                    skill.source_identity, skill.content, skill.destination_entry
                ));
            }
            targets.push(PlannedTarget {
                target,
                fingerprint,
                lock_entry: source_catalog.lock.get(name).cloned(),
            });
        }
        if let Ok(skill) = inspected {
            skills.insert(name.into(), skill);
        }
    }
    let root_identity = identity(&layout.root)?;
    let source_root_identity = identity(&source.root)?;
    let revision = format!(
        "{:x}",
        Sha256::digest(
            format!(
                "{:?}|{:?}|{:?}|{:?}|{destination_paths:?}|{root_identity}|{source_root_identity}|{project_hash_version:?}",
                source.project, layout.project, targets, skills
            )
            .as_bytes()
        )
    );
    let preview = BatchPreview {
        id,
        revision,
        scope: source.scope.clone(),
        action: request.action,
        targets: targets.iter().map(|t| t.target.clone()).collect(),
        project: layout.project.clone(),
        agents: Some(inventory::install_target_rows(paths, &layout, &detected)),
    };
    Ok(BatchPlan {
        preview,
        request,
        root: source.root.clone(),
        project_revision: source
            .project
            .as_ref()
            .map(|project| project.check_revision.clone()),
        targets,
        updates: HashMap::new(),
        created_at: crate::time::now_ms(),
        stale: None,
        copy: Some(CopyPlan {
            layout,
            destination_paths,
            root_identity,
            source_root_identity,
            project_hash_version,
            timestamp,
            skills,
        }),
    })
}

pub fn replan(
    paths: &AppPaths,
    source: &ScopeLayout,
    original: &BatchPlan,
) -> Result<BatchPlan, AppError> {
    plan(
        paths,
        source,
        original.request.clone(),
        original.preview.id.clone(),
        original.copy.as_ref(),
    )
}

fn reason(error: &AppError) -> String {
    error
        .detail
        .clone()
        .unwrap_or_else(|| error.message.clone())
}

fn source_content(
    source: &ScopeLayout,
    skill: &LocatedSkill,
    destination: &Path,
) -> Result<(PathBuf, String), AppError> {
    if source.is_global() {
        match skill.management {
            ManagementState::CopyOnly => return Err(AppError::skill_copy_only(&skill.name)),
            ManagementState::Unmanaged => return Err(AppError::skill_unmanaged(&skill.name)),
            ManagementState::Managed => {}
        }
    }
    if let Some(entry) = &skill.lock_entry {
        if crate::expert_packs::is_native_source(&entry.source_type) {
            return Err(AppError::batch_target_changed(if source.is_global() {
                tr!("task.copy.market_skill_unsupported")
            } else {
                tr!("task.copy.global_market_skill_unsupported")
            }));
        }
        if !source.is_global() && crate::update_target::resolve_source(entry).is_err() {
            return Err(AppError::batch_target_changed(tr!(
                "task.copy.git_source_unavailable"
            )));
        }
    }
    if let Some(path) = &skill.canonical_path {
        if !source.is_global() {
            ensure_inside(source, path)?;
        }
        return Ok((
            path.clone(),
            tree_fingerprint(path, TreeCheck::Relocated(destination))?,
        ));
    }
    let mut content = None;
    for attachment in &skill.attachments {
        if attachment.mode == AttachmentMode::Broken {
            continue;
        }
        ensure_inside(source, &attachment.path)?;
        let fingerprint = tree_fingerprint(&attachment.path, TreeCheck::Relocated(destination))?;
        if let Some((_, expected)) = &content {
            if expected != &fingerprint {
                return Err(AppError::batch_target_changed(tr!(
                    "task.copy.project_copies_differ"
                )));
            }
        } else {
            content = Some((attachment.path.clone(), fingerprint));
        }
    }
    content.ok_or_else(|| AppError::batch_target_changed(tr!("task.copy.source_unavailable")))
}

fn project_hash_version(layout: &ScopeLayout) -> Result<Option<HashVersion>, AppError> {
    layout
        .project
        .as_ref()
        .map(|_| {
            crate::project_lock::ProjectLockFile::read(&layout.lock_path)
                .map(|lock| HashVersion::for_project_lock(lock.version()))
        })
        .transpose()
}

fn comparable_hash(
    root: &Path,
    version: Option<HashVersion>,
    entry: &LockEntry,
) -> Result<String, AppError> {
    if version.is_none() && entry.source_type.eq_ignore_ascii_case("github") {
        return crate::baseline::full_git_tree_hash(root)
            .map_err(|error| AppError::batch_target_changed(error.to_string()));
    }
    let version = version.unwrap_or(HashVersion::GlobalContent);
    match version.folder_hash(root) {
        Ok(hash) => Ok(hash),
        // The existing Project checker refuses paths it cannot sort like the
        // CLI. Retain the source and readable content without inventing a hash.
        Err(crate::update::content_hash::FolderHashError::UnsupportedPath(_)) => Ok(String::new()),
        Err(error) => Err(AppError::batch_target_changed(error.detail())),
    }
}

fn directory_is_reserved(lock: &crate::lock::ScopedLock, name: &str, directory: &str) -> bool {
    let owner = lock.name_for_directory(directory);
    owner != name && lock.contains(owner)
}

fn agent_copy_exists(catalog: &inventory::Catalog, name: &str, directory: &str) -> bool {
    catalog.aggregates.contains_key(name) || catalog.aggregates.contains_key(directory)
}

fn ensure_inside(layout: &ScopeLayout, path: &Path) -> Result<PathBuf, AppError> {
    let physical_root = fs::canonicalize(&layout.root)
        .map_err(|error| AppError::path_invalid(error.to_string()))?;
    let facts = project_path::lexical(&layout.root, path)
        .and_then(|_| project_path::resolve(path, &physical_root, Existence::AllowMissing))
        .map_err(|error| {
            AppError::path_invalid(if layout.is_global() {
                tr!(
                    "task.copy.global_path_unavailable",
                    path = path.display(),
                    error = format!("{error:?}")
                )
            } else {
                tr!(
                    "task.copy.project_path_unavailable",
                    path = path.display(),
                    error = format!("{error:?}")
                )
            })
        })?;
    Ok(facts.into_target())
}

fn destination_paths(
    layout: &ScopeLayout,
    source: &ScopeLayout,
) -> Result<DestinationPaths, AppError> {
    let canonical_dir = ensure_inside(layout, &layout.canonical_dir)?;
    let lock_path = ensure_lock_path(layout)?;
    if let Some(root) = source.project_root()
        && [canonical_dir.as_path(), lock_path.as_path()]
            .iter()
            .any(|path| path.starts_with(root))
    {
        return Err(AppError::path_invalid(tr!(
            "task.copy.global_store_inside_source"
        )));
    }
    Ok(DestinationPaths {
        canonical_dir,
        lock_path,
    })
}

fn ensure_lock_path(layout: &ScopeLayout) -> Result<PathBuf, AppError> {
    let physical = ensure_inside(layout, &layout.lock_path)?;
    if fs::symlink_metadata(&layout.lock_path).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(AppError::path_invalid(tr!("task.copy.record_is_symlink")));
    }
    Ok(physical)
}

fn identity(path: &Path) -> Result<String, AppError> {
    let physical =
        fs::canonicalize(path).map_err(|e| AppError::batch_target_changed(e.to_string()))?;
    #[cfg(unix)]
    let file_identity = {
        use std::os::unix::fs::MetadataExt;
        let metadata = fs::symlink_metadata(path)
            .map_err(|e| AppError::batch_target_changed(e.to_string()))?;
        (metadata.dev(), metadata.ino())
    };
    #[cfg(not(unix))]
    let file_identity = ();
    Ok(format!(
        "{path:?}|{physical:?}|{:?}|{file_identity:?}",
        fs::read_link(path).ok()
    ))
}

enum TreeCheck<'a> {
    Existing,
    Relocated(&'a Path),
    Staged,
}

fn tree_fingerprint(root: &Path, check: TreeCheck<'_>) -> Result<String, AppError> {
    let physical =
        fs::canonicalize(root).map_err(|e| AppError::batch_target_changed(e.to_string()))?;
    if !physical.is_dir() {
        return Err(AppError::batch_target_changed(tr!(
            "task.copy.skill_not_directory"
        )));
    }
    let link_destination = match check {
        TreeCheck::Existing => Some(physical.as_path()),
        TreeCheck::Relocated(destination) => Some(destination),
        // The bytes and link text must match the source. The final location
        // is checked after promotion, where parent-relative links resolve.
        TreeCheck::Staged => None,
    };
    let mut hash = Sha256::new();
    visit(&physical, &physical, link_destination, &mut hash)
        .map_err(|error| AppError::batch_target_changed(error.to_string()))?;
    if link_destination.is_some() {
        let entry = fs::read_to_string(physical.join("SKILL.md")).map_err(|e| {
            AppError::batch_target_changed(tr!("task.copy.skill_md_read_failed", error = e))
        })?;
        if entry.trim().is_empty() {
            return Err(AppError::batch_target_changed(tr!(
                "task.copy.skill_md_empty"
            )));
        }
    }
    Ok(format!("{:x}", hash.finalize()))
}

fn visit(
    root: &Path,
    path: &Path,
    link_destination: Option<&Path>,
    hash: &mut Sha256,
) -> std::io::Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    let relative = path.strip_prefix(root).unwrap();
    hash.update(format!(
        "{:?}|{:?}|{:?}",
        relative,
        metadata.file_type(),
        metadata.permissions()
    ));
    if metadata.file_type().is_symlink() {
        let link = fs::read_link(path)?;
        if let Some(destination) = link_destination {
            let parent = relative.parent().unwrap();
            let stays_inside = |base: &Path| {
                crate::security::normalize_absolute(&base.join(parent).join(&link))
                    .is_some_and(|target| target.starts_with(base))
            };
            if link.is_absolute()
                || !fs::canonicalize(path).is_ok_and(|resolved| resolved.starts_with(root))
                || !stays_inside(root)
                || (destination != root && !link_resolves_in_copy(root, destination, parent, &link))
            {
                return Err(std::io::Error::other(tr!(
                    "task.copy.link_invalid",
                    target = path.display()
                )));
            }
        }
        hash.update(format!("{link:?}"));
    } else if metadata.is_dir() {
        let mut entries = fs::read_dir(path)?.collect::<Result<Vec<_>, _>>()?;
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            visit(root, &entry.path(), link_destination, hash)?;
        }
    } else if metadata.is_file() {
        hash.update(metadata.len().to_le_bytes());
        let mut file = fs::File::open(path)?;
        let mut buffer = [0u8; 64 * 1024];
        loop {
            let n = file.read(&mut buffer)?;
            if n == 0 {
                break;
            }
            hash.update(&buffer[..n]);
        }
    } else {
        return Err(std::io::Error::other(tr!(
            "task.copy.unsupported_file_type"
        )));
    }
    Ok(())
}

fn link_resolves_in_copy(root: &Path, destination: &Path, parent: &Path, link: &Path) -> bool {
    // Resolve against the confirmed tree while the destination is still
    // absent. A link may climb to an ancestor and re-enter the copy.
    let mut current = destination.join(parent);
    let mut pending: VecDeque<_> = link
        .components()
        .map(|part| part.as_os_str().to_owned())
        .collect();
    let mut links_followed = 0;
    while let Some(part) = pending.pop_front() {
        if part == "." {
            continue;
        }
        if part == ".." {
            current.pop();
            continue;
        }
        current.push(part);
        if destination.starts_with(&current) {
            continue;
        }
        let Ok(relative) = current.strip_prefix(destination) else {
            return false;
        };
        let backing = root.join(relative);
        let Ok(metadata) = fs::symlink_metadata(&backing) else {
            return false;
        };
        if metadata.file_type().is_symlink() {
            let Ok(target) = fs::read_link(backing) else {
                return false;
            };
            if target.is_absolute() || links_followed == 40 {
                return false;
            }
            links_followed += 1;
            current.pop();
            for part in target.components().rev() {
                pending.push_front(part.as_os_str().to_owned());
            }
        } else if !metadata.is_dir() && !pending.is_empty() {
            return false;
        }
    }
    current.starts_with(destination)
}

fn attachment(
    source: &ScopeLayout,
    layout: &ScopeLayout,
    located: &LocatedSkill,
    agents: &[AgentDir],
    agent: &str,
) -> Result<attachment_target::ResolvedAttachment, AppError> {
    let resolved = attachment_target::resolve_copy_attach(
        &layout.canonical_dir,
        located,
        agents,
        agent,
        TargetContext::for_layout(layout),
    )?;
    if let Some(root) = source.project_root()
        && project_path::resolve(&resolved.agent.skills_dir, root, Existence::AllowMissing).is_ok()
    {
        return Err(AppError::path_invalid(tr!("task.copy.agent_inside_source")));
    }
    Ok(resolved)
}

fn attachment_identity(resolved: &attachment_target::ResolvedAttachment) -> String {
    format!(
        "{:?}|{:?}|{:?}",
        resolved.agent, resolved.target, resolved.target_state
    )
}

fn verify(
    paths: &AppPaths,
    plan: &BatchPlan,
    target: &PlannedTarget,
    published: bool,
) -> Result<(ScopeLayout, Option<attachment_target::ResolvedAttachment>), AppError> {
    let copy = plan.copy.as_ref().expect("copy plan");
    let registry = ProjectRegistry::new(paths.clone());
    let detected = inventory::detected_agent_dirs(paths);
    let current = ScopeLayout::resolve(paths, &registry, &copy.layout.scope, &detected)?;
    if current.root != copy.layout.root
        || !identity(&current.root).is_ok_and(|identity| identity == copy.root_identity)
        || current.project.as_ref().map(|p| &p.check_revision)
            != copy.layout.project.as_ref().map(|p| &p.check_revision)
    {
        return Err(destination_changed(&current, plan.preview.action));
    }
    let name = &target.target.name;
    let skill = copy
        .skills
        .get(name)
        .ok_or_else(|| AppError::batch_target_changed(tr!("task.copy.source_unavailable")))?;
    let source = ScopeLayout::resolve(paths, &registry, &plan.preview.scope, &detected)?;
    if source.root != plan.root
        || !identity(&source.root).is_ok_and(|identity| identity == copy.source_root_identity)
        || source.project.as_ref().map(|p| &p.check_revision) != plan.project_revision.as_ref()
    {
        if let Some(project) = &source.project {
            return Err(AppError::project_root_unavailable(
                &project.display_name,
                tr!("task.project_root_changed"),
            ));
        }
        return Err(AppError::batch_target_changed(tr!(
            "task.copy.source_changed"
        )));
    }
    if !destination_paths(&current, &source).is_ok_and(|paths| paths == copy.destination_paths) {
        return Err(destination_changed(&current, plan.preview.action));
    }
    if project_hash_version(&current)? != copy.project_hash_version {
        return Err(AppError::batch_target_changed(tr!(
            "task.copy.lock_version_changed"
        )));
    }
    let source_catalog = inventory::build_catalog_from(
        source.lock()?,
        &source.canonical_dir,
        &source.agents,
        source.project_root(),
        &[name],
    )?;
    let located = inventory::locate_in_catalog(&source_catalog, name)
        .ok_or_else(|| AppError::batch_target_changed(tr!("task.copy.skill_missing")))?;
    let (source_path, content) = source_content(&source, &located, &skill.physical_destination)?;
    if located.lock_entry != target.lock_entry
        || source_path != skill.source
        || identity(&skill.source)? != skill.source_identity
        || content != skill.content
    {
        return Err(AppError::batch_target_changed(tr!(
            "task.copy.source_changed"
        )));
    }
    let destination = &skill.destination;
    if ensure_inside(&current, destination)? != skill.physical_destination {
        return Err(AppError::batch_target_changed(tr!(
            "task.copy.location_changed"
        )));
    }
    let lock = current.lock()?;
    let directory = located.directory_name();
    let expected_entry = if published && !skill.existed {
        skill.entry.as_ref()
    } else {
        skill.destination_entry.as_ref()
    };
    if lock.get(name) != expected_entry {
        return Err(AppError::batch_target_changed(tr!(
            "task.copy.record_changed"
        )));
    }
    if skill.existed || published {
        if (current.is_global()
            && fs::symlink_metadata(destination)
                .is_ok_and(|metadata| metadata.file_type().is_symlink()))
            || (skill.existed && Some(identity(destination)?) != skill.destination_identity)
        {
            return Err(AppError::batch_target_changed(tr!(
                "task.copy.location_changed"
            )));
        }
        if tree_fingerprint(destination, TreeCheck::Existing)? != skill.content {
            return Err(AppError::batch_target_changed(tr!(
                "task.copy.content_changed"
            )));
        }
    } else {
        if target.target.agent_id.is_some() {
            return Err(AppError::batch_target_changed(tr!("task.copy.copy_missing")));
        }
        let catalog = inventory::build_catalog_from(
            lock,
            &current.canonical_dir,
            &current.agents,
            current.project_root(),
            &[name, &directory],
        )?;
        if fs::symlink_metadata(destination).is_ok()
            || directory_is_reserved(&catalog.lock, name, &directory)
            || inventory::locate_in_catalog(&catalog, name).is_some()
            || (current.is_global() && agent_copy_exists(&catalog, name, &directory))
        {
            return Err(AppError::batch_target_changed(tr!(
                "task.copy.target_appeared"
            )));
        }
        return Ok((current, None));
    }
    let Some(agent) = target.target.agent_id.as_deref() else {
        return Ok((current, None));
    };
    let catalog = inventory::build_catalog_from(
        lock,
        &current.canonical_dir,
        &current.agents,
        current.project_root(),
        &[name],
    )?;
    let located = inventory::locate_in_catalog(&catalog, name)
        .ok_or_else(|| AppError::batch_target_changed(tr!("task.copy.copy_missing")))?;
    let resolved = attachment(
        &source,
        &current,
        &located,
        &current.install_targets(&detected),
        agent,
    )
    .map_err(|error| AppError::batch_target_changed(reason(&error)))?;
    if !target.fingerprint.starts_with(&attachment_identity(&resolved)) {
        return Err(AppError::batch_target_changed(tr!("task.copy.agent_target_changed")));
    }
    Ok((current, Some(resolved)))
}

fn destination_changed(layout: &ScopeLayout, action: BatchAction) -> AppError {
    let detail = tr!("task.copy.destination_store_changed");
    match &layout.project {
        Some(project) => AppError::project_root_unavailable(&project.display_name, detail),
        None => AppError::task_internal(&action.label(), detail),
    }
}

pub fn execute(
    paths: &AppPaths,
    plan: &BatchPlan,
    target: &PlannedTarget,
    published: bool,
    record: &dyn Fn(&Path),
) -> Result<(), AppError> {
    let (layout, attachment) = verify(paths, plan, target, published)?;
    if let Some(attachment) = attachment {
        crate::attach::write_attachment(
            paths,
            &layout,
            &layout.scope.skill_id(&target.target.name),
            &attachment,
            &|| verify(paths, plan, target, published).map(|_| ()),
        )?;
        return Ok(());
    }
    let copy = plan.copy.as_ref().unwrap();
    let skill = &copy.skills[&target.target.name];
    let name = &target.target.name;
    let snapshot = crate::backup::BackupStore::for_layout(paths, &layout).create(
        crate::backup::BackupAction::Install,
        name,
        None,
        &[],
        &[],
    )?;
    record(&snapshot.path);
    verify(paths, plan, target, false)?;
    let destination_dir = &copy.destination_paths.canonical_dir;
    let lock_path = &copy.destination_paths.lock_path;
    fs::create_dir_all(destination_dir)
        .map_err(|e| AppError::agent_attach_failed(e.to_string()))?;
    let staged = tempfile::Builder::new()
        .prefix(".copy-")
        .tempdir_in(destination_dir)
        .map_err(|e| AppError::agent_attach_failed(e.to_string()))?;
    copy_tree(&skill.source, staged.path())
        .map_err(|e| AppError::agent_attach_failed(e.to_string()))?;
    if tree_fingerprint(staged.path(), TreeCheck::Staged)? != skill.content {
        return Err(AppError::batch_target_changed(tr!(
            "task.copy.source_changed_during_copy"
        )));
    }
    let original_lock = read_lock_bytes(&layout, lock_path)?;
    verify(paths, plan, target, false)?;
    let bytes = skill
        .entry
        .as_ref()
        .map(|entry| lock_with_copy(&layout, original_lock.as_deref(), entry))
        .transpose()?;
    let baselines = BaselineStore::for_scope(paths, &layout.scope);
    let baseline_path = baselines.baseline_path(name);
    let previous_baseline = fs::read(&baseline_path).ok();
    let destination = &skill.destination;
    crate::fsutil::rename_directory_new(staged.path(), &skill.physical_destination)
        .map_err(|e| AppError::agent_attach_failed(e.to_string()))?;
    let mut lock_written = false;
    let mut baseline_written = false;
    let result = (|| {
        if let Some(entry) = &skill.entry {
            let hash = comparable_hash(
                &skill.physical_destination,
                copy.project_hash_version,
                entry,
            )?;
            if hash != entry.skill_folder_hash {
                return Err(AppError::batch_target_changed(tr!(
                    "task.copy.version_changed"
                )));
            }
        }
        if &ensure_lock_path(&layout)? != lock_path
            || read_lock_bytes(&layout, lock_path)? != original_lock
        {
            return Err(AppError::batch_target_changed(tr!(
                "task.copy.record_changed_before_write"
            )));
        }
        if let Some(bytes) = &bytes {
            crate::fsutil::write_atomic_durable(lock_path, bytes)
                .map_err(|error| lock_read_error(&layout, error))?;
            lock_written = true;
            baselines.record_from_dir(name, destination, true)?;
            baseline_written = true;
        }
        verify(paths, plan, target, true)?;
        Ok(())
    })();
    if result.is_err() {
        let cleanup = (|| -> Result<(), AppError> {
            if identity(&layout.root)? != copy.root_identity {
                return Err(AppError::batch_target_changed(tr!(
                    "task.copy.project_dir_changed"
                )));
            }
            if &ensure_lock_path(&layout)? != lock_path
                || ensure_inside(&layout, destination)? != skill.physical_destination
            {
                return Err(destination_changed(&layout, plan.preview.action));
            }
            if lock_written {
                if read_lock_bytes(&layout, lock_path)? != bytes {
                    return Err(AppError::batch_target_changed(tr!(
                        "task.copy.record_changed_keep"
                    )));
                }
                match &original_lock {
                    Some(raw) => crate::fsutil::write_atomic_durable(lock_path, raw),
                    None => fs::remove_file(lock_path),
                }
                .map_err(|error| lock_read_error(&layout, error))?;
            }
            if baseline_written {
                match &previous_baseline {
                    Some(raw) => crate::fsutil::write_atomic(&baseline_path, raw),
                    None => baselines.clear(name),
                }
                .map_err(|e| {
                    AppError::task_internal(&tr!("task.copy.context_restore_baseline"), e)
                })?;
            }
            if tree_fingerprint(destination, TreeCheck::Staged)? != skill.content {
                return Err(AppError::batch_target_changed(tr!(
                    "task.copy.new_copy_changed"
                )));
            }
            fs::remove_dir_all(destination)
                .map_err(|e| AppError::task_internal(&tr!("task.copy.context_cleanup_copy"), e))?;
            Ok(())
        })();
        if let Err(error) = cleanup {
            return Err(AppError::task_internal(
                &tr!("task.copy.cleanup_failed"),
                error,
            ));
        }
    }
    if result.is_ok() {
        let _ = crate::logs::OperationLog::for_scope(paths, &layout.scope).append(
            &crate::logs::OperationEntry::new(
                if layout.is_global() {
                    "copy_to_global"
                } else {
                    "copy_to_project"
                },
                layout.scope.skill_id(name),
                vec![],
                "copied",
                Some(paths.display(&snapshot.path)),
                None,
            ),
        );
    }
    result
}

fn lock_with_copy(
    layout: &ScopeLayout,
    original: Option<&[u8]>,
    entry: &LockEntry,
) -> Result<Vec<u8>, AppError> {
    let invalid = |detail: String| {
        if layout.is_global() {
            AppError::lock_corrupt(detail)
        } else {
            AppError::project_lock_corrupt(detail)
        }
    };
    let version = if layout.is_global() { 3 } else { 1 };
    let mut lock: serde_json::Value = match original {
        Some(raw) => serde_json::from_slice(raw).map_err(|error| invalid(error.to_string()))?,
        None => serde_json::json!({"version": version, "skills": {}}),
    };
    let skills = lock
        .get_mut("skills")
        .and_then(serde_json::Value::as_object_mut)
        .ok_or_else(|| invalid(tr!("lock.format.skills_not_object")))?;
    if skills.contains_key(&entry.name) {
        return Err(AppError::batch_target_changed(tr!(
            "task.copy.record_changed"
        )));
    }
    let mut record = serde_json::json!({
        "source": entry.source, "sourceType": entry.source_type, "sourceUrl": entry.source_url,
        "ref": entry.reference, "skillPath": entry.skill_path,
    });
    if let Some(skill_name) = &entry.skill_name {
        record["skillName"] = serde_json::json!(skill_name);
    }
    if layout.is_global() {
        record["skillFolderHash"] = serde_json::json!(entry.skill_folder_hash);
        record["installedAt"] = serde_json::json!(entry.installed_at);
        record["updatedAt"] = serde_json::json!(entry.updated_at);
    } else {
        record["computedHash"] = serde_json::json!(entry.skill_folder_hash);
    }
    skills.insert(entry.name.clone(), record);
    serde_json::to_vec_pretty(&lock).map_err(|error| invalid(error.to_string()))
}

fn read_lock_bytes(layout: &ScopeLayout, path: &Path) -> Result<Option<Vec<u8>>, AppError> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(lock_read_error(layout, error)),
    }
}

fn lock_read_error(layout: &ScopeLayout, error: std::io::Error) -> AppError {
    if layout.is_global() {
        AppError::lock_read_failed(error.to_string())
    } else {
        AppError::project_lock_read_failed(error.to_string())
    }
}

fn copy_tree(source: &Path, destination: &Path) -> std::io::Result<()> {
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let target = destination.join(entry.file_name());
        let kind = entry.file_type()?;
        if kind.is_symlink() {
            #[cfg(unix)]
            std::os::unix::fs::symlink(fs::read_link(entry.path())?, target)?;
        } else if kind.is_dir() {
            fs::create_dir(&target)?;
            copy_tree(&entry.path(), &target)?;
        } else if kind.is_file() {
            fs::copy(entry.path(), target)?;
        } else {
            return Err(std::io::Error::other(tr!(
                "task.copy.unsupported_file_type"
            )));
        }
    }
    fs::set_permissions(destination, fs::metadata(source)?.permissions())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clawhub_marketplace_skills_cannot_be_copied_to_a_project() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = AppPaths::new(tmp.path().join("home"), tmp.path().join("data"));
        paths.ensure_dirs().unwrap();
        let canonical = paths.canonical_skills_dir().join("market");
        fs::create_dir_all(&canonical).unwrap();
        fs::write(canonical.join("SKILL.md"), "---\nname: market\n---\n").unwrap();
        let record = crate::marketplace::records::Installation::fixture(
            "market",
            crate::marketplace::Coordinate::from_canonical_for(
                crate::marketplace::MarketplaceSource::Clawhub,
                "@owner/slug",
            )
            .unwrap(),
            "1.2.0",
        );
        let mut records = crate::marketplace::records::Records::default();
        records.skills.insert(record.name.clone(), record);
        records.save(&paths.lock_path()).unwrap();
        let source = ScopeLayout::global(&paths, Vec::new());
        let root = tmp.path().join("project");
        fs::create_dir_all(&root).unwrap();
        let plan = plan(
            &paths,
            &source,
            BatchRequest {
                action: BatchAction::CopyToProject,
                skill_ids: vec![source.scope.skill_id("market")],
                agent_ids: Vec::new(),
                target_keys: None,
                project_root: Some(root.to_str().unwrap().into()),
            },
            "preview".into(),
            None,
        )
        .unwrap();
        assert_eq!(plan.targets.len(), 1);
        assert!(!plan.targets[0].target.eligible);
        assert_eq!(
            plan.targets[0].target.reason.as_deref(),
            Some("市场技能暂不支持复制到项目，请在技能市场选择目标项目独立安装。")
        );
    }
}
