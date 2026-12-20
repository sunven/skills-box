//! Read-only inventory projection.
//!
//! Truth comes from the physical filesystem: the canonical store, each
//! detected agent's global skills directory, and `lstat` for every entry.
//! `skills list -g --json.agents` is never consulted; the CLI over-reports
//! universal agents and is not a mounting source of truth.
//!
//! A missing lock is normal and yields an unmanaged inventory. A corrupt or
//! unsupported lock (global v3 or project v1) aborts that scope's read with a
//! `lock.*` / `project.lock_unsupported` error so the UI can show a scope
//! failure instead of an empty (and misleading) list.
//!
//! Project catalogs additionally fence every canonical, agent and extra dir to
//! the registered project root; escaping paths are reported as anomalies and
//! never read for content.

pub mod frontmatter;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::agents::extras::{self, AgentOrigin};
use crate::tr;
use crate::agents::{
    AgentDefinition, DetectedAgent, DetectionContext, detect_agents, detect_definitions,
};
use crate::baseline::LocalModification;
use crate::env::capture_process_env;
use crate::env::child_env::{ChildEnvParams, build_child_env};
use crate::error::AppError;
use crate::lock::{LockEntry, ScopedLock};
use crate::paths::AppPaths;
use crate::project_path::{self, PathError};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ManagementState {
    Managed,
    CopyOnly,
    Unmanaged,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdateState {
    Current,
    Update,
    Unknown,
    Error,
    PathMissing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AttachmentMode {
    Link,
    Copy,
    Native,
    Broken,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentAttachment {
    pub agent_id: String,
    pub agent_name: String,
    pub path: String,
    pub mode: AttachmentMode,
    /// True only when `detach_agent` can remove this attachment: managed skill
    /// with a canonical folder, a non-universal agent, and a link/copy mount.
    /// Native, broken, copy-only and unmanaged rows stay read-only.
    pub detachable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SkillSourceLink {
    pub platform: &'static str,
    pub url: String,
}

impl SkillSourceLink {
    /// Use the installation's public page, never an unchecked clone URL from a lock.
    pub(crate) fn from_entry(entry: &LockEntry) -> Option<Self> {
        use crate::marketplace::{Coordinate, MarketplaceSource};

        if let Some(market) = MarketplaceSource::from_key(&entry.source_type) {
            let coordinate = Coordinate::from_canonical_for(market, &entry.source).ok()?;
            return Some(Self {
                platform: market.label(),
                url: coordinate.url(),
            });
        }
        if entry.source_type == "skillhub-pack" {
            crate::expert_packs::validate_slug(&entry.source).ok()?;
            return Some(Self {
                platform: MarketplaceSource::Skillhub.label(),
                url: crate::expert_packs::url(&entry.source),
            });
        }
        let source = crate::update_target::resolve_source(entry).ok()?;
        if entry.source_type.eq_ignore_ascii_case("github") {
            return Some(Self {
                platform: "GitHub",
                url: format!("https://github.com/{source}"),
            });
        }
        let gitlab = entry.source_type.eq_ignore_ascii_case("gitlab")
            || source.starts_with("https://gitlab.com/");
        Some(Self {
            platform: if gitlab { "GitLab" } else { "Git" },
            url: source.strip_suffix(".git").unwrap_or(&source).to_owned(),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InventorySkill {
    /// Scope-composite identity. Global ids stay the plain skill name; project
    /// ids are `project:<uuid>/<name>`.
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub source: Option<String>,
    pub source_type: Option<String>,
    pub source_link: Option<SkillSourceLink>,
    pub source_version: Option<String>,
    pub management: ManagementState,
    pub updated_at: Option<String>,
    pub canonical_path: Option<String>,
    pub attachments: Vec<AgentAttachment>,
    pub local_modification: LocalModification,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InventoryAgent {
    pub id: String,
    pub display_name: String,
    pub universal: bool,
    /// True only when the agent's global directory resolves to the canonical
    /// store. Catalog `universal` alone is not enough (CLI over-reporting).
    pub shared: bool,
    pub global_skills_dir: Option<String>,
    /// Where this agent is defined. `catalog` agents come from the vendored
    /// CLI data; `builtin` and `user` agents are extra agents.
    pub origin: AgentOrigin,
    /// False only for extra agents whose detection path does not exist. They
    /// are listed so a freshly added definition is visible, but they cannot be
    /// installed to or attached.
    pub detected: bool,
    /// Configured project-relative skills directory (extras only). The manage
    /// agents dialog edits this value; project targets and scans derive from it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project_skills_dir: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AnomalyGroup {
    pub count: usize,
    pub examples: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AnomalySummary {
    pub total: usize,
    pub stale: AnomalyGroup,
    pub unmanaged: AnomalyGroup,
    pub broken: AnomalyGroup,
    pub modified: AnomalyGroup,
    /// Project paths whose resolved location escapes the registered root.
    pub escape: AnomalyGroup,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InventorySnapshot {
    pub skills: Vec<InventorySkill>,
    pub agents: Vec<InventoryAgent>,
    /// Scope install/attach target set (spec §3.5). Project scope includes
    /// globally detected catalog agents and configured extras whose project
    /// directory does not exist yet.
    pub install_targets: Vec<InventoryAgent>,
    pub anomalies: AnomalySummary,
    pub warnings: Vec<String>,
    pub generated_at_epoch_ms: u64,
}

/// A detected agent resolved to an absolute global skills directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentDir {
    pub id: String,
    pub display_name: String,
    pub universal: bool,
    pub skills_dir: PathBuf,
}

impl AgentDir {
    pub fn from_detected(agent: &DetectedAgent, home: &Path) -> Option<Self> {
        let raw = agent.global_skills_dir.as_deref()?;
        Some(Self {
            id: agent.id.clone(),
            display_name: agent.display_name.clone(),
            universal: agent.universal,
            skills_dir: expand_tilde(raw, home)?,
        })
    }
}

/// Detect agents exactly like the environment report (same allowlisted env),
/// then resolve their global directories for scanning. Extra agents follow the
/// same rules and are appended after the catalog order.
pub fn detected_agent_dirs(paths: &AppPaths) -> Vec<AgentDir> {
    let parent = capture_process_env();
    let env = build_child_env(ChildEnvParams {
        home: paths.home(),
        node_dir: None,
        git_dir: None,
        parent: &parent,
    });
    let context = DetectionContext::new(paths.home(), paths.cli_cwd(), env);
    let mut agents = detect_agents(&context);
    let extra_definitions: Vec<AgentDefinition> = extras::load(paths)
        .agents
        .iter()
        .map(extras::ExtraAgent::definition)
        .collect();
    agents.extend(detect_definitions(&context, &extra_definitions));
    agents
        .iter()
        .filter_map(|agent| AgentDir::from_detected(agent, paths.home()))
        .collect()
}

pub fn read(paths: &AppPaths) -> Result<InventorySnapshot, AppError> {
    crate::read_model::ReadModel::new(paths.clone()).snapshot(&crate::scope::ScopeId::global())
}

/// One-shot injectable entry point for tests and fixtures. Production reads go
/// through the shared `ReadModel` held by `AppState`.
pub fn read_with_agents(
    paths: &AppPaths,
    agents: &[AgentDir],
) -> Result<InventorySnapshot, AppError> {
    crate::read_model::snapshot_with_agents(paths, agents)
}

/// Agent rows shared by the read model. Global inventories append extra agents
/// whose global detection path is missing; project inventories only list agent
/// dirs that exist inside the project root.
pub(crate) fn agent_rows(
    paths: &AppPaths,
    agents: &[AgentDir],
    canonical_dir: &Path,
    extra_agents: &extras::ExtraAgents,
    include_undetected_extras: bool,
) -> Vec<InventoryAgent> {
    let mut rows: Vec<InventoryAgent> = agents
        .iter()
        .map(|agent| InventoryAgent {
            id: agent.id.clone(),
            display_name: agent.display_name.clone(),
            universal: agent.universal,
            shared: same_dir(&agent.skills_dir, canonical_dir),
            global_skills_dir: Some(paths.display(&agent.skills_dir)),
            origin: origin_of(extra_agents, &agent.id),
            detected: true,
            project_skills_dir: extra_project_dir(extra_agents, &agent.id),
        })
        .collect();
    if include_undetected_extras {
        for extra in &extra_agents.agents {
            if extra.requires_existing_skills_dir()
                || agents.iter().any(|agent| agent.id == extra.id)
                || extra_is_detected(paths, extra)
            {
                continue;
            }
            rows.push(InventoryAgent {
                id: extra.id.clone(),
                display_name: extra.display_name.clone(),
                universal: false,
                shared: false,
                global_skills_dir: Some(extra.skills_dir.clone()),
                origin: origin_of(extra_agents, &extra.id),
                detected: false,
                project_skills_dir: extra.project_skills_dir.clone(),
            });
        }
    }
    rows
}

/// Install/attach target rows for one scope. These are UI-visible agents even
/// when their target directory does not exist yet; `detected` means "eligible
/// in this scope", which is what attach eligibility consumes.
pub(crate) fn install_target_rows(
    paths: &AppPaths,
    layout: &crate::scope_layout::ScopeLayout,
    detected: &[AgentDir],
) -> Vec<InventoryAgent> {
    layout
        .install_targets(detected)
        .into_iter()
        .map(|agent| InventoryAgent {
            shared: same_dir(&agent.skills_dir, &layout.canonical_dir),
            id: agent.id.clone(),
            display_name: agent.display_name.clone(),
            universal: agent.universal,
            global_skills_dir: Some(paths.display(&agent.skills_dir)),
            origin: origin_of(&layout.extras, &agent.id),
            detected: true,
            project_skills_dir: extra_project_dir(&layout.extras, &agent.id),
        })
        .collect()
}

fn extra_project_dir(extra_agents: &extras::ExtraAgents, id: &str) -> Option<String> {
    extra_agents
        .agents
        .iter()
        .find(|agent| agent.id == id)
        .and_then(|agent| agent.project_skills_dir.clone())
}

fn origin_of(extra_agents: &extras::ExtraAgents, id: &str) -> AgentOrigin {
    match extra_agents.agents.iter().find(|agent| agent.id == id) {
        Some(agent) if agent.builtin => AgentOrigin::Builtin,
        Some(_) => AgentOrigin::User,
        None => AgentOrigin::Catalog,
    }
}

fn extra_is_detected(paths: &AppPaths, extra: &extras::ExtraAgent) -> bool {
    let Some(raw) = extra.definition().detect_paths.into_iter().next() else {
        return false;
    };
    expand_tilde(&raw, paths.home())
        .unwrap_or_else(|| PathBuf::from(raw))
        .exists()
}

/// Resolve one inventory row to its real paths. Used by detail and open
/// commands so the frontend never supplies a path.
#[derive(Debug, Clone)]
pub struct LocatedSkill {
    pub name: String,
    pub management: ManagementState,
    pub canonical_path: Option<PathBuf>,
    pub primary_path: Option<PathBuf>,
    pub attachments: Vec<AttachmentLocation>,
    pub lock_entry: Option<LockEntry>,
}

impl LocatedSkill {
    pub(crate) fn directory_name(&self) -> String {
        self.lock_entry
            .as_ref()
            .map_or_else(|| self.name.clone(), LockEntry::directory_name)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttachmentLocation {
    pub agent_id: String,
    pub agent_name: String,
    pub path: PathBuf,
    pub mode: AttachmentMode,
}

pub(crate) fn locate_in_catalog(catalog: &Catalog, name: &str) -> Option<LocatedSkill> {
    let canonical_path = catalog.canonical.get(name).cloned();
    let aggregate = catalog.aggregates.get(name);
    let lock_entry = catalog.lock.get(name).cloned();
    let has_real_content = canonical_path.is_some()
        || aggregate
            .map(|aggregate| aggregate.has_real_content)
            .unwrap_or(false);

    let management = match (&lock_entry, canonical_path.is_some(), has_real_content) {
        (Some(_), true, _) => ManagementState::Managed,
        (Some(_), false, true) => ManagementState::CopyOnly,
        (Some(_), false, false) => return None,
        (None, false, false) => return None,
        (None, _, _) => ManagementState::Unmanaged,
    };

    let primary_path = canonical_path
        .clone()
        .or_else(|| aggregate.and_then(|aggregate| aggregate.primary.clone()));

    Some(LocatedSkill {
        name: name.to_string(),
        management,
        canonical_path,
        primary_path,
        attachments: aggregate
            .map(|aggregate| aggregate.attachments.clone())
            .unwrap_or_default(),
        lock_entry,
    })
}

#[derive(Debug)]
pub(crate) struct Catalog {
    pub(crate) lock: ScopedLock,
    pub(crate) canonical_dir: PathBuf,
    pub(crate) canonical: BTreeMap<String, PathBuf>,
    pub(crate) aggregates: BTreeMap<String, Aggregate>,
    pub(crate) names: BTreeSet<String>,
    pub(crate) warnings: Vec<String>,
    /// Skill/dir labels whose resolved location escapes the project root.
    pub(crate) escapes: Vec<String>,
}

/// Global catalog: strict v3 lock plus the detected global agent dirs.
pub(crate) fn build_catalog(paths: &AppPaths, agents: &[AgentDir]) -> Result<Catalog, AppError> {
    // Strict lock read happens first: corruption must never degrade into an
    // empty list or partial scan.
    let lock = ScopedLock::global(&paths.lock_path())?;
    build_catalog_from(lock, &paths.canonical_skills_dir(), agents, None, &[])
}

/// Project catalog: strict v1 lock plus the project agent dirs from the scope
/// layout. Every scanned path must stay inside `project_root`; escapes are
/// reported, never followed for content.
pub(crate) fn build_project_catalog(
    project_root: &Path,
    canonical_dir: &Path,
    lock_path: &Path,
    agents: &[AgentDir],
) -> Result<Catalog, AppError> {
    let lock = ScopedLock::project(lock_path)?;
    build_catalog_from(lock, canonical_dir, agents, Some(project_root), &[])
}

pub(crate) fn build_catalog_from(
    lock: ScopedLock,
    canonical_dir: &Path,
    agents: &[AgentDir],
    project_root: Option<&Path>,
    requested_names: &[&str],
) -> Result<Catalog, AppError> {
    let mut warnings = Vec::new();
    let mut escapes = Vec::new();
    let included = |directory: &str| {
        requested_names.is_empty() || requested_names.contains(&lock.name_for_directory(directory))
    };
    let folders = scan_canonical(
        canonical_dir,
        project_root,
        &included,
        &mut warnings,
        &mut escapes,
    );
    let mut canonical = BTreeMap::new();
    for (directory, path) in folders {
        let name = lock.name_for_directory(&directory).to_string();
        if canonical.insert(name.clone(), path).is_some() {
            return Err(AppError::skill_conflict(
                &name,
                tr!("inventory.multiple_dirs_same_record"),
            ));
        }
    }
    let scanned_agents = scan_agents(
        agents,
        canonical_dir,
        &canonical,
        &lock,
        project_root,
        &included,
        &mut warnings,
        &mut escapes,
    );

    let mut aggregates: BTreeMap<String, Aggregate> = BTreeMap::new();
    for scanned in &scanned_agents {
        if scanned.shared {
            for (name, path) in &canonical {
                let aggregate = aggregates.entry(name.clone()).or_default();
                aggregate.has_real_content = true;
                aggregate.attachments.push(AttachmentLocation {
                    agent_id: scanned.agent.id.clone(),
                    agent_name: scanned.agent.display_name.clone(),
                    path: path.clone(),
                    mode: AttachmentMode::Native,
                });
            }
        } else {
            for entry in &scanned.entries {
                let aggregate = aggregates.entry(entry.name.clone()).or_default();
                if aggregate
                    .attachments
                    .iter()
                    .any(|a| a.agent_id == scanned.agent.id)
                {
                    return Err(AppError::skill_conflict(
                        &entry.name,
                        tr!("inventory.multiple_agent_dirs_same_record"),
                    ));
                }
                if entry.mode != AttachmentMode::Broken {
                    aggregate.has_real_content = true;
                    if aggregate.primary.is_none() {
                        aggregate.primary = Some(entry.path.clone());
                    }
                }
                aggregate.attachments.push(AttachmentLocation {
                    agent_id: scanned.agent.id.clone(),
                    agent_name: scanned.agent.display_name.clone(),
                    path: entry.path.clone(),
                    mode: entry.mode,
                });
            }
        }
    }

    let mut names: BTreeSet<String> = BTreeSet::new();
    names.extend(canonical.keys().cloned());
    names.extend(aggregates.keys().cloned());
    names.extend(
        lock.entries()
            .keys()
            .filter(|name| requested_names.is_empty() || requested_names.contains(&name.as_str()))
            .cloned(),
    );

    Ok(Catalog {
        lock,
        canonical_dir: canonical_dir.to_path_buf(),
        canonical,
        aggregates,
        names,
        warnings,
        escapes,
    })
}

#[derive(Debug, Default)]
pub(crate) struct Aggregate {
    pub(crate) attachments: Vec<AttachmentLocation>,
    pub(crate) has_real_content: bool,
    pub(crate) primary: Option<PathBuf>,
}

#[derive(Debug)]
struct ScannedAgent<'a> {
    agent: &'a AgentDir,
    shared: bool,
    entries: Vec<ScannedEntry>,
}

#[derive(Debug)]
struct ScannedEntry {
    name: String,
    path: PathBuf,
    mode: AttachmentMode,
}

fn scan_canonical(
    canonical_dir: &Path,
    project_root: Option<&Path>,
    included: &impl Fn(&str) -> bool,
    warnings: &mut Vec<String>,
    escapes: &mut Vec<String>,
) -> BTreeMap<String, PathBuf> {
    let mut canonical = BTreeMap::new();
    if let Some(root) = project_root {
        match project_path::existing(root, canonical_dir) {
            Err(PathError::InvalidRoot | PathError::InvalidPath | PathError::LexicalEscape(_)) => {
                warnings.push(tr!("inventory.canonical_outside_root", path = canonical_dir.display()));
                escapes.push("canonical store".to_string());
                return canonical;
            }
            Err(PathError::Missing(_)) => return canonical,
            Err(PathError::PhysicalEscape(target)) => {
                warnings.push(tr!("inventory.canonical_symlink_escape", path = canonical_dir.display(), target = target.display()));
                escapes.push("canonical store".to_string());
                return canonical;
            }
            Err(PathError::Resolve { error, .. }) => {
                warnings.push(tr!("inventory.canonical_symlink_unresolvable", path = canonical_dir.display(), error = error));
                return canonical;
            }
            Err(PathError::Inspect { error, .. }) => {
                warnings.push(tr!("inventory.canonical_check_failed", error = error));
                return canonical;
            }
            Err(PathError::NoAncestor) => return canonical,
            Ok(facts) if !facts.is_dir() => {
                warnings.push(tr!("inventory.canonical_not_directory", path = canonical_dir.display()));
                return canonical;
            }
            Ok(_) => {}
        }
    }

    let entries = match read_entries(canonical_dir, included) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return canonical,
        Err(error) => {
            warnings.push(tr!("inventory.canonical_read_failed", error = error));
            return canonical;
        }
    };
    for (name, path) in entries {
        // A canonical entry is a skill when the path (possibly a symlink in
        // link mode) resolves to a directory, even if SKILL.md is missing.
        if fs::metadata(&path)
            .map(|metadata| metadata.is_dir())
            .unwrap_or(false)
        {
            if let Some(root) = project_root
                && project_path::existing(root, &path).is_err()
            {
                warnings.push(tr!("inventory.skill_canonical_outside_root", name = name, path = path.display()));
                escapes.push(name.clone());
            }
            canonical.insert(name, path);
        }
    }
    canonical
}

fn scan_agents<'a>(
    agents: &'a [AgentDir],
    canonical_dir: &Path,
    canonical: &BTreeMap<String, PathBuf>,
    lock: &ScopedLock,
    project_root: Option<&Path>,
    included: &impl Fn(&str) -> bool,
    warnings: &mut Vec<String>,
    escapes: &mut Vec<String>,
) -> Vec<ScannedAgent<'a>> {
    agents
        .iter()
        .map(|agent| {
            let shared = same_dir(&agent.skills_dir, canonical_dir);
            if shared {
                return ScannedAgent {
                    agent,
                    shared,
                    entries: Vec::new(),
                };
            }
            let mut entries = Vec::new();
            if let Some(root) = project_root {
                // Re-check injected dirs independently of ScopeLayout. Whole
                // directories that escape through any parent are never scanned.
                let readable = match project_path::existing(root, &agent.skills_dir) {
                    Err(
                        PathError::InvalidRoot
                        | PathError::InvalidPath
                        | PathError::LexicalEscape(_),
                    ) => {
                        warnings.push(tr!("inventory.agent_dir_outside_root", agent = agent.display_name, path = agent.skills_dir.display()));
                        escapes.push(format!(
                            "{} · {}",
                            agent.display_name,
                            agent.skills_dir.display()
                        ));
                        false
                    }
                    Err(PathError::Missing(_) | PathError::NoAncestor) => false,
                    Err(PathError::Inspect { error, .. }) => {
                        warnings.push(tr!("inventory.agent_dir_check_failed", agent = agent.display_name, error = error));
                        false
                    }
                    Err(PathError::Resolve { error, .. }) => {
                        warnings.push(tr!("inventory.agent_dir_symlink_unresolvable", agent = agent.display_name, error = error));
                        false
                    }
                    Err(PathError::PhysicalEscape(target)) => {
                        warnings.push(tr!("inventory.agent_dir_escape", agent = agent.display_name, path = agent.skills_dir.display(), target = target.display()));
                        escapes.push(format!(
                            "{} · {}",
                            agent.display_name,
                            agent.skills_dir.display()
                        ));
                        false
                    }
                    Ok(facts) if !facts.is_dir() => {
                        warnings.push(tr!("inventory.agent_dir_not_directory", agent = agent.display_name, path = agent.skills_dir.display()));
                        false
                    }
                    Ok(_) => true,
                };
                if !readable {
                    return ScannedAgent {
                        agent,
                        shared,
                        entries,
                    };
                }
            }
            match read_entries(&agent.skills_dir, included) {
                Ok(found) => {
                    for (name, path) in found {
                        let name = lock.name_for_directory(&name).to_string();
                        let Ok(metadata) = fs::symlink_metadata(&path) else {
                            continue;
                        };
                        let mode = if metadata.file_type().is_symlink() {
                            match fs::metadata(&path) {
                                Ok(target) if target.is_dir() => AttachmentMode::Link,
                                _ => AttachmentMode::Broken,
                            }
                        } else if metadata.is_dir() {
                            let relevant = lock.contains(&name)
                                || canonical.contains_key(&name)
                                || path.join("SKILL.md").is_file();
                            if !relevant {
                                continue;
                            }
                            AttachmentMode::Copy
                        } else {
                            continue;
                        };
                        if let Some(root) = project_root
                            && let Err(PathError::PhysicalEscape(_) | PathError::LexicalEscape(_)) =
                                project_path::existing(root, &path)
                        {
                            warnings.push(tr!("inventory.skill_link_outside_root", name = name, agent = agent.display_name, path = path.display()));
                            escapes.push(format!("{name} · {}", agent.display_name));
                        }
                        entries.push(ScannedEntry { name, path, mode });
                    }
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => warnings.push(tr!("inventory.agent_skill_dir_read_failed", agent = agent.display_name, error = error)),
            }
            ScannedAgent {
                agent,
                shared,
                entries,
            }
        })
        .collect()
}

fn read_entries(
    dir: &Path,
    included: &impl Fn(&str) -> bool,
) -> std::io::Result<Vec<(String, PathBuf)>> {
    let mut entries = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let file_name = entry.file_name();
        let name = file_name.to_string_lossy();
        if name.starts_with('.') || !included(&name) {
            continue;
        }
        entries.push((name.into_owned(), entry.path()));
    }
    Ok(entries)
}

pub(crate) fn same_dir(left: &Path, right: &Path) -> bool {
    match (crate::fsutil::canonicalize(left), crate::fsutil::canonicalize(right)) {
        (Ok(left), Ok(right)) => left == right,
        _ => left == right,
    }
}

fn expand_tilde(raw: &str, home: &Path) -> Option<PathBuf> {
    if raw == "~" {
        Some(home.to_path_buf())
    } else if let Some(rest) = raw.strip_prefix("~/") {
        Some(home.join(rest))
    } else if raw.starts_with('/') {
        Some(PathBuf::from(raw))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::ErrorCode;
    use crate::fsutil::test_symlink as symlink;

    struct Fixture {
        _tmp: tempfile::TempDir,
        paths: AppPaths,
        agents: Vec<AgentDir>,
        claude: PathBuf,
        gemini: PathBuf,
        codex: PathBuf,
    }

    impl Fixture {
        fn new() -> Self {
            let tmp = tempfile::tempdir().unwrap();
            let home = tmp.path().join("home");
            fs::create_dir_all(home.join(".agents/skills")).unwrap();
            fs::create_dir_all(home.join(".claude/skills")).unwrap();
            fs::create_dir_all(home.join(".gemini/skills")).unwrap();
            let claude = home.join(".claude/skills");
            let gemini = home.join(".gemini/skills");
            let codex = home.join(".agents/skills");
            let paths = AppPaths::new(&home, tmp.path().join("app-data"));
            let agents = vec![
                AgentDir {
                    id: "claude-code".to_string(),
                    display_name: "Claude Code".to_string(),
                    universal: false,
                    skills_dir: claude.clone(),
                },
                AgentDir {
                    id: "gemini-cli".to_string(),
                    display_name: "Gemini CLI".to_string(),
                    universal: true,
                    skills_dir: gemini.clone(),
                },
                AgentDir {
                    id: "codex".to_string(),
                    display_name: "Codex".to_string(),
                    universal: true,
                    skills_dir: codex.clone(),
                },
            ];
            Self {
                _tmp: tmp,
                paths,
                agents,
                claude,
                gemini,
                codex,
            }
        }

        fn write_lock(&self, names: &[&str]) {
            let mut skills = serde_json::Map::new();
            for name in names {
                skills.insert((*name).to_string(), lock_entry(name));
            }
            self.write_lock_entries(skills);
        }

        fn write_lock_with_hashes(&self, entries: &[(&str, &str)]) {
            let mut skills = serde_json::Map::new();
            for (name, hash) in entries {
                let mut entry = lock_entry(name);
                entry["skillFolderHash"] = serde_json::json!(hash);
                skills.insert((*name).to_string(), entry);
            }
            self.write_lock_entries(skills);
        }

        fn write_lock_entries(&self, skills: serde_json::Map<String, serde_json::Value>) {
            let lock = serde_json::json!({
                "version": 3,
                "skills": skills,
                "dismissed": { "findSkillsPrompt": true }
            });
            fs::create_dir_all(self.paths.agents_root()).unwrap();
            fs::write(self.paths.lock_path(), lock.to_string()).unwrap();
        }

        fn canonical_skill(&self, name: &str, description: &str) -> PathBuf {
            let dir = self.paths.canonical_skills_dir().join(name);
            fs::create_dir_all(&dir).unwrap();
            fs::write(
                dir.join("SKILL.md"),
                format!("---\nname: {name}\ndescription: {description}\n---\n\n# {name}\n"),
            )
            .unwrap();
            dir
        }

        fn agent_copy(&self, root: &Path, name: &str, description: &str) -> PathBuf {
            let dir = root.join(name);
            fs::create_dir_all(&dir).unwrap();
            fs::write(
                dir.join("SKILL.md"),
                format!("---\nname: {name}\ndescription: {description}\n---\n"),
            )
            .unwrap();
            dir
        }

        fn link(&self, root: &Path, name: &str, target: &Path) {
            symlink(target, root.join(name)).unwrap();
        }

        fn read(&self) -> InventorySnapshot {
            read_with_agents(&self.paths, &self.agents).unwrap()
        }
    }

    fn lock_entry(name: &str) -> serde_json::Value {
        serde_json::json!({
            "source": format!("acme/{name}"),
            "sourceType": "github",
            "sourceUrl": format!("https://github.com/acme/{name}.git"),
            "skillPath": format!("skills/{name}/SKILL.md"),
            "skillFolderHash": "0123456789abcdef0123456789abcdef01234567",
            "installedAt": "2026-01-01T00:00:00.000Z",
            "updatedAt": "2026-02-03T04:05:06.000Z"
        })
    }

    #[test]
    fn source_links_follow_the_resolved_repository_and_ignore_unusable_urls() {
        let fixture = Fixture::new();
        fixture.canonical_skill("alpha", "managed");
        let link = |url: &str| {
            let mut entry = lock_entry("alpha");
            entry["sourceType"] = "gitlab".into();
            entry["sourceUrl"] = url.into();
            fixture.write_lock_entries([("alpha".to_string(), entry)].into_iter().collect());
            skill(&fixture.read(), "alpha").source_link.clone()
        };
        assert_eq!(
            link("https://git.example.org/Team/Tools/Skills.git"),
            Some(SkillSourceLink {
                platform: "GitLab",
                url: "https://git.example.org/Team/Tools/Skills".into(),
            })
        );
        for url in ["https://user@git.example.org/team/tools", "file:///tmp/repo"] {
            assert_eq!(link(url), None);
        }
    }

    #[test]
    fn normalized_copy_only_names_resolve_to_the_original_lock_entry() {
        let fixture = Fixture::new();
        fixture.write_lock(&["My Skill"]);
        let copy = fixture.agent_copy(&fixture.claude, "my-skill", "copy");
        let catalog = build_catalog(&fixture.paths, &fixture.agents).unwrap();
        let located = locate_in_catalog(&catalog, "My Skill").unwrap();
        assert_eq!(located.management, ManagementState::CopyOnly);
        assert_eq!(located.primary_path, Some(copy));
        assert_eq!(located.attachments.len(), 1);
        assert!(locate_in_catalog(&catalog, "my-skill").is_none());
    }

    #[test]
    fn original_and_normalized_folders_cannot_silently_merge() {
        let fixture = Fixture::new();
        fixture.write_lock(&["My Skill"]);
        fixture.canonical_skill("my-skill", "installed");
        fixture.canonical_skill("My Skill", "unrelated");
        assert_eq!(
            build_catalog(&fixture.paths, &fixture.agents)
                .unwrap_err()
                .code,
            ErrorCode::SkillConflict
        );
    }

    fn skill<'a>(snapshot: &'a InventorySnapshot, name: &str) -> &'a InventorySkill {
        snapshot
            .skills
            .iter()
            .find(|skill| skill.name == name)
            .unwrap_or_else(|| panic!("missing skill {name}"))
    }

    fn modes(skill: &InventorySkill) -> Vec<(String, AttachmentMode)> {
        skill
            .attachments
            .iter()
            .map(|attachment| (attachment.agent_id.clone(), attachment.mode))
            .collect()
    }

    fn detachable(skill: &InventorySkill) -> Vec<(String, bool)> {
        skill
            .attachments
            .iter()
            .map(|attachment| (attachment.agent_id.clone(), attachment.detachable))
            .collect()
    }

    #[test]
    fn project_catalog_rejects_injected_agent_dirs_outside_the_root() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("project");
        let canonical = root.join(".agents/skills");
        fs::create_dir_all(&canonical).unwrap();
        fs::write(
            root.join("skills-lock.json"),
            r#"{"version":1,"skills":{"alpha":{"source":"acme/alpha","sourceType":"github","computedHash":"abc"}}}"#,
        )
        .unwrap();
        let outside_parent = tmp.path().join("outside");
        let outside = outside_parent.join("skills");
        fs::create_dir_all(outside.join("evil")).unwrap();
        fs::write(outside.join("evil/SKILL.md"), "---\nname: evil\n---\n").unwrap();
        symlink(&outside_parent, root.join("linked-agent")).unwrap();
        // The second injected path is lexically inside but has an escaping
        // parent and an ordinary final directory. Layout filtering cannot be
        // relied on by the catalog interface.
        for (skills_dir, expected_warning) in [
            (outside, "不在项目根内"),
            (root.join("linked-agent/skills"), "逃逸项目根"),
        ] {
            let agents = vec![AgentDir {
                id: "evil-agent".to_string(),
                display_name: "Evil Agent".to_string(),
                universal: false,
                skills_dir,
            }];
            let catalog =
                build_project_catalog(&root, &canonical, &root.join("skills-lock.json"), &agents)
                    .unwrap();
            assert!(!catalog.aggregates.contains_key("evil"));
            assert!(
                catalog
                    .warnings
                    .iter()
                    .any(|warning| warning.contains(expected_warning)),
                "{:?}",
                catalog.warnings
            );
            assert!(!catalog.escapes.is_empty());
        }
    }

    #[test]
    fn classifies_managed_copy_only_unmanaged_agent_only_and_stale() {
        let fixture = Fixture::new();
        fixture.write_lock(&["alpha", "beta", "epsilon", "ghost", "zeta"]);

        let alpha = fixture.canonical_skill("alpha", "managed alpha");
        fixture.link(&fixture.claude, "alpha", &alpha);
        fixture.link(&fixture.gemini, "alpha", &alpha);
        fixture.canonical_skill("gamma", "unmanaged canonical");
        fixture.agent_copy(&fixture.claude, "delta", "agent only");
        // Copy-only: no canonical, a real copy inside Claude Code.
        fixture.agent_copy(&fixture.claude, "beta", "copy only beta");
        // Managed skill with one dangling link.
        let epsilon = fixture.canonical_skill("epsilon", "broken link");
        fixture.link(&fixture.claude, "epsilon", &epsilon);
        crate::fsutil::remove_symlink(&fixture.claude.join("epsilon")).unwrap();
        symlink(
            fixture.claude.join("missing-target"),
            fixture.claude.join("epsilon"),
        )
        .unwrap();
        // Managed skill without SKILL.md.
        fs::create_dir_all(fixture.paths.canonical_skills_dir().join("zeta")).unwrap();

        let snapshot = fixture.read();

        let alpha = skill(&snapshot, "alpha");
        assert_eq!(alpha.management, ManagementState::Managed);
        assert_eq!(alpha.source.as_deref(), Some("acme/alpha"));
        assert_eq!(
            alpha.source_link,
            Some(SkillSourceLink {
                platform: "GitHub",
                url: "https://github.com/acme/alpha".into(),
            })
        );
        assert_eq!(alpha.description.as_deref(), Some("managed alpha"));
        assert_eq!(
            alpha.updated_at.as_deref(),
            Some("2026-02-03T04:05:06.000Z")
        );
        assert_eq!(
            alpha.canonical_path.as_deref(),
            Some("~/.agents/skills/alpha")
        );
        assert_eq!(
            modes(alpha),
            vec![
                ("claude-code".to_string(), AttachmentMode::Link),
                ("gemini-cli".to_string(), AttachmentMode::Link),
                ("codex".to_string(), AttachmentMode::Native),
            ]
        );
        assert_eq!(
            detachable(alpha),
            vec![
                ("claude-code".to_string(), true),
                // Universal-by-catalog agents read canonical; an extra legacy
                // link is not a detachable mount.
                ("gemini-cli".to_string(), false),
                ("codex".to_string(), false),
            ]
        );

        let beta = skill(&snapshot, "beta");
        assert_eq!(beta.management, ManagementState::CopyOnly);
        assert_eq!(beta.description.as_deref(), Some("copy only beta"));
        assert!(beta.canonical_path.is_none());
        assert_eq!(
            modes(beta),
            vec![("claude-code".to_string(), AttachmentMode::Copy)]
        );
        assert_eq!(
            detachable(beta),
            vec![("claude-code".to_string(), false)],
            "copy-only skills have no detach action"
        );

        let gamma = skill(&snapshot, "gamma");
        assert_eq!(gamma.management, ManagementState::Unmanaged);
        assert!(gamma.source.is_none());
        assert!(gamma.source_link.is_none());
        assert!(gamma.updated_at.is_none());
        assert_eq!(gamma.description.as_deref(), Some("unmanaged canonical"));
        assert_eq!(
            modes(gamma),
            vec![("codex".to_string(), AttachmentMode::Native)]
        );

        let delta = skill(&snapshot, "delta");
        assert_eq!(delta.management, ManagementState::Unmanaged);
        assert!(delta.canonical_path.is_none());
        assert_eq!(
            modes(delta),
            vec![("claude-code".to_string(), AttachmentMode::Copy)]
        );
        assert_eq!(
            detachable(delta),
            vec![("claude-code".to_string(), false)],
            "unmanaged agent-only skills have no detach action"
        );

        let epsilon = skill(&snapshot, "epsilon");
        assert_eq!(epsilon.management, ManagementState::Managed);
        assert_eq!(
            modes(epsilon),
            vec![
                ("claude-code".to_string(), AttachmentMode::Broken),
                ("codex".to_string(), AttachmentMode::Native),
            ]
        );

        let zeta = skill(&snapshot, "zeta");
        assert!(zeta.description.is_none());
        assert!(
            zeta.warnings
                .iter()
                .any(|warning| warning.contains("SKILL.md")),
            "{:?}",
            zeta.warnings
        );

        assert!(snapshot.skills.iter().all(|skill| skill.name != "ghost"));
        assert_eq!(snapshot.anomalies.stale.count, 1);
        assert_eq!(snapshot.anomalies.stale.examples, vec!["ghost"]);
        assert_eq!(snapshot.anomalies.unmanaged.count, 2);
        assert_eq!(snapshot.anomalies.broken.count, 1);
        assert_eq!(
            snapshot.anomalies.broken.examples,
            vec!["epsilon · Claude Code"]
        );
        // Fixture lock hashes are not the real folder tree hashes, so managed
        // rows start as "本地改动?" until a verified baseline exists.
        assert_eq!(
            snapshot.anomalies.modified.count, 4,
            "{:?}",
            snapshot.anomalies.modified
        );
        assert_eq!(
            snapshot.anomalies.modified.examples,
            vec![
                "alpha · 本地改动?",
                "beta · 本地改动?",
                "epsilon · 本地改动?"
            ]
        );
        assert_eq!(snapshot.anomalies.total, 8);
        assert_eq!(alpha.local_modification, LocalModification::Unknown);
        assert_eq!(beta.local_modification, LocalModification::Unknown);
        assert_eq!(gamma.local_modification, LocalModification::Unknown);
        assert_eq!(epsilon.local_modification, LocalModification::Unknown);
        assert_eq!(zeta.local_modification, LocalModification::Unknown);
        assert_eq!(snapshot.agents.len(), 4);
        let codex = snapshot
            .agents
            .iter()
            .find(|agent| agent.id == "codex")
            .unwrap();
        assert!(codex.shared);
        let gemini = snapshot
            .agents
            .iter()
            .find(|agent| agent.id == "gemini-cli")
            .unwrap();
        assert!(gemini.universal);
        assert!(!gemini.shared, "universal flag alone must not imply shared");
        // The builtin extra agent is listed even though its detection path
        // does not exist under the fixture home.
        let workbuddy = snapshot
            .agents
            .iter()
            .find(|agent| agent.id == "workbuddy")
            .unwrap();
        assert!(!workbuddy.detected);
        assert_eq!(workbuddy.origin, AgentOrigin::Builtin);
        assert_eq!(
            workbuddy.global_skills_dir.as_deref(),
            Some("~/.workbuddy/skills")
        );
    }

    #[test]
    fn codex_legacy_attachments_are_visible_only_when_the_skills_directory_exists() {
        let fixture = Fixture::new();
        let legacy = fixture.paths.home().join(".codex/skills");
        fs::create_dir_all(legacy.parent().unwrap()).unwrap();
        let before = read(&fixture.paths).unwrap();
        assert!(!before.agents.iter().any(|agent| agent.id == "codex-legacy"));
        assert!(
            !before
                .install_targets
                .iter()
                .any(|agent| agent.id == "codex-legacy")
        );

        fs::create_dir_all(&legacy).unwrap();
        let canonical = fixture.canonical_skill("alpha", "alpha");
        symlink(&canonical, legacy.join("alpha")).unwrap();
        let after = read(&fixture.paths).unwrap();
        let agent = after
            .agents
            .iter()
            .find(|agent| agent.id == "codex-legacy")
            .unwrap();
        assert_eq!(agent.display_name, "Codex（旧目录）");
        assert_eq!(agent.origin, AgentOrigin::Builtin);
        assert!(agent.detected);
        assert_eq!(agent.global_skills_dir.as_deref(), Some("~/.codex/skills"));
        let attachment = skill(&after, "alpha")
            .attachments
            .iter()
            .find(|attachment| attachment.agent_id == "codex-legacy")
            .unwrap();
        assert_eq!(attachment.path, "~/.codex/skills/alpha");
        assert_eq!(attachment.mode, AttachmentMode::Link);
    }

    #[test]
    fn matching_lock_hash_is_clean_then_the_baseline_detects_local_edits() {
        let fixture = Fixture::new();
        let alpha = fixture.canonical_skill("alpha", "original body");
        let hash = crate::baseline::git_tree_hash(&alpha).unwrap();
        fixture.write_lock_with_hashes(&[("alpha", &hash)]);
        fixture.link(&fixture.claude, "alpha", &alpha);

        let first = fixture.read();
        assert_eq!(
            skill(&first, "alpha").local_modification,
            LocalModification::Clean
        );
        assert_eq!(first.anomalies.modified.count, 0);
        let baselines: Vec<_> = fs::read_dir(fixture.paths.baselines_dir())
            .unwrap()
            .collect();
        assert_eq!(baselines.len(), 1, "first scan must record a baseline");

        fs::write(alpha.join("SKILL.md"), "locally edited").unwrap();
        let second = fixture.read();
        assert_eq!(
            skill(&second, "alpha").local_modification,
            LocalModification::Modified
        );
        assert_eq!(second.anomalies.modified.count, 1);
        assert_eq!(second.anomalies.modified.examples, vec!["alpha · 本地改动"]);
    }

    #[test]
    fn snapshot_serialization_matches_the_frontend_contract() {
        let fixture = Fixture::new();
        fixture.write_lock(&["alpha"]);
        let alpha = fixture.canonical_skill("alpha", "alpha");
        fixture.link(&fixture.claude, "alpha", &alpha);

        let snapshot = fixture.read();
        let json = serde_json::to_value(&snapshot).unwrap();
        assert_eq!(json["skills"][0]["name"], "alpha");
        assert_eq!(json["skills"][0]["management"], "managed");
        // Random fixture lock hashes cannot be compared with the local tree.
        assert_eq!(json["skills"][0]["localModification"], "unknown");
        assert!(json["anomalies"]["modified"]["count"].is_number());
        assert_eq!(json["skills"][0]["canonicalPath"], "~/.agents/skills/alpha");
        assert_eq!(json["skills"][0]["updatedAt"], "2026-02-03T04:05:06.000Z");
        assert_eq!(
            json["skills"][0]["attachments"][0]["agentId"],
            "claude-code"
        );
        assert_eq!(json["skills"][0]["attachments"][0]["mode"], "link");
        assert_eq!(
            json["skills"][0]["attachments"][0]["detachable"], true,
            "managed link on a non-universal agent"
        );
        assert_eq!(json["agents"][2]["shared"], true);
        assert_eq!(json["agents"][0]["origin"], "catalog");
        assert_eq!(json["agents"][0]["detected"], true);
        assert_eq!(json["agents"][3]["origin"], "builtin");
        assert_eq!(json["agents"][3]["detected"], false);
        assert!(json["anomalies"]["stale"]["count"].is_number());
        assert!(json["generatedAtEpochMs"].is_number());
    }

    #[test]
    fn universal_agent_only_receives_physical_mounts_not_every_canonical_skill() {
        let fixture = Fixture::new();
        fixture.write_lock(&["alpha", "beta"]);
        let alpha = fixture.canonical_skill("alpha", "alpha");
        fixture.canonical_skill("beta", "beta");
        fixture.link(&fixture.gemini, "alpha", &alpha);

        let snapshot = fixture.read();
        assert_eq!(
            modes(skill(&snapshot, "alpha")),
            vec![
                ("gemini-cli".to_string(), AttachmentMode::Link),
                ("codex".to_string(), AttachmentMode::Native),
            ]
        );
        // Gemini is flagged universal by the catalog but does not share the
        // canonical directory, so it must not inherit beta.
        assert_eq!(
            modes(skill(&snapshot, "beta")),
            vec![("codex".to_string(), AttachmentMode::Native)]
        );
    }

    #[test]
    fn copy_only_can_be_reached_through_a_symlink_without_canonical() {
        let fixture = Fixture::new();
        fixture.write_lock(&["beta"]);
        let external = fixture._tmp.path().join("external/beta");
        fs::create_dir_all(&external).unwrap();
        fs::write(
            external.join("SKILL.md"),
            "---\nname: beta\ndescription: linked copy\n---\n",
        )
        .unwrap();
        fixture.link(&fixture.claude, "beta", &external);

        let snapshot = fixture.read();
        let beta = skill(&snapshot, "beta");
        assert_eq!(beta.management, ManagementState::CopyOnly);
        assert_eq!(beta.description.as_deref(), Some("linked copy"));
        assert_eq!(
            modes(beta),
            vec![("claude-code".to_string(), AttachmentMode::Link)]
        );
    }

    #[cfg(unix)]
    #[test]
    fn unreadable_skill_md_degrades_only_that_row() {
        use std::os::unix::fs::PermissionsExt;
        let fixture = Fixture::new();
        let alpha = fixture.canonical_skill("alpha", "Alpha description");
        fixture.canonical_skill("beta", "Beta description");
        fixture.write_lock(&["alpha", "beta"]);
        let alpha_md = alpha.join("SKILL.md");
        fs::set_permissions(&alpha_md, fs::Permissions::from_mode(0o000)).unwrap();

        let snapshot = fixture.read();
        fs::set_permissions(&alpha_md, fs::Permissions::from_mode(0o644)).unwrap();

        let alpha = snapshot
            .skills
            .iter()
            .find(|skill| skill.name == "alpha")
            .expect("alpha row must survive a permission error");
        assert!(alpha.description.is_none());
        assert!(
            alpha
                .warnings
                .iter()
                .any(|warning| warning.contains("无法读取")),
            "{:?}",
            alpha.warnings
        );
        let beta = snapshot
            .skills
            .iter()
            .find(|skill| skill.name == "beta")
            .expect("beta row stays readable");
        assert_eq!(beta.description.as_deref(), Some("Beta description"));
        assert!(beta.warnings.is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn unreadable_agent_dir_degrades_to_a_warning_and_other_rows_survive() {
        use std::os::unix::fs::PermissionsExt;
        let fixture = Fixture::new();
        fixture.canonical_skill("alpha", "Alpha description");
        fixture.write_lock(&["alpha"]);
        fs::set_permissions(&fixture.claude, fs::Permissions::from_mode(0o000)).unwrap();

        let snapshot = fixture.read();
        fs::set_permissions(&fixture.claude, fs::Permissions::from_mode(0o755)).unwrap();

        assert!(
            snapshot
                .warnings
                .iter()
                .any(|warning| warning.contains("Claude Code") && warning.contains("无法读取")),
            "{:?}",
            snapshot.warnings
        );
        assert!(
            snapshot.skills.iter().any(|skill| skill.name == "alpha"),
            "the canonical row must still be listed"
        );
    }

    #[test]
    fn missing_lock_reads_unmanaged_skills_without_errors() {
        let fixture = Fixture::new();
        fixture.canonical_skill("alpha", "alpha");
        fixture.agent_copy(&fixture.claude, "delta", "delta");

        let snapshot = fixture.read();
        assert_eq!(snapshot.skills.len(), 2);
        assert_eq!(
            skill(&snapshot, "alpha").management,
            ManagementState::Unmanaged
        );
        assert_eq!(
            skill(&snapshot, "delta").management,
            ManagementState::Unmanaged
        );
        assert_eq!(snapshot.anomalies.total, 2);
        assert_eq!(snapshot.anomalies.stale.count, 0);
    }

    #[test]
    fn corrupt_and_v2_locks_fail_the_whole_read() {
        let fixture = Fixture::new();
        fs::create_dir_all(fixture.paths.agents_root()).unwrap();
        fs::write(fixture.paths.lock_path(), "{not json").unwrap();
        let error = read_with_agents(&fixture.paths, &fixture.agents).unwrap_err();
        assert_eq!(error.code, ErrorCode::LockCorrupt);

        fs::write(fixture.paths.lock_path(), r#"{"version":2,"skills":{}}"#).unwrap();
        let error = read_with_agents(&fixture.paths, &fixture.agents).unwrap_err();
        assert_eq!(error.code, ErrorCode::LockUnsupportedVersion);
    }

    #[test]
    fn one_bad_skill_md_only_affects_its_row() {
        let fixture = Fixture::new();
        fixture.write_lock(&["alpha", "beta"]);
        fixture.canonical_skill("alpha", "good");
        let beta = fixture.paths.canonical_skills_dir().join("beta");
        fs::create_dir_all(&beta).unwrap();
        fs::write(
            beta.join("SKILL.md"),
            "---\ndescription: \"unterminated\n---\n",
        )
        .unwrap();

        let snapshot = fixture.read();
        assert_eq!(
            skill(&snapshot, "alpha").description.as_deref(),
            Some("good")
        );
        let beta = skill(&snapshot, "beta");
        assert!(beta.description.is_none());
        assert!(
            beta.warnings
                .iter()
                .any(|warning| warning.contains("frontmatter")),
            "{:?}",
            beta.warnings
        );
    }

    #[test]
    fn missing_frontmatter_yields_no_description_without_a_warning() {
        let fixture = Fixture::new();
        fixture.write_lock(&["alpha"]);
        let alpha = fixture.paths.canonical_skills_dir().join("alpha");
        fs::create_dir_all(&alpha).unwrap();
        fs::write(alpha.join("SKILL.md"), "# Alpha\n\nno frontmatter\n").unwrap();

        let snapshot = fixture.read();
        let alpha = skill(&snapshot, "alpha");
        assert!(alpha.description.is_none());
        assert!(alpha.warnings.is_empty());
    }

    #[test]
    fn renders_one_hundred_rows_directly() {
        let fixture = Fixture::new();
        for index in 0..100 {
            fixture.canonical_skill(&format!("skill-{index:03}"), "bulk");
        }
        let snapshot = fixture.read();
        assert_eq!(snapshot.skills.len(), 100);
        assert_eq!(snapshot.anomalies.unmanaged.count, 100);
    }

    #[test]
    fn dot_noise_and_skill_less_agent_directories_are_ignored() {
        let fixture = Fixture::new();
        fs::write(fixture.claude.join(".DS_Store"), "noise").unwrap();
        fs::create_dir_all(fixture.claude.join(".system")).unwrap();
        fs::create_dir_all(fixture.claude.join("random-dir")).unwrap();

        let snapshot = fixture.read();
        assert!(snapshot.skills.is_empty());
        assert_eq!(snapshot.anomalies.total, 0);
    }

    #[test]
    fn agent_dirs_are_optional_and_shared_detection_uses_resolved_paths() {
        let fixture = Fixture::new();
        fixture.write_lock(&["alpha"]);
        fixture.canonical_skill("alpha", "alpha");

        let agents = vec![AgentDir {
            id: "codex".to_string(),
            display_name: "Codex".to_string(),
            universal: true,
            // Same directory spelled through a symlinked alias.
            skills_dir: fixture._tmp.path().join("codex-alias"),
        }];
        symlink(&fixture.codex, fixture._tmp.path().join("codex-alias")).unwrap();

        let snapshot = read_with_agents(&fixture.paths, &agents).unwrap();
        assert_eq!(
            modes(skill(&snapshot, "alpha")),
            vec![("codex".to_string(), AttachmentMode::Native)]
        );
    }
}
