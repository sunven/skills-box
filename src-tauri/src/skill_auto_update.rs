//! Per-skill auto-update policy storage and identity.
//!
//! Stage 1 of the accepted design: persist enabled policies, derive their
//! identity from the Lock entry and expose the state view. Scheduling and the
//! unattended update run are separate; nothing in this module writes Skills.

use std::fs::{self, OpenOptions};
use std::io::Read;
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

use crate::baseline::LocalModification;
use crate::error::AppError;
use crate::tr;
use crate::inventory::{AttachmentMode, ManagementState};
use crate::lock::{LockEntry, ScopedLock};
use crate::paths::AppPaths;
use crate::scope::ScopeId;
use crate::update::github::normalize_tree_path;
use crate::update_target;

pub const STATE_VERSION: u32 = 1;
const MAX_STATE_BYTES: u64 = 1_048_576;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PolicyIdentity {
    pub scope: String,
    pub source_type: String,
    pub source_coordinate: String,
    pub item_coordinate: String,
}

pub(crate) struct Authorization {
    pub service: Arc<Service>,
    pub identity: PolicyIdentity,
}

impl PolicyIdentity {
    fn matches(&self, policy: &Policy) -> bool {
        self.scope == policy.scope
            && self.source_type == policy.source_type
            && self.source_coordinate == policy.source_coordinate
            && self.item_coordinate == policy.item_coordinate
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Policy {
    pub scope: String,
    pub source_type: String,
    pub source_coordinate: String,
    pub item_coordinate: String,
    /// Display metadata only; identity never uses this value.
    pub skill_name: String,
    #[serde(default)]
    pub consecutive_failures: u64,
    pub created_at_epoch_ms: u64,
    pub updated_at_epoch_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunTarget {
    pub kind: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunEntry {
    pub skill_id: String,
    pub skill_name: String,
    pub state: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<RunTarget>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub backup_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub log_path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunSummary {
    pub started_at_epoch_ms: u64,
    pub finished_at_epoch_ms: u64,
    pub outcome: String,
    #[serde(default)]
    pub entries: Vec<RunEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeferredRun {
    pub at_epoch_ms: u64,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StateFile {
    version: u32,
    #[serde(default)]
    policies: Vec<Policy>,
    #[serde(default)]
    last_run: Option<RunSummary>,
    #[serde(default)]
    last_deferred: Option<DeferredRun>,
}

impl Default for StateFile {
    fn default() -> Self {
        Self {
            version: STATE_VERSION,
            policies: Vec::new(),
            last_run: None,
            last_deferred: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Suspended {
    pub path: String,
    pub error: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PolicyView {
    pub skill_name: String,
    pub source: String,
    pub source_type: String,
    pub source_coordinate: String,
    pub item_coordinate: String,
    /// `active` | `unresolved` | `ambiguous`; `blocked` is added by the
    /// orchestration stage once it can evaluate runtime blockers.
    pub status: String,
    pub blockers: Vec<String>,
    pub consecutive_failures: u64,
    pub created_at_epoch_ms: u64,
    pub updated_at_epoch_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StateView {
    pub policies: Vec<PolicyView>,
    pub last_run: Option<RunSummary>,
    pub last_deferred: Option<DeferredRun>,
    pub suspended: Option<Suspended>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchedPolicy {
    pub policy: Policy,
    pub skill_id: String,
    pub skill_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillEligibility {
    pub policy_enabled: bool,
    pub permanent_eligible: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub permanent_reason: Option<String>,
}

#[derive(Debug, Clone)]
struct Inner {
    file: StateFile,
    suspended: Option<Suspended>,
}

/// Owns `skill-auto-update.json`. Reads are lock-file based; writes are atomic
/// and private. A corrupt file suspends automatic updates and is never
/// overwritten by this service.
pub struct Service {
    paths: AppPaths,
    inner: Mutex<Inner>,
}

impl Service {
    pub fn new(paths: AppPaths) -> Self {
        let path = paths.skill_auto_update_path();
        let (file, suspended) = match load(&path) {
            Ok(file) => (file, None),
            Err(error) => (
                StateFile::default(),
                Some(Suspended {
                    path: path.display().to_string(),
                    error,
                }),
            ),
        };
        Self {
            paths,
            inner: Mutex::new(Inner { file, suspended }),
        }
    }

    pub fn state(&self, scope: &ScopeId) -> Result<StateView, AppError> {
        self.require_global(scope)?;
        let lock = ScopedLock::global(&self.paths.lock_path())?;
        let inner = self.inner.lock().expect("auto-update state lock");
        Ok(view(&inner, &lock))
    }

    pub fn set_enabled(
        &self,
        scope: &ScopeId,
        skill_id: &str,
        enabled: bool,
    ) -> Result<StateView, AppError> {
        self.require_global(scope)?;
        let mut inner = self.inner.lock().expect("auto-update state lock");
        if let Some(suspended) = &inner.suspended {
            return Err(AppError::auto_update_read_failed(suspended.error.clone()));
        }

        let lock = ScopedLock::global(&self.paths.lock_path())?;
        let mut next = inner.file.clone();
        if enabled {
            self.enable(&lock, &mut next, skill_id)?;
        } else {
            disable(&lock, &mut next, skill_id)?;
        }

        if next.policies != inner.file.policies
            || next.last_run != inner.file.last_run
            || next.last_deferred != inner.file.last_deferred
        {
            persist(&self.paths, &next)?;
            inner.file = next;
        }
        Ok(view(&inner, &lock))
    }

    /// Policies that currently match exactly one Lock entry. Ambiguous and
    /// unresolved policies are intentionally excluded from unattended runs.
    pub fn matched_policies(&self, scope: &ScopeId) -> Result<Vec<MatchedPolicy>, AppError> {
        self.require_global(scope)?;
        let lock = ScopedLock::global(&self.paths.lock_path())?;
        let inner = self.inner.lock().expect("auto-update state lock");
        if let Some(suspended) = &inner.suspended {
            return Err(AppError::auto_update_read_failed(suspended.error.clone()));
        }
        let identities: Vec<(PolicyIdentity, &LockEntry)> = lock
            .entries()
            .values()
            .filter_map(|entry| {
                policy_identity(entry)
                    .ok()
                    .map(|identity| (identity, entry))
            })
            .collect();
        let mut matched: Vec<MatchedPolicy> = inner
            .file
            .policies
            .iter()
            .filter_map(|policy| {
                let matches: Vec<&LockEntry> = identities
                    .iter()
                    .filter(|(identity, _)| identity.matches(policy))
                    .map(|(_, entry)| *entry)
                    .collect();
                match matches.as_slice() {
                    [entry] => Some(MatchedPolicy {
                        policy: policy.clone(),
                        skill_id: entry.name.clone(),
                        skill_name: entry.name.clone(),
                    }),
                    _ => None,
                }
            })
            .collect();
        matched.sort_by(|left, right| left.skill_name.cmp(&right.skill_name));
        Ok(matched)
    }

    pub fn is_enabled(&self, policy: &Policy) -> bool {
        let inner = self.inner.lock().expect("auto-update state lock");
        inner.file.policies.iter().any(|current| {
            current.scope == policy.scope
                && current.source_type == policy.source_type
                && current.source_coordinate == policy.source_coordinate
                && current.item_coordinate == policy.item_coordinate
        })
    }

    pub(crate) fn authorize_write(
        &self,
        scope: &ScopeId,
        skill_id: &str,
        expected: &PolicyIdentity,
    ) -> Result<(), AppError> {
        self.require_global(scope)?;
        // A saved disable and the start of a write are ordered by this mutex.
        let inner = self.inner.lock().expect("auto-update state lock");
        if !inner.file.policies.iter().any(|policy| expected.matches(policy)) {
            return Err(AppError::auto_update_policy_changed());
        }
        let lock = ScopedLock::global(&self.paths.lock_path())?;
        let mut matches = lock
            .entries()
            .values()
            .filter(|entry| policy_identity(entry).is_ok_and(|identity| &identity == expected));
        if matches.next().is_some_and(|entry| entry.name == skill_id) && matches.next().is_none() {
            Ok(())
        } else {
            Err(AppError::auto_update_policy_changed())
        }
    }

    pub fn record_run(
        &self,
        scope: &ScopeId,
        summary: RunSummary,
        results: &[(PolicyIdentity, &str)],
    ) -> Result<(), AppError> {
        self.require_global(scope)?;
        let mut inner = self.inner.lock().expect("auto-update state lock");
        if let Some(suspended) = &inner.suspended {
            return Err(AppError::auto_update_read_failed(suspended.error.clone()));
        }
        let now = crate::time::now_ms();
        let mut next = inner.file.clone();
        for (identity, state) in results {
            let Some(policy) = next
                .policies
                .iter_mut()
                .find(|policy| identity.matches(policy))
            else {
                continue;
            };
            match *state {
                "updated" => {
                    policy.consecutive_failures = 0;
                    policy.updated_at_epoch_ms = now;
                }
                "failed" => {
                    policy.consecutive_failures = policy.consecutive_failures.saturating_add(1);
                    policy.updated_at_epoch_ms = now;
                }
                _ => {}
            }
        }
        next.last_run = Some(summary);
        next.last_deferred = None;
        persist(&self.paths, &next)?;
        inner.file = next;
        Ok(())
    }

    pub fn record_deferred(&self, scope: &ScopeId, reason: &str) -> Result<(), AppError> {
        self.require_global(scope)?;
        let mut inner = self.inner.lock().expect("auto-update state lock");
        if let Some(suspended) = &inner.suspended {
            return Err(AppError::auto_update_read_failed(suspended.error.clone()));
        }
        let mut next = inner.file.clone();
        next.last_deferred = Some(DeferredRun {
            at_epoch_ms: crate::time::now_ms(),
            reason: reason.to_string(),
        });
        persist(&self.paths, &next)?;
        inner.file = next;
        Ok(())
    }

    /// Permanent eligibility for the detail toggle. Runtime blockers such as
    /// local modifications and copy attachments are evaluated by the caller
    /// from the current read model and again by the strict update task.
    pub fn skill_eligibility(
        &self,
        scope: &ScopeId,
        skill_id: &str,
    ) -> Result<SkillEligibility, AppError> {
        self.require_global(scope)?;
        let lock = ScopedLock::global(&self.paths.lock_path())?;
        let inner = self.inner.lock().expect("auto-update state lock");
        if let Some(suspended) = &inner.suspended {
            return Err(AppError::auto_update_read_failed(suspended.error.clone()));
        }
        let Some(entry) = lock.get(skill_id) else {
            return Ok(SkillEligibility {
                policy_enabled: false,
                permanent_eligible: false,
                permanent_reason: Some(tr!("auto_update.no_lock_entry", id = skill_id)),
            });
        };
        let identity = match policy_identity(entry) {
            Ok(identity) => identity,
            Err(error) => {
                return Ok(SkillEligibility {
                    policy_enabled: false,
                    permanent_eligible: false,
                    permanent_reason: Some(error_detail(&error)),
                });
            }
        };
        let policy_enabled = inner
            .file
            .policies
            .iter()
            .any(|policy| identity.matches(policy));
        match ensure_canonical(&self.paths, entry) {
            Ok(()) => Ok(SkillEligibility {
                policy_enabled,
                permanent_eligible: true,
                permanent_reason: None,
            }),
            Err(error) => Ok(SkillEligibility {
                policy_enabled,
                permanent_eligible: false,
                permanent_reason: Some(error_detail(&error)),
            }),
        }
    }

    fn enable(
        &self,
        lock: &ScopedLock,
        file: &mut StateFile,
        skill_id: &str,
    ) -> Result<(), AppError> {
        let Some(entry) = lock.get(skill_id) else {
            return Err(AppError::auto_update_ineligible(tr!(
                "auto_update.no_lock_entry",
                id = skill_id
            )));
        };
        let identity = policy_identity(entry)?;
        ensure_canonical(&self.paths, entry)?;
        let now = crate::time::now_ms();
        if let Some(policy) = file
            .policies
            .iter_mut()
            .find(|policy| identity.matches(policy))
        {
            policy.skill_name = entry.name.clone();
            policy.updated_at_epoch_ms = now;
        } else {
            file.policies.push(Policy {
                scope: identity.scope,
                source_type: identity.source_type,
                source_coordinate: identity.source_coordinate,
                item_coordinate: identity.item_coordinate,
                skill_name: entry.name.clone(),
                consecutive_failures: 0,
                created_at_epoch_ms: now,
                updated_at_epoch_ms: now,
            });
        }
        file.policies
            .sort_by(|left, right| left.skill_name.cmp(&right.skill_name));
        Ok(())
    }

    fn require_global(&self, scope: &ScopeId) -> Result<(), AppError> {
        if scope.is_global() {
            Ok(())
        } else {
            Err(AppError::auto_update_ineligible(tr!("auto_update.global_only")))
        }
    }
}

fn disable(lock: &ScopedLock, file: &mut StateFile, skill_id: &str) -> Result<(), AppError> {
    let mut removed = false;
    if let Some(entry) = lock.get(skill_id)
        && let Ok(identity) = policy_identity(entry)
    {
        let before = file.policies.len();
        file.policies.retain(|policy| !identity.matches(policy));
        removed = file.policies.len() != before;
    }
    if !removed {
        file.policies.retain(|policy| policy.skill_name != skill_id);
    }
    Ok(())
}

/// The policy identity used by storage and (later) the unattended run.
/// `ref` is deliberately excluded: changing a branch or tag must not lose the
/// authorization, while `sourceType + source + skillPath` still names one item.
pub(crate) fn policy_identity(entry: &LockEntry) -> Result<PolicyIdentity, AppError> {
    let source_type = entry.source_type.trim().to_ascii_lowercase();
    if source_type == "skillhub-pack" {
        return Err(AppError::auto_update_ineligible(tr!("auto_update.expert_pack_unsupported")));
    }
    if update_target::supported_type(&source_type) {
        let source = update_target::resolve_source(entry).map_err(|error| {
            AppError::auto_update_ineligible(tr!("auto_update.source_unresolvable", error = error.detail()))
        })?;
        let item = entry
            .skill_path
            .as_deref()
            .and_then(normalize_tree_path)
            .ok_or_else(|| AppError::auto_update_ineligible(tr!("auto_update.skill_path_missing")))?;
        return Ok(PolicyIdentity {
            scope: "global".to_string(),
            source_type,
            source_coordinate: source,
            item_coordinate: item,
        });
    }
    if crate::marketplace::is_native_source_type(&source_type) {
        let source = entry.source.trim();
        if source.is_empty() {
            return Err(AppError::auto_update_ineligible(tr!("auto_update.coordinate_missing")));
        }
        let item = entry
            .skill_path
            .as_deref()
            .map(str::trim)
            .filter(|path| !path.is_empty())
            .unwrap_or("SKILL.md")
            .to_string();
        return Ok(PolicyIdentity {
            scope: "global".to_string(),
            source_type,
            source_coordinate: source.to_string(),
            item_coordinate: item,
        });
    }
    Err(AppError::auto_update_ineligible(tr!(
        "auto_update.source_type_unsupported",
        source_type = &source_type
    )))
}

fn ensure_canonical(paths: &AppPaths, entry: &LockEntry) -> Result<(), AppError> {
    let canonical = paths
        .canonical_skills_dir()
        .join(entry.directory_name());
    if canonical.is_dir() {
        Ok(())
    } else {
        Err(AppError::auto_update_ineligible(tr!(
            "auto_update.canonical_missing",
            path = canonical.display()
        )))
    }
}

pub(crate) fn identity_of(policy: &Policy) -> PolicyIdentity {
    PolicyIdentity {
        scope: policy.scope.clone(),
        source_type: policy.source_type.clone(),
        source_coordinate: policy.source_coordinate.clone(),
        item_coordinate: policy.item_coordinate.clone(),
    }
}

fn error_detail(error: &AppError) -> String {
    error.detail.clone().unwrap_or_else(|| error.message.clone())
}

/// Runtime blockers shared by the unattended runner and the settings view.
/// The strict update task re-checks the same conditions under the writer.
pub(crate) fn runtime_blockers(detail: &crate::detail::SkillDetail) -> Vec<&'static str> {
    let mut blockers = Vec::new();
    match detail.management {
        ManagementState::Managed => {}
        ManagementState::Unmanaged => return vec!["unmanaged"],
        ManagementState::CopyOnly => return vec!["copy_only"],
    }
    if detail.canonical_path.is_none() {
        blockers.push("canonical_missing");
    }
    match detail.local_modification {
        LocalModification::Clean => {}
        LocalModification::Modified => blockers.push("local_modified"),
        LocalModification::Unknown => blockers.push("local_unknown"),
    }
    if detail
        .attachments
        .iter()
        .any(|attachment| attachment.mode == AttachmentMode::Copy)
    {
        blockers.push("copy_attachment");
    }
    if detail
        .attachments
        .iter()
        .any(|attachment| attachment.mode == AttachmentMode::Broken)
    {
        blockers.push("broken_attachment");
    }
    blockers
}

fn view(inner: &Inner, lock: &ScopedLock) -> StateView {
    if let Some(suspended) = &inner.suspended {
        return StateView {
            policies: Vec::new(),
            last_run: inner.file.last_run.clone(),
            last_deferred: inner.file.last_deferred.clone(),
            suspended: Some(suspended.clone()),
            warnings: Vec::new(),
        };
    }

    let identities: Vec<(PolicyIdentity, &LockEntry)> = lock
        .entries()
        .values()
        .filter_map(|entry| {
            policy_identity(entry)
                .ok()
                .map(|identity| (identity, entry))
        })
        .collect();

    let mut policies: Vec<PolicyView> = inner
        .file
        .policies
        .iter()
        .map(|policy| {
            let matches: Vec<&LockEntry> = identities
                .iter()
                .filter(|(identity, _)| identity.matches(policy))
                .map(|(_, entry)| *entry)
                .collect();
            let (status, skill_name, source) = match matches.as_slice() {
                [] => (
                    "unresolved".to_string(),
                    policy.skill_name.clone(),
                    policy.source_coordinate.clone(),
                ),
                [entry] => (
                    "active".to_string(),
                    entry.name.clone(),
                    if entry.source.trim().is_empty() {
                        policy.source_coordinate.clone()
                    } else {
                        entry.source.clone()
                    },
                ),
                _ => (
                    "ambiguous".to_string(),
                    policy.skill_name.clone(),
                    policy.source_coordinate.clone(),
                ),
            };
            PolicyView {
                skill_name,
                source,
                source_type: policy.source_type.clone(),
                source_coordinate: policy.source_coordinate.clone(),
                item_coordinate: policy.item_coordinate.clone(),
                status,
                blockers: Vec::new(),
                consecutive_failures: policy.consecutive_failures,
                created_at_epoch_ms: policy.created_at_epoch_ms,
                updated_at_epoch_ms: policy.updated_at_epoch_ms,
            }
        })
        .collect();
    policies.sort_by(|left, right| left.skill_name.cmp(&right.skill_name));

    StateView {
        policies,
        last_run: inner.file.last_run.clone(),
        last_deferred: inner.file.last_deferred.clone(),
        suspended: None,
        warnings: Vec::new(),
    }
}

fn load(path: &Path) -> Result<StateFile, String> {
    let mut file = match OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
    {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(StateFile::default());
        }
        Err(error) => return Err(tr!("auto_update.policy_open_failed", error = error)),
    };
    let metadata = file
        .metadata()
        .map_err(|error| tr!("auto_update.policy_metadata_failed", error = error))?;
    if !metadata.is_file() || metadata.len() > MAX_STATE_BYTES {
        return Err(tr!("auto_update.policy_not_regular"));
    }
    file.set_permissions(fs::Permissions::from_mode(0o600))
        .map_err(|error| tr!("auto_update.policy_permissions_failed", error = error))?;
    let mut raw = String::new();
    (&mut file)
        .take(MAX_STATE_BYTES + 1)
        .read_to_string(&mut raw)
        .map_err(|error| tr!("auto_update.policy_read_failed", error = error))?;
    if raw.len() as u64 > MAX_STATE_BYTES {
        return Err(tr!("auto_update.policy_too_large"));
    }
    let state: StateFile =
        serde_json::from_str(&raw).map_err(|error| tr!("auto_update.policy_json_invalid", error = error))?;
    if state.version != STATE_VERSION {
        return Err(tr!("auto_update.policy_version_unsupported", version = state.version));
    }
    Ok(state)
}

fn persist(paths: &AppPaths, state: &StateFile) -> Result<(), AppError> {
    let mut raw =
        serde_json::to_vec_pretty(state).map_err(|_| AppError::auto_update_write_failed())?;
    raw.push(b'\n');
    crate::fsutil::write_atomic_private(&paths.skill_auto_update_path(), &raw)
        .map_err(|error| AppError::auto_update_write_failed().detail(error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::ErrorCode;
    use std::os::unix::fs::PermissionsExt;

    fn fixture() -> (tempfile::TempDir, AppPaths) {
        let tmp = tempfile::tempdir().unwrap();
        let paths = AppPaths::new(tmp.path().join("home"), tmp.path().join("app"));
        fs::create_dir_all(paths.canonical_skills_dir()).unwrap();
        (tmp, paths)
    }

    fn entry(name: &str) -> serde_json::Value {
        serde_json::json!({
            "source": "acme/skills",
            "sourceType": "github",
            "sourceUrl": "https://github.com/acme/skills.git",
            "skillPath": "skills/alpha/SKILL.md",
            "skillFolderHash": "0123456789abcdef0123456789abcdef01234567",
            "installedAt": "2026-01-01T00:00:00.000Z",
            "updatedAt": "2026-01-01T00:00:00.000Z",
            "name": name,
        })
    }

    fn write_lock(paths: &AppPaths, skills: serde_json::Value) {
        fs::create_dir_all(paths.agents_root()).unwrap();
        fs::write(
            paths.lock_path(),
            serde_json::json!({ "version": 3, "skills": skills }).to_string(),
        )
        .unwrap();
    }

    fn canonical(paths: &AppPaths, name: &str) {
        fs::create_dir_all(paths.canonical_skills_dir().join(name)).unwrap();
    }

    fn enabled_service(
        paths: &AppPaths,
        skill: &str,
    ) -> Service {
        let service = Service::new(paths.clone());
        service
            .set_enabled(&ScopeId::global(), skill, true)
            .unwrap();
        service
    }

    #[test]
    fn enables_and_persists_a_git_policy_by_normalized_identity() {
        let (_tmp, paths) = fixture();
        write_lock(
            &paths,
            serde_json::json!({ "alpha": entry("alpha") }),
        );
        canonical(&paths, "alpha");
        let service = enabled_service(&paths, "alpha");

        let state = service.state(&ScopeId::global()).unwrap();
        assert_eq!(state.policies.len(), 1);
        assert_eq!(state.policies[0].skill_name, "alpha");
        assert_eq!(state.policies[0].status, "active");
        assert_eq!(state.policies[0].source_type, "github");
        assert_eq!(state.policies[0].source_coordinate, "acme/skills");
        assert_eq!(
            state.policies[0].item_coordinate,
            "skills/alpha/SKILL.md"
        );

        let metadata = fs::metadata(paths.skill_auto_update_path()).unwrap();
        assert_eq!(metadata.permissions().mode() & 0o777, 0o600);

        let restarted = Service::new(paths.clone());
        let state = restarted.state(&ScopeId::global()).unwrap();
        assert_eq!(state.policies.len(), 1);
        assert_eq!(state.policies[0].skill_name, "alpha");
    }

    #[test]
    fn authorizes_marketplace_skills_using_their_installation_record() {
        use crate::marketplace::{
            Coordinate,
            records::{Installation, Records},
        };

        let (_tmp, paths) = fixture();
        let scope = ScopeId::Global;
        let mut records = Records::default();
        records.skills.insert(
            "alpha".into(),
            Installation::fixture(
                "alpha",
                Coordinate::from_canonical("@owner/alpha").unwrap(),
                "1.0.0",
            ),
        );
        records.save(&paths.lock_path()).unwrap();
        canonical(&paths, "alpha");
        let service = enabled_service(&paths, "alpha");
        let matched = service.matched_policies(&scope).unwrap();
        let identity = identity_of(&matched[0].policy);
        service.authorize_write(&scope, "alpha", &identity).unwrap();

        let record = records.skills.get_mut("alpha").unwrap();
        record.coordinate = Coordinate::from_canonical("@other/alpha").unwrap();
        records.save(&paths.lock_path()).unwrap();
        assert_eq!(
            service
                .authorize_write(&scope, "alpha", &identity)
                .unwrap_err()
                .code,
            ErrorCode::AutoUpdatePolicyChanged
        );
    }

    #[test]
    fn follows_a_local_rename_but_not_a_ref_change() {
        let (_tmp, paths) = fixture();
        write_lock(
            &paths,
            serde_json::json!({ "alpha": entry("alpha") }),
        );
        canonical(&paths, "alpha");
        let service = enabled_service(&paths, "alpha");

        let mut renamed = entry("renamed");
        renamed["ref"] = serde_json::json!("next");
        write_lock(&paths, serde_json::json!({ "renamed": renamed }));

        let state = service.state(&ScopeId::global()).unwrap();
        assert_eq!(state.policies.len(), 1);
        assert_eq!(state.policies[0].skill_name, "renamed");
        assert_eq!(state.policies[0].status, "active");
    }

    #[test]
    fn disabling_removes_the_policy() {
        let (_tmp, paths) = fixture();
        write_lock(
            &paths,
            serde_json::json!({ "alpha": entry("alpha") }),
        );
        canonical(&paths, "alpha");
        let service = enabled_service(&paths, "alpha");

        let state = service
            .set_enabled(&ScopeId::global(), "alpha", false)
            .unwrap();
        assert!(state.policies.is_empty());
        assert!(
            Service::new(paths.clone())
                .state(&ScopeId::global())
                .unwrap()
                .policies
                .is_empty()
        );
    }

    #[test]
    fn reports_unresolved_and_ambiguous_policies() {
        let (_tmp, paths) = fixture();
        write_lock(
            &paths,
            serde_json::json!({ "alpha": entry("alpha") }),
        );
        canonical(&paths, "alpha");
        let service = enabled_service(&paths, "alpha");

        write_lock(&paths, serde_json::json!({}));
        let state = service.state(&ScopeId::global()).unwrap();
        assert_eq!(state.policies[0].status, "unresolved");

        write_lock(
            &paths,
            serde_json::json!({
                "alpha": entry("alpha"),
                "beta": entry("beta"),
            }),
        );
        let state = service.state(&ScopeId::global()).unwrap();
        assert_eq!(state.policies[0].status, "ambiguous");
    }

    #[test]
    fn rejects_expert_packs_unknown_sources_copy_only_and_projects() {
        let (_tmp, paths) = fixture();
        write_lock(
            &paths,
            serde_json::json!({
                "pack": {
                    "source": "@acme/pack",
                    "sourceType": "skillhub-pack",
                    "sourceUrl": "",
                    "skillPath": "SKILL.md",
                    "skillFolderHash": "0123456789abcdef0123456789abcdef01234567",
                    "installedAt": "2026-01-01T00:00:00.000Z",
                    "updatedAt": "2026-01-01T00:00:00.000Z",
                },
                "local": {
                    "source": "/tmp/local",
                    "sourceType": "local",
                    "sourceUrl": "",
                    "skillPath": "SKILL.md",
                    "skillFolderHash": "0123456789abcdef0123456789abcdef01234567",
                    "installedAt": "2026-01-01T00:00:00.000Z",
                    "updatedAt": "2026-01-01T00:00:00.000Z",
                },
                "copy": entry("copy"),
            }),
        );
        let service = Service::new(paths.clone());
        for skill in ["pack", "local", "copy"] {
            let error = service
                .set_enabled(&ScopeId::global(), skill, true)
                .unwrap_err();
            assert_eq!(error.code, ErrorCode::AutoUpdateIneligible, "{skill}");
        }
        let project = ScopeId::project(uuid::Uuid::new_v4());
        let error = service
            .set_enabled(&project, "copy", true)
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::AutoUpdateIneligible);
    }

    #[test]
    fn supports_marketplace_coordinates() {
        let (_tmp, paths) = fixture();
        write_lock(
            &paths,
            serde_json::json!({
                "alpha": {
                    "source": "@publisher/alpha",
                    "sourceType": "clawhub",
                    "sourceUrl": "https://clawhub.ai/publisher/alpha",
                    "skillPath": "SKILL.md",
                    "skillFolderHash": "a".repeat(64),
                    "installedAt": "2026-01-01T00:00:00.000Z",
                    "updatedAt": "2026-01-01T00:00:00.000Z",
                },
            }),
        );
        canonical(&paths, "alpha");
        let service = enabled_service(&paths, "alpha");
        let state = service.state(&ScopeId::global()).unwrap();
        assert_eq!(state.policies[0].source_type, "clawhub");
        assert_eq!(
            state.policies[0].source_coordinate,
            "@publisher/alpha"
        );
        assert_eq!(state.policies[0].status, "active");
    }

    #[test]
    fn suspends_on_corrupt_state_and_preserves_the_file() {
        let (_tmp, paths) = fixture();
        write_lock(
            &paths,
            serde_json::json!({ "alpha": entry("alpha") }),
        );
        canonical(&paths, "alpha");
        fs::create_dir_all(paths.app_data()).unwrap();
        fs::write(paths.skill_auto_update_path(), b"{not json").unwrap();
        let service = Service::new(paths.clone());

        let state = service.state(&ScopeId::global()).unwrap();
        assert!(state.policies.is_empty());
        assert!(state.suspended.is_some());
        let error = service
            .set_enabled(&ScopeId::global(), "alpha", true)
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::AutoUpdateReadFailed);
        assert_eq!(
            fs::read(paths.skill_auto_update_path()).unwrap(),
            b"{not json"
        );
    }

    #[test]
    fn missing_canonical_folder_is_ineligible() {
        let (_tmp, paths) = fixture();
        write_lock(
            &paths,
            serde_json::json!({ "alpha": entry("alpha") }),
        );
        let service = Service::new(paths);
        let error = service
            .set_enabled(&ScopeId::global(), "alpha", true)
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::AutoUpdateIneligible);
    }
}
