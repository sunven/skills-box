//! Copy a Skill's current content into its destination Scope.
use std::collections::{BTreeMap, HashMap, HashSet};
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
use crate::inventory::{self, AttachmentMode, LocatedSkill, ManagementState};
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
    root_identity: String,
    source_root_identity: String,
    project_hash_version: Option<HashVersion>,
    timestamp: Option<String>,
    skills: BTreeMap<String, CopySkill>,
}

#[derive(Debug, Clone)]
struct CopySkill {
    source: PathBuf,
    source_identity: String,
    content: String,
    destination: PathBuf,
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
    ensure_destination_paths(&layout)?;
    let source_catalog = source.catalog(paths)?;
    let destination_catalog = layout.catalog(paths)?;
    let project_hash_version = project_hash_version(&layout)?;
    let timestamp = layout.is_global().then(|| {
        original
            .and_then(|copy| copy.timestamp.clone())
            .unwrap_or_else(|| httpdate::fmt_http_date(std::time::SystemTime::now()))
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
            let (source_path, content) = source_content(source, &located)?;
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
            let directory_name = located.directory_name();
            let destination_entry = destination_catalog.lock.get(name).cloned();
            let directory_owner = destination_catalog.lock.name_for_directory(&directory_name);
            if directory_owner != name && destination_catalog.lock.contains(directory_owner) {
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
            ensure_inside(&layout, &destination)?;
            if existed {
                if tree_fingerprint(&destination)? != content {
                    return Err(AppError::batch_target_changed(tr!(
                        "task.copy.name_conflict"
                    )));
                }
            } else if destination_entry.is_some() {
                return Err(AppError::batch_target_changed(tr!(
                    "task.copy.record_conflict"
                )));
            } else if destination_skill.is_some()
                || (layout.is_global() && destination_catalog.aggregates.contains_key(name))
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
                        match attachment(paths, source, &layout, name, skill, agent_id, false) {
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
                "{:?}|{:?}|{:?}|{:?}|{root_identity}|{source_root_identity}|{project_hash_version:?}",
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
        return Ok((path.clone(), tree_fingerprint(path)?));
    }
    let mut content = None;
    for attachment in &skill.attachments {
        if attachment.mode == AttachmentMode::Broken {
            continue;
        }
        ensure_inside(source, &attachment.path)?;
        let fingerprint = tree_fingerprint(&attachment.path)?;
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
        return crate::baseline::git_tree_hash(root)
            .map_err(|error| AppError::batch_target_changed(error.to_string()));
    }
    let version = version.unwrap_or(HashVersion::Legacy);
    match version.folder_hash(root) {
        Ok(hash) => Ok(hash),
        // The existing Project checker refuses paths it cannot sort like the
        // CLI. Retain the source and readable content without inventing a hash.
        Err(crate::update::content_hash::FolderHashError::UnsupportedPath(_)) => Ok(String::new()),
        Err(error) => Err(AppError::batch_target_changed(error.detail())),
    }
}

fn ensure_inside(layout: &ScopeLayout, path: &Path) -> Result<(), AppError> {
    let physical_root = fs::canonicalize(&layout.root)
        .map_err(|error| AppError::path_invalid(error.to_string()))?;
    project_path::lexical(&layout.root, path)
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
    Ok(())
}

fn ensure_destination_paths(layout: &ScopeLayout) -> Result<(), AppError> {
    ensure_inside(layout, &layout.canonical_dir)?;
    ensure_lock_path(layout)?;
    if layout.is_global()
        && [&layout.canonical_dir, &layout.root.join(".agents")]
            .iter()
            .any(|dir| {
                fs::symlink_metadata(dir).is_ok_and(|metadata| metadata.file_type().is_symlink())
            })
    {
        return Err(AppError::path_invalid(tr!("task.copy.global_store_link")));
    }
    Ok(())
}

fn ensure_lock_path(layout: &ScopeLayout) -> Result<(), AppError> {
    ensure_inside(layout, &layout.lock_path)?;
    if fs::symlink_metadata(&layout.lock_path).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(AppError::path_invalid(tr!("task.copy.record_is_symlink")));
    }
    Ok(())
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

fn tree_fingerprint(root: &Path) -> Result<String, AppError> {
    let physical =
        fs::canonicalize(root).map_err(|e| AppError::batch_target_changed(e.to_string()))?;
    if !physical.is_dir() {
        return Err(AppError::batch_target_changed(tr!(
            "task.copy.skill_not_directory"
        )));
    }
    let mut hash = Sha256::new();
    visit(&physical, &physical, &mut hash)
        .map_err(|error| AppError::batch_target_changed(error.to_string()))?;
    let entry = fs::read_to_string(physical.join("SKILL.md")).map_err(|e| {
        AppError::batch_target_changed(tr!("task.copy.skill_md_read_failed", error = e))
    })?;
    if entry.trim().is_empty() {
        return Err(AppError::batch_target_changed(tr!(
            "task.copy.skill_md_empty"
        )));
    }
    Ok(format!("{:x}", hash.finalize()))
}

fn visit(root: &Path, path: &Path, hash: &mut Sha256) -> std::io::Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    hash.update(format!(
        "{:?}|{:?}|{:?}",
        path.strip_prefix(root).unwrap(),
        metadata.file_type(),
        metadata.permissions()
    ));
    if metadata.file_type().is_symlink() {
        let link = fs::read_link(path)?;
        let resolved = fs::canonicalize(path);
        let lexical = crate::security::normalize_absolute(&path.parent().unwrap().join(&link));
        if link.is_absolute()
            || !resolved.is_ok_and(|resolved| resolved.starts_with(root))
            || lexical.is_none_or(|p| !p.starts_with(root))
        {
            return Err(std::io::Error::other(tr!(
                "task.copy.link_invalid",
                target = path.display()
            )));
        }
        hash.update(format!("{link:?}"));
    } else if metadata.is_dir() {
        let mut entries = fs::read_dir(path)?.collect::<Result<Vec<_>, _>>()?;
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            visit(root, &entry.path(), hash)?;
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

fn attachment(
    paths: &AppPaths,
    source: &ScopeLayout,
    layout: &ScopeLayout,
    name: &str,
    skill: &CopySkill,
    agent: &str,
    published: bool,
) -> Result<attachment_target::ResolvedAttachment, AppError> {
    let agents = layout.install_targets(&inventory::detected_agent_dirs(paths));
    let located = if skill.existed || published {
        layout
            .locate(paths, name)?
            .ok_or_else(|| AppError::batch_target_changed(tr!("task.copy.copy_missing")))?
    } else {
        LocatedSkill {
            name: name.into(),
            management: ManagementState::Managed,
            lock_entry: skill.entry.clone(),
            canonical_path: Some(skill.destination.clone()),
            primary_path: Some(skill.destination.clone()),
            attachments: Vec::new(),
        }
    };
    let resolved = attachment_target::resolve_copy_attach(
        &layout.canonical_dir,
        &located,
        &agents,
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

pub fn verify(
    paths: &AppPaths,
    plan: &BatchPlan,
    target: &PlannedTarget,
    published: bool,
) -> Result<ScopeLayout, AppError> {
    let copy = plan.copy.as_ref().expect("copy plan");
    let registry = ProjectRegistry::new(paths.clone());
    let current = ScopeLayout::resolve_detected(paths, &registry, &copy.layout.scope)?;
    if current.root != copy.layout.root
        || identity(&current.root)? != copy.root_identity
        || current.project.as_ref().map(|p| &p.check_revision)
            != copy.layout.project.as_ref().map(|p| &p.check_revision)
    {
        return Err(AppError::project_root_unavailable(
            &tr!("task.copy.scope_project_label"),
            &tr!("task.project_root_changed"),
        ));
    }
    ensure_destination_paths(&current)?;
    if project_hash_version(&current)? != copy.project_hash_version {
        return Err(AppError::batch_target_changed(tr!(
            "task.copy.lock_version_changed"
        )));
    }
    let name = &target.target.name;
    let skill = copy
        .skills
        .get(name)
        .ok_or_else(|| AppError::batch_target_changed(tr!("task.copy.source_unavailable")))?;
    let source = ScopeLayout::resolve_detected(paths, &registry, &plan.preview.scope)?;
    if source.root != plan.root
        || identity(&source.root)? != copy.source_root_identity
        || source.project.as_ref().map(|p| &p.check_revision) != plan.project_revision.as_ref()
    {
        return Err(AppError::batch_target_changed(tr!(
            "task.copy.source_changed"
        )));
    }
    let located = source
        .locate(paths, name)?
        .ok_or_else(|| AppError::batch_target_changed(tr!("task.copy.skill_missing")))?;
    let (source_path, content) = source_content(&source, &located)?;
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
    ensure_inside(&current, destination)?;
    let lock = current.lock()?;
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
        if tree_fingerprint(destination)? != skill.content {
            return Err(AppError::batch_target_changed(tr!(
                "task.copy.content_changed"
            )));
        }
    } else {
        let catalog = current.catalog(paths)?;
        if fs::symlink_metadata(destination).is_ok()
            || inventory::locate_in_catalog(&catalog, name).is_some()
            || (current.is_global() && catalog.aggregates.contains_key(name))
        {
            return Err(AppError::batch_target_changed(tr!(
                "task.copy.target_appeared"
            )));
        }
    }
    if let Some(agent) = target.target.agent_id.as_deref() {
        let resolved = attachment(paths, &source, &current, name, skill, agent, published)
            .map_err(|error| AppError::batch_target_changed(reason(&error)))?;
        if !target
            .fingerprint
            .starts_with(&attachment_identity(&resolved))
        {
            return Err(AppError::batch_target_changed(tr!(
                "task.copy.agent_target_changed"
            )));
        }
    }
    Ok(current)
}

pub fn execute(
    paths: &AppPaths,
    plan: &BatchPlan,
    target: &PlannedTarget,
    published: bool,
    record: &dyn Fn(&Path),
) -> Result<(), AppError> {
    let layout = verify(paths, plan, target, published)?;
    if let Some(agent) = target.target.agent_id.as_deref() {
        crate::attach::attach_agent_checked(
            paths,
            &layout,
            &layout.scope.skill_id(&target.target.name),
            agent,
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
    fs::create_dir_all(&layout.canonical_dir)
        .map_err(|e| AppError::agent_attach_failed(e.to_string()))?;
    let staged = tempfile::Builder::new()
        .prefix(".copy-")
        .tempdir_in(&layout.canonical_dir)
        .map_err(|e| AppError::agent_attach_failed(e.to_string()))?;
    copy_tree(&skill.source, staged.path())
        .map_err(|e| AppError::agent_attach_failed(e.to_string()))?;
    if tree_fingerprint(staged.path())? != skill.content {
        return Err(AppError::batch_target_changed(tr!(
            "task.copy.source_changed_during_copy"
        )));
    }
    if let Some(entry) = &skill.entry {
        let hash = comparable_hash(staged.path(), copy.project_hash_version, entry)?;
        if hash != entry.skill_folder_hash {
            return Err(AppError::batch_target_changed(tr!(
                "task.copy.version_changed"
            )));
        }
    }
    verify(paths, plan, target, false)?;
    let original_lock = match fs::read(&layout.lock_path) {
        Ok(raw) => Some(raw),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(lock_read_error(&layout, error)),
    };
    let bytes = skill
        .entry
        .as_ref()
        .map(|entry| lock_with_copy(&layout, original_lock.as_deref(), entry))
        .transpose()?;
    let baselines = BaselineStore::for_scope(paths, &layout.scope);
    let baseline_path = baselines.baseline_path(name);
    let previous_baseline = fs::read(&baseline_path).ok();
    let destination = &skill.destination;
    crate::fsutil::rename_directory_new(staged.path(), destination)
        .map_err(|e| AppError::agent_attach_failed(e.to_string()))?;
    let mut lock_written = false;
    let mut baseline_written = false;
    let result = (|| {
        ensure_lock_path(&layout)?;
        if fs::read(&layout.lock_path).ok() != original_lock {
            return Err(AppError::batch_target_changed(tr!(
                "task.copy.record_changed_before_write"
            )));
        }
        if let Some(bytes) = &bytes {
            crate::fsutil::write_atomic(&layout.lock_path, bytes)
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
            ensure_lock_path(&layout)?;
            ensure_inside(&layout, destination)?;
            if lock_written {
                if fs::read(&layout.lock_path).ok() != bytes {
                    return Err(AppError::batch_target_changed(tr!(
                        "task.copy.record_changed_keep"
                    )));
                }
                match &original_lock {
                    Some(raw) => crate::fsutil::write_atomic(&layout.lock_path, raw),
                    None => fs::remove_file(&layout.lock_path),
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
            if tree_fingerprint(destination)? != skill.content {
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
    let invalid = |error: serde_json::Error| {
        if layout.is_global() {
            AppError::lock_corrupt(error.to_string())
        } else {
            AppError::project_lock_corrupt(error.to_string())
        }
    };
    let version = if layout.is_global() { 3 } else { 1 };
    let mut lock: serde_json::Value = match original {
        Some(raw) => serde_json::from_slice(raw).map_err(invalid)?,
        None => serde_json::json!({"version": version, "skills": {}}),
    };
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
    lock["skills"][&entry.name] = record;
    serde_json::to_vec_pretty(&lock).map_err(invalid)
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
    fs::set_permissions(destination, fs::metadata(source)?.permissions())?;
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
