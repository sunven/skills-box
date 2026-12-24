//! Deep Update target module: one owner for preview handles, target guarantees,
//! staging lifetimes and permit-held confirmation binding (ADR-0047).
//!
//! Two explicit guarantees exist on an executed Update item: a Tracking update
//! target (keeps the Tracking ref or resolved release without a verified content
//! binding) and a Pinned update target (fixed content plus target fingerprint).
//! Preview lookup identity is an opaque UUID handle; content drift is decided by
//! fingerprints and record/identity snapshots, never by cache-key hashes.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::tr;
use crate::cli::{
    CliRuntime, CliRuntimeProvider,
    preview::{CliCommandPreview, CommandPlan},
};
use crate::error::{AppError, ErrorCode};
use crate::marketplace::{
    Coordinate, MarketplaceSource,
    clawhub::{InstallTarget as ClawhubInstallTarget, StagedPackage},
    provider, runtime,
    records::{Installation, Records},
};
use crate::paths::AppPaths;
use crate::process::{CancelToken, ProcessExecutor};
use crate::scope::ScopeId;
use crate::scope_layout::ScopeLayout;
use crate::tasks::marketplace::{Plan as SkillhubPlan, StagingDirectory};
use crate::tasks::publication::MarketplaceInstallation;
use crate::update::archive::{
    ArchiveClient, ArchiveError, ArchiveLimits, CommitArchiveCache, SourceArchives,
};
use crate::update::skill_folder;

use super::changes::{self, CHANGES_TTL_MS, ChangeEvidence, ItemIdentity, UpdateChangePreview};
use super::{ExecutionPlan, UpdateItem, UpdatePlan, UpdateSkip, plan_updates};

pub(crate) const MAX_HANDLES: usize = 32;

#[derive(Debug, Clone)]
pub(crate) enum UpdateTarget {
    Tracking(TrackingTarget),
    Pinned(PinnedTarget),
}

#[derive(Debug, Clone)]
pub(crate) enum TrackingTarget {
    Git { cli_source: String },
    SkillHub(Box<SkillhubPlan>),
    ClawHub {
        plan: Box<crate::tasks::marketplace::clawhub::Plan>,
        staged: Option<Arc<StagedPackage>>,
    },
}

#[derive(Debug, Clone)]
pub(crate) enum PinnedTarget {
    Git {
        commit: String,
        base_source: String,
        tracking_ref: Option<String>,
        target_fingerprint: String,
    },
    SkillHub {
        plan: Box<SkillhubPlan>,
        target_fingerprint: String,
    },
    ClawHub {
        plan: Box<crate::tasks::marketplace::clawhub::Plan>,
        staged: Arc<StagedPackage>,
        target_fingerprint: String,
    },
}

impl UpdateTarget {
    pub(crate) fn is_git(&self) -> bool {
        matches!(
            self,
            Self::Tracking(TrackingTarget::Git { .. }) | Self::Pinned(PinnedTarget::Git { .. })
        )
    }

    pub(crate) fn is_skillhub(&self) -> bool {
        matches!(
            self,
            Self::Tracking(TrackingTarget::SkillHub(_)) | Self::Pinned(PinnedTarget::SkillHub { .. })
        )
    }

    pub(crate) fn is_clawhub(&self) -> bool {
        matches!(
            self,
            Self::Tracking(TrackingTarget::ClawHub { .. })
                | Self::Pinned(PinnedTarget::ClawHub { .. })
        )
    }

    pub(crate) fn uses_native(&self) -> bool {
        self.is_clawhub()
            || matches!(self, Self::Pinned(PinnedTarget::SkillHub { .. }))
    }

    pub(crate) fn independent_command(&self) -> Option<crate::process::CommandSpec> {
        match self {
            Self::Tracking(TrackingTarget::SkillHub(plan)) => Some(plan.command()),
            _ => None,
        }
    }

    pub(crate) fn skillhub_plan(&self) -> Option<&SkillhubPlan> {
        match self {
            Self::Tracking(TrackingTarget::SkillHub(plan)) => Some(plan),
            Self::Pinned(PinnedTarget::SkillHub { plan, .. }) => Some(plan),
            _ => None,
        }
    }

    pub(crate) fn clawhub_plan(
        &self,
    ) -> Option<&crate::tasks::marketplace::clawhub::Plan> {
        match self {
            Self::Tracking(TrackingTarget::ClawHub { plan, .. }) => Some(plan),
            Self::Pinned(PinnedTarget::ClawHub { plan, .. }) => Some(plan),
            _ => None,
        }
    }

    pub(crate) fn target_fingerprint(&self) -> Option<&str> {
        match self {
            Self::Pinned(PinnedTarget::Git {
                target_fingerprint, ..
            })
            | Self::Pinned(PinnedTarget::SkillHub {
                target_fingerprint, ..
            })
            | Self::Pinned(PinnedTarget::ClawHub {
                target_fingerprint, ..
            }) => Some(target_fingerprint.as_str()),
            Self::Tracking(_) => None,
        }
    }

    /// Outer `Some` means the Tracking ref must be restored after a CLI write;
    /// inner `None` means the lock's `ref` key is removed (default branch).
    pub(crate) fn restore_reference(&self) -> Option<Option<&str>> {
        match self {
            Self::Pinned(PinnedTarget::Git { tracking_ref, .. }) => {
                Some(tracking_ref.as_deref())
            }
            _ => None,
        }
    }

    pub(crate) fn execution_source(&self, base_source: &str) -> String {
        match self {
            Self::Tracking(TrackingTarget::Git { cli_source }) => cli_source.clone(),
            Self::Pinned(PinnedTarget::Git {
                base_source,
                commit,
                ..
            }) => format!("{base_source}#{commit}"),
            _ => base_source.to_string(),
        }
    }

    pub(crate) fn skillhub_version(&self) -> Option<&str> {
        self.skillhub_plan()
            .map(|plan| plan.detail.summary.version.as_str())
    }

    pub(crate) fn clawhub_reference_label(&self) -> Option<String> {
        self.clawhub_plan().map(|plan| plan.reference_label())
    }

    fn check_staged(&self) -> Result<(), AppError> {
        match self {
            Self::Tracking(TrackingTarget::SkillHub(plan))
            | Self::Pinned(PinnedTarget::SkillHub { plan, .. }) => plan.check_staged(),
            Self::Tracking(TrackingTarget::ClawHub { plan, .. })
            | Self::Pinned(PinnedTarget::ClawHub { plan, .. }) => plan.check_staged(),
            Self::Tracking(TrackingTarget::Git { .. })
            | Self::Pinned(PinnedTarget::Git { .. }) => Ok(()),
        }
    }

    pub(crate) fn check_source(
        &self,
        paths: &AppPaths,
        layout: &ScopeLayout,
    ) -> Result<(), AppError> {
        match self {
            Self::Tracking(TrackingTarget::SkillHub(plan))
            | Self::Pinned(PinnedTarget::SkillHub { plan, .. }) => plan.check(paths, layout),
            Self::Tracking(TrackingTarget::ClawHub { plan, .. })
            | Self::Pinned(PinnedTarget::ClawHub { plan, .. }) => plan.check(paths, layout),
            Self::Tracking(TrackingTarget::Git { .. })
            | Self::Pinned(PinnedTarget::Git { .. }) => Ok(()),
        }
    }
}

/// Narrow private port for external source observations not already behind
/// `ArchiveClient` or `ProcessExecutor`. Required methods only, domain inputs.
#[async_trait::async_trait]
trait SourceProbe: Send + Sync {
    async fn skillhub_runtime(&self) -> Result<runtime::Runtime, AppError>;
    async fn skillhub_detail(&self, coordinate: &Coordinate) -> Result<provider::Detail, AppError>;
    async fn skillhub_release(
        &self,
        coordinate: &Coordinate,
        version: &str,
    ) -> Result<String, AppError>;
    async fn clawhub_update_plan(
        &self,
        name: &str,
        record: &Installation,
        layout: &ScopeLayout,
        targets: Vec<crate::tasks::install::InstallTarget>,
    ) -> Result<crate::tasks::marketplace::clawhub::Plan, AppError>;
    async fn clawhub_target(&self, coordinate: &Coordinate) -> Result<ClawhubInstallTarget, AppError>;
    async fn stage_clawhub(
        &self,
        coordinate: &Coordinate,
        target: &ClawhubInstallTarget,
    ) -> Result<StagedPackage, AppError>;
}

struct LiveProbe {
    paths: AppPaths,
    executor: Arc<dyn ProcessExecutor>,
}

#[async_trait::async_trait]
impl SourceProbe for LiveProbe {
    async fn skillhub_runtime(&self) -> Result<runtime::Runtime, AppError> {
        let (status, runtime) = runtime::detect(&self.paths, self.executor.as_ref()).await;
        runtime.ok_or_else(|| {
            status.error.unwrap_or_else(|| {
                AppError::marketplace_cli_unavailable(tr!("update.prep.cli_unavailable"))
            })
        })
    }

    async fn skillhub_detail(&self, coordinate: &Coordinate) -> Result<provider::Detail, AppError> {
        provider::detail(coordinate).await
    }

    async fn skillhub_release(
        &self,
        coordinate: &Coordinate,
        version: &str,
    ) -> Result<String, AppError> {
        provider::release_markdown(coordinate, version).await
    }

    async fn clawhub_update_plan(
        &self,
        name: &str,
        record: &Installation,
        layout: &ScopeLayout,
        targets: Vec<crate::tasks::install::InstallTarget>,
    ) -> Result<crate::tasks::marketplace::clawhub::Plan, AppError> {
        crate::tasks::marketplace::clawhub::prepare_update_plan(
            &self.paths,
            layout,
            name,
            record,
            targets,
        )
        .await
    }

    async fn clawhub_target(&self, coordinate: &Coordinate) -> Result<ClawhubInstallTarget, AppError> {
        crate::marketplace::clawhub::resolve_install_target(coordinate).await
    }

    async fn stage_clawhub(
        &self,
        coordinate: &Coordinate,
        target: &ClawhubInstallTarget,
    ) -> Result<StagedPackage, AppError> {
        crate::tasks::marketplace::clawhub::stage_target(coordinate, target).await
    }
}

#[derive(Debug, Clone)]
enum HandlePlan {
    Tracking(UpdatePlan),
    Pinned(PinnedHandle),
}

#[derive(Debug, Clone)]
struct PinnedHandle {
    item: UpdateItem,
    skill: String,
    local_fingerprint: String,
    identity: ItemIdentity,
    root: PathBuf,
    check_revision: Option<String>,
}

#[derive(Debug, Clone)]
struct HandleEntry {
    created_at: u64,
    seq: u64,
    scope: ScopeId,
    plan: HandlePlan,
    /// Confirmed command strings shown at preview time; session invocations
    /// are checked against this snapshot before running.
    commands: Vec<String>,
}

enum HandleLookupError {
    Missing,
    Expired,
}

#[derive(Debug)]
pub(crate) enum StartPrepFailure {
    Expired,
    Drift,
    Preparation(AppError),
}

#[derive(Debug, Clone)]
pub(crate) enum BindFailure {
    Expired,
    Drift,
    StagingInvalid(AppError),
    Other(AppError),
}

#[derive(Debug)]
pub(crate) struct PreparedStart {
    handle_id: String,
    names: Vec<String>,
    handle: HandleEntry,
    staged: HashMap<String, Arc<StagedPackage>>,
    failed: HashMap<String, AppError>,
}

#[derive(Debug, Clone)]
pub(crate) struct BoundUpdate {
    pub(crate) plan: ExecutionPlan,
    pub(crate) expected_commands: Vec<String>,
}

#[derive(Debug)]
pub(crate) struct AutoTargetReady {
    pub(crate) handle_id: String,
    pub(crate) evidence_kind: String,
    pub(crate) evidence_label: String,
    pub(crate) command: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AutoTargetSkip {
    NoUpdate,
    PathMissing,
    CheckError,
    PreviewDrift,
    PreviewFailed,
}

impl AutoTargetSkip {
    pub(crate) fn reason(self) -> &'static str {
        match self {
            Self::NoUpdate => "no_update",
            Self::PathMissing => "path_missing",
            Self::CheckError => "check_error",
            Self::PreviewDrift => "preview_drift",
            Self::PreviewFailed => "preview_failed",
        }
    }
}

struct PrepIssue {
    error: AppError,
    skip: AutoTargetSkip,
}

impl PrepIssue {
    fn general(error: AppError) -> Self {
        let skip = match error.code {
            ErrorCode::CliCommandChanged | ErrorCode::BatchTargetChanged => {
                AutoTargetSkip::PreviewDrift
            }
            code if is_network_code(code) => AutoTargetSkip::CheckError,
            _ => AutoTargetSkip::PreviewFailed,
        };
        Self { error, skip }
    }

    fn path_missing(error: AppError) -> Self {
        Self {
            error,
            skip: AutoTargetSkip::PathMissing,
        }
    }
}

fn is_network_code(code: ErrorCode) -> bool {
    matches!(
        code,
        ErrorCode::NetworkError
            | ErrorCode::NetworkOffline
            | ErrorCode::NetworkRateLimited
            | ErrorCode::NetworkAuthFailed
    )
}

#[derive(Clone)]
pub(crate) struct UpdateTargets {
    paths: AppPaths,
    runtime: Arc<dyn CliRuntimeProvider>,
    executor: Arc<dyn ProcessExecutor>,
    archive: Arc<dyn ArchiveClient>,
    probe: Arc<dyn SourceProbe>,
    now: Arc<dyn Fn() -> u64 + Send + Sync>,
    handles: Arc<Mutex<HashMap<String, HandleEntry>>>,
    seq_counter: Arc<AtomicU64>,
}

impl UpdateTargets {
    pub(crate) fn new(
        paths: AppPaths,
        runtime: Arc<dyn CliRuntimeProvider>,
        executor: Arc<dyn ProcessExecutor>,
        archive: Arc<dyn ArchiveClient>,
    ) -> Self {
        let probe = Arc::new(LiveProbe {
            paths: paths.clone(),
            executor: executor.clone(),
        });
        Self {
            paths,
            runtime,
            executor,
            archive,
            probe,
            now: Arc::new(crate::time::now_ms),
            handles: Arc::new(Mutex::new(HashMap::new())),
            seq_counter: Arc::new(AtomicU64::new(0)),
        }
    }

    fn command_list(preview: &CliCommandPreview) -> Vec<String> {
        preview
            .entries
            .iter()
            .filter_map(|entry| entry.command.clone())
            .collect()
    }

    fn now_ms(&self) -> u64 {
        (self.now)()
    }

    fn next_seq(&self) -> u64 {
        self.seq_counter.fetch_add(1, Ordering::Relaxed)
    }

    fn lock_handles(&self) -> std::sync::MutexGuard<'_, HashMap<String, HandleEntry>> {
        self.handles
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    fn is_fresh(&self, entry: &HandleEntry, now: u64) -> bool {
        now.saturating_sub(entry.created_at) <= CHANGES_TTL_MS
    }

    fn prune_expired(&self, handles: &mut HashMap<String, HandleEntry>, now: u64) {
        handles.retain(|_, entry| self.is_fresh(entry, now));
    }

    fn enforce_capacity(handles: &mut HashMap<String, HandleEntry>) {
        while handles.len() > MAX_HANDLES {
            let Some(oldest) = handles
                .iter()
                .min_by_key(|(_, entry)| (entry.created_at, entry.seq))
                .map(|(key, _)| key.clone())
            else {
                break;
            };
            handles.remove(&oldest);
        }
    }

    fn insert_tracking_handle(&self, id: String, entry: HandleEntry) {
        let now = self.now_ms();
        let mut handles = self.lock_handles();
        self.prune_expired(&mut handles, now);
        handles.insert(id, entry);
        Self::enforce_capacity(&mut handles);
    }

    fn insert_pinned_handle(&self, id: String, entry: HandleEntry) {
        let skill = match &entry.plan {
            HandlePlan::Pinned(pinned) => pinned.skill.clone(),
            HandlePlan::Tracking(_) => unreachable!("pinned handle stores a pinned plan"),
        };
        let scope = entry.scope.clone();
        let now = self.now_ms();
        let mut handles = self.lock_handles();
        self.prune_expired(&mut handles, now);
        // Re-preparing one skill replaces its prior Pinned target immediately,
        // releasing the previous staged directory's owning `Arc`.
        handles.retain(|_, existing| {
            !(existing.scope == scope
                && matches!(&existing.plan, HandlePlan::Pinned(p) if p.skill == skill))
        });
        handles.insert(id, entry);
        Self::enforce_capacity(&mut handles);
    }

    fn discard_handle(&self, id: &str) {
        self.lock_handles().remove(id);
    }

    fn get_fresh_handle(&self, id: &str) -> Result<HandleEntry, HandleLookupError> {
        let now = self.now_ms();
        let mut handles = self.lock_handles();
        let Some(entry) = handles.get(id).cloned() else {
            return Err(HandleLookupError::Missing);
        };
        if !self.is_fresh(&entry, now) {
            handles.remove(id);
            return Err(HandleLookupError::Expired);
        }
        Ok(entry)
    }

    pub(crate) async fn preview(
        &self,
        layout: ScopeLayout,
        skills: Vec<String>,
    ) -> Result<CliCommandPreview, AppError> {
        let (mut plan, runtime) = self.prepare_tracking_plan(&layout, skills).await?;
        let mut preview = plan.command_preview(&layout, runtime.as_ref());
        let commands = Self::command_list(&preview);
        let id = uuid::Uuid::new_v4().to_string();
        preview.id = id.clone();
        self.insert_tracking_handle(
            id,
            HandleEntry {
                created_at: self.now_ms(),
                seq: self.next_seq(),
                scope: layout.scope,
                plan: HandlePlan::Tracking(std::mem::take(&mut plan)),
                commands,
            },
        );
        Ok(preview)
    }

    async fn prepare_tracking_plan(
        &self,
        layout: &ScopeLayout,
        skills: Vec<String>,
    ) -> Result<(UpdatePlan, Option<CliRuntime>), AppError> {
        let names = crate::tasks::install::validate_skill_names(&skills)?;
        let paths = self.paths.clone();
        let worker_layout = layout.clone();
        let mut plan = tokio::task::spawn_blocking(move || {
            plan_updates(&paths, &worker_layout, &names)
        })
        .await
        .map_err(|error| AppError::task_internal(&tr!("update.prep.context_preview"), error))??;
        self.prepare_marketplace_updates(layout, &mut plan).await?;
        let runtime = if plan.needs_cli() {
            match self.runtime.cli_runtime().await {
                Ok(runtime) => Some(runtime),
                Err(error)
                    if plan.items.iter().any(|item| {
                        item.prepared_target.as_ref().is_some_and(|t| {
                            t.is_skillhub() || t.is_clawhub()
                        })
                    }) =>
                {
                    let items = std::mem::take(&mut plan.items);
                    for item in items {
                        if item.prepared_target.as_ref().is_some_and(|t| t.is_git()) {
                            plan.skipped.push(UpdateSkip {
                                name: item.name,
                                error: error.clone(),
                            });
                        } else {
                            plan.items.push(item);
                        }
                    }
                    None
                }
                Err(error) => return Err(error),
            }
        } else {
            None
        };
        Ok((plan, runtime))
    }

    pub(crate) async fn preview_changes(
        &self,
        layout: ScopeLayout,
        skill: &str,
        preview_id: &str,
    ) -> Result<UpdateChangePreview, AppError> {
        let names =
            crate::tasks::install::validate_skill_names(std::slice::from_ref(&skill.to_string()))?;
        let handle = self
            .get_fresh_handle(preview_id)
            .map_err(|_| AppError::cli_command_changed())?;
        let HandlePlan::Tracking(plan) = &handle.plan else {
            return Err(AppError::cli_command_changed());
        };
        if handle.scope != layout.scope
            || plan.skipped.len() + plan.items.len() != 1
            || plan.items.first().is_none_or(|item| item.name != names[0])
        {
            return Err(AppError::cli_command_changed());
        }
        let item = plan.items[0].clone();
        let now = self.now_ms();
        let local_fingerprint = changes::local_fingerprint(&item.canonical)?;
        let prepared = self
            .prepare_pinned(&layout, &item)
            .await
            .map_err(|issue| issue.error)?;
        let diff = {
            let local = item.canonical.clone();
            let target = prepared.target_root.clone();
            tokio::task::spawn_blocking(move || changes::diff_folders(&local, &target))
                .await
                .map_err(|error| AppError::task_internal(&tr!("update.prep.context_changes"), error))??
        };
        let runtime = if prepared.item.prepared_target.as_ref().is_some_and(|t| t.is_git()) {
            Some(self.runtime.cli_runtime().await?)
        } else {
            None
        };
        let mut pinned_preview = UpdatePlan {
            items: vec![prepared.item.clone()],
            skipped: Vec::new(),
        }
        .command_preview(&layout, runtime.as_ref());
        let commands = Self::command_list(&pinned_preview);
        let id = uuid::Uuid::new_v4().to_string();
        pinned_preview.id = id.clone();
        self.insert_pinned_handle(
            id.clone(),
            HandleEntry {
                created_at: now,
                seq: self.next_seq(),
                scope: layout.scope.clone(),
                plan: HandlePlan::Pinned(PinnedHandle {
                    item: prepared.item.clone(),
                    skill: item.name.clone(),
                    local_fingerprint: local_fingerprint.clone(),
                    identity: ItemIdentity::of(&item),
                    root: layout.root.clone(),
                    check_revision: layout
                        .project
                        .as_ref()
                        .map(|project| project.check_revision.clone()),
                }),
                commands,
            },
        );
        let target_fingerprint = prepared
            .item
            .prepared_target
            .as_ref()
            .and_then(UpdateTarget::target_fingerprint)
            .unwrap_or_default()
            .to_string();
        Ok(UpdateChangePreview {
            id,
            command_preview: pinned_preview,
            skill: item.name.clone(),
            scope: layout.scope,
            source: item.source.clone(),
            reference: prepared.reference,
            evidence: prepared.evidence,
            generated_at: now,
            local_fingerprint,
            target_fingerprint,
            stats: diff.stats,
            files: diff.files,
            truncated: diff.truncated,
            truncated_note: diff.truncated_note,
            staging_command: prepared.staging_command,
        })
    }

    pub(crate) async fn prepare_auto_update(
        &self,
        layout: ScopeLayout,
        skill: &str,
    ) -> Result<AutoTargetReady, AutoTargetSkip> {
        let (plan, runtime) = self
            .prepare_tracking_plan(&layout, vec![skill.to_string()])
            .await
            .map_err(|error| PrepIssue::general(error).skip)?;
        if plan.skipped.len() + plan.items.len() != 1 || plan.items.len() != 1 {
            let skip = plan
                .skipped
                .first()
                .map(|skip| PrepIssue::general(skip.error.clone()).skip)
                .unwrap_or(AutoTargetSkip::PreviewFailed);
            return Err(skip);
        }
        let item = plan.items[0].clone();
        let local_fingerprint = changes::local_fingerprint(&item.canonical)
            .map_err(|_| AutoTargetSkip::PreviewFailed)?;
        let prepared = self
            .prepare_pinned(&layout, &item)
            .await
            .map_err(|issue| issue.skip)?;
        let target_fingerprint = prepared
            .item
            .prepared_target
            .as_ref()
            .and_then(UpdateTarget::target_fingerprint)
            .unwrap_or_default()
            .to_string();
        // Target identity decides no-update, never the display diff list.
        if local_fingerprint.eq_ignore_ascii_case(&target_fingerprint) {
            return Err(AutoTargetSkip::NoUpdate);
        }
        let pinned_preview = UpdatePlan {
            items: vec![prepared.item.clone()],
            skipped: Vec::new(),
        }
        .command_preview(&layout, runtime.as_ref());
        let commands = Self::command_list(&pinned_preview);
        let command_text = pinned_preview
            .entries
            .into_iter()
            .find_map(|entry| entry.command);
        let now = self.now_ms();
        let handle_id = uuid::Uuid::new_v4().to_string();
        self.insert_pinned_handle(
            handle_id.clone(),
            HandleEntry {
                created_at: now,
                seq: self.next_seq(),
                scope: layout.scope.clone(),
                plan: HandlePlan::Pinned(PinnedHandle {
                    item: prepared.item,
                    skill: item.name.clone(),
                    local_fingerprint,
                    identity: ItemIdentity::of(&item),
                    root: layout.root,
                    check_revision: layout
                        .project
                        .as_ref()
                        .map(|project| project.check_revision.clone()),
                }),
                commands,
            },
        );
        Ok(AutoTargetReady {
            handle_id,
            evidence_kind: prepared.evidence.kind,
            evidence_label: prepared.evidence.label,
            command: command_text,
        })
    }

    pub(crate) async fn prepare_start(
        &self,
        scope: &ScopeId,
        skills: &[String],
        preview_id: &str,
    ) -> Result<PreparedStart, StartPrepFailure> {
        let names = crate::tasks::install::validate_skill_names(skills)
            .map_err(StartPrepFailure::Preparation)?;
        let handle = self.get_fresh_handle(preview_id).map_err(|error| match error {
            HandleLookupError::Expired => StartPrepFailure::Expired,
            HandleLookupError::Missing => StartPrepFailure::Drift,
        })?;
        let known: Vec<String> = match &handle.plan {
            HandlePlan::Tracking(plan) => {
                let mut all: Vec<String> = plan.items.iter().map(|i| i.name.clone()).collect();
                all.extend(plan.skipped.iter().map(|s| s.name.clone()));
                all
            }
            HandlePlan::Pinned(pinned) => vec![pinned.skill.clone()],
        };
        let pinned_ok = match &handle.plan {
            HandlePlan::Pinned(_) => names.len() == 1,
            HandlePlan::Tracking(_) => true,
        };
        if handle.scope != *scope
            || !pinned_ok
            || !names.iter().all(|name| known.contains(name))
        {
            self.discard_handle(preview_id);
            return Err(StartPrepFailure::Drift);
        }

        let items = match &handle.plan {
            HandlePlan::Tracking(plan) => plan.items.clone(),
            HandlePlan::Pinned(pinned) => vec![pinned.item.clone()],
        };

        // Tracking SkillHub targets keep their specified pre-permit release and
        // runtime checks; Pinned targets never re-observe upstream versions.
        let tracking_skillhub: Vec<&SkillhubPlan> = items
            .iter()
            .filter_map(|item| match item.prepared_target.as_ref() {
                Some(UpdateTarget::Tracking(TrackingTarget::SkillHub(plan))) => Some(&**plan),
                _ => None,
            })
            .collect();
        if !tracking_skillhub.is_empty() {
            let runtime = self
                .probe
                .skillhub_runtime()
                .await
                .map_err(StartPrepFailure::Preparation)?;
            for plan in tracking_skillhub {
                if runtime.program != plan.runtime.program {
                    self.discard_handle(preview_id);
                    return Err(StartPrepFailure::Drift);
                }
                let markdown = self
                    .probe
                    .skillhub_release(&plan.publication.coordinate, &plan.detail.summary.version)
                    .await
                    .map_err(StartPrepFailure::Preparation)?;
                if markdown != plan.detail.markdown {
                    self.discard_handle(preview_id);
                    return Err(StartPrepFailure::Drift);
                }
            }
        }

        let mut prepared = PreparedStart {
            handle_id: preview_id.to_string(),
            names,
            handle,
            staged: HashMap::new(),
            failed: HashMap::new(),
        };
        for item in &items {
            if let Some(UpdateTarget::Tracking(TrackingTarget::ClawHub { plan, staged })) =
                item.prepared_target.as_ref()
                && staged.is_none()
            {
                let stage = async {
                    let current = self
                        .probe
                        .clawhub_target(&plan.publication.coordinate)
                        .await?;
                    if &current != &plan.target() {
                        return Err(AppError::cli_command_changed());
                    }
                    self.probe
                        .stage_clawhub(&plan.publication.coordinate, &current)
                        .await
                }
                .await;
                match stage {
                    Ok(staged) => {
                        prepared.staged.insert(item.name.clone(), Arc::new(staged));
                    }
                    Err(error) if error.code == ErrorCode::CliCommandChanged => {
                        self.discard_handle(preview_id);
                        return Err(StartPrepFailure::Drift);
                    }
                    Err(error) if prepared.names.len() == 1 => {
                        return Err(StartPrepFailure::Preparation(error));
                    }
                    Err(error) => {
                        prepared.failed.insert(item.name.clone(), error);
                    }
                }
            }
        }
        Ok(prepared)
    }

    pub(crate) fn bind(
        &self,
        prepared: PreparedStart,
        paths: &AppPaths,
        layout: &ScopeLayout,
    ) -> Result<BoundUpdate, BindFailure> {
        // Confirm the handle has not been consumed by another start meanwhile.
        {
            let now = self.now_ms();
            let mut handles = self.lock_handles();
            match handles.get(&prepared.handle_id) {
                None => return Err(BindFailure::Drift),
                Some(entry) if !self.is_fresh(entry, now) => {
                    handles.remove(&prepared.handle_id);
                    return Err(BindFailure::Expired);
                }
                Some(_) => {}
            }
        }
        if prepared.handle.scope != layout.scope {
            self.discard_handle(&prepared.handle_id);
            return Err(BindFailure::Drift);
        }
        let mut fresh_plan = plan_updates(paths, layout, &prepared.names)
            .map_err(BindFailure::Other)?;
        let mut previous_items = match &prepared.handle.plan {
            HandlePlan::Tracking(tracked_plan) => {
                for item in std::mem::take(&mut fresh_plan.items) {
                    if let Some(skip) = tracked_plan.skipped.iter().find(|s| s.name == item.name) {
                        fresh_plan.skipped.push(skip.clone());
                    } else if let Some(error) = prepared.failed.get(&item.name) {
                        fresh_plan.skipped.push(UpdateSkip {
                            name: item.name,
                            error: error.clone(),
                        });
                    } else {
                        fresh_plan.items.push(item);
                    }
                }
                tracked_plan.items.clone()
            }
            HandlePlan::Pinned(pinned) => vec![pinned.item.clone()],
        };

        // Full-set guard (replaces hash-of-entries comparison from ADR-0026):
        // every previously executable requested target must still execute;
        // any newly skipped target (e.g. fresh staging failure or source
        // disappearance) changes the confirmed preview and rejects the whole
        // start before task registration. Subset retries of executable items
        // remain allowed.
        previous_items.retain(|item| prepared.names.contains(&item.name));
        let expected_names: Vec<&str> = previous_items
            .iter()
            .map(|item| item.name.as_str())
            .collect();
        let fresh_names: Vec<&str> = fresh_plan
            .items
            .iter()
            .map(|item| item.name.as_str())
            .collect();
        if expected_names.len() != fresh_names.len()
            || !expected_names.iter().all(|name| fresh_names.contains(name))
        {
            self.discard_handle(&prepared.handle_id);
            return Err(BindFailure::Drift);
        }

        for fresh in &mut fresh_plan.items {
            let previous = previous_items
                .iter()
                .find(|item| item.name == fresh.name)
                .ok_or_else(|| {
                    self.discard_handle(&prepared.handle_id);
                    BindFailure::Drift
                })?;
            let target = previous.prepared_target.clone().ok_or_else(|| {
                self.discard_handle(&prepared.handle_id);
                BindFailure::Drift
            })?;
            match &prepared.handle.plan {
                HandlePlan::Pinned(pinned) => {
                    let revision = layout
                        .project
                        .as_ref()
                        .map(|project| project.check_revision.as_str());
                    let current_fingerprint = changes::local_fingerprint(&fresh.canonical)
                        .map_err(BindFailure::Other)?;
                    if pinned.root != layout.root
                        || pinned.check_revision.as_deref() != revision
                        || pinned.skill != fresh.name
                        || pinned.identity != ItemIdentity::of(fresh)
                        || pinned.local_fingerprint != current_fingerprint
                    {
                        self.discard_handle(&prepared.handle_id);
                        return Err(BindFailure::Drift);
                    }
                    if target.is_git() {
                        fresh.expected_local_fingerprint =
                            Some(pinned.local_fingerprint.clone());
                    }
                }
                HandlePlan::Tracking(_) => {
                    if target.is_git() {
                        fresh.expected_local_fingerprint = Some(
                            changes::local_fingerprint(&fresh.canonical)
                                .map_err(BindFailure::Other)?,
                        );
                    }
                }
            }
            if target.is_git() {
                if let UpdateTarget::Tracking(TrackingTarget::Git { cli_source }) = &target
                    && fresh.source != *cli_source
                {
                    self.discard_handle(&prepared.handle_id);
                    return Err(BindFailure::Drift);
                }
                fresh.prepared_target = Some(target);
                continue;
            }
            // Marketplace targets: staging integrity first (verify.failed),
            // then local/record drift (never leaking batch.target_changed).
            if let Err(error) = target.check_staged() {
                self.discard_handle(&prepared.handle_id);
                return Err(BindFailure::StagingInvalid(AppError::verify_failed(
                    error.message,
                )));
            }
            if let Err(error) = target.check_source(paths, layout) {
                self.discard_handle(&prepared.handle_id);
                return Err(match error.code {
                    ErrorCode::BatchTargetChanged | ErrorCode::CliCommandChanged => {
                        BindFailure::Drift
                    }
                    _ => BindFailure::Other(error),
                });
            }
            let current_records =
                Records::read(&layout.lock_path).map_err(BindFailure::Other)?;
            if fresh.marketplace_record() != previous.marketplace_record()
                || current_records.skills.get(&fresh.name) != previous.marketplace_record()
            {
                self.discard_handle(&prepared.handle_id);
                return Err(BindFailure::Drift);
            }
            fresh.prepared_target = Some(match &target {
                UpdateTarget::Tracking(TrackingTarget::SkillHub(plan)) => {
                    UpdateTarget::Tracking(TrackingTarget::SkillHub(plan.clone()))
                }
                UpdateTarget::Pinned(PinnedTarget::SkillHub {
                    plan,
                    target_fingerprint,
                }) => UpdateTarget::Pinned(PinnedTarget::SkillHub {
                    plan: plan.clone(),
                    target_fingerprint: target_fingerprint.clone(),
                }),
                UpdateTarget::Tracking(TrackingTarget::ClawHub { plan, staged }) => {
                    let staged = plan
                        .staged
                        .clone()
                        .or_else(|| staged.clone())
                        .or_else(|| prepared.staged.get(&fresh.name).cloned());
                    let Some(staged) = staged else {
                        self.discard_handle(&prepared.handle_id);
                        return Err(BindFailure::Drift);
                    };
                    let mut bound_plan = (**plan).clone();
                    bound_plan.attach_staged_shared(staged.clone());
                    UpdateTarget::Tracking(TrackingTarget::ClawHub {
                        plan: Box::new(bound_plan),
                        staged: Some(staged),
                    })
                }
                UpdateTarget::Pinned(PinnedTarget::ClawHub {
                    plan,
                    staged,
                    target_fingerprint,
                }) => UpdateTarget::Pinned(PinnedTarget::ClawHub {
                    plan: plan.clone(),
                    staged: staged.clone(),
                    target_fingerprint: target_fingerprint.clone(),
                }),
                UpdateTarget::Tracking(TrackingTarget::Git { .. })
                | UpdateTarget::Pinned(PinnedTarget::Git { .. }) => unreachable!(
                    "git targets returned above"
                ),
            });
        }
        let execution = fresh_plan.into_execution().map_err(BindFailure::Other)?;
        Ok(BoundUpdate {
            plan: execution,
            expected_commands: prepared.handle.commands,
        })
    }

    pub(crate) fn registered<T>(
        &self,
        preview_id: Option<&str>,
        result: Result<T, AppError>,
    ) -> Result<T, AppError> {
        if result.is_ok()
            && let Some(id) = preview_id
        {
            self.discard_handle(id);
        }
        result
    }

    async fn prepare_pinned(
        &self,
        layout: &ScopeLayout,
        item: &UpdateItem,
    ) -> Result<PinnedPreparation, PrepIssue> {
        let base_target = item.prepared_target.as_ref().ok_or_else(|| {
            PrepIssue::general(AppError::cli_command_changed())
        })?;
        let local_fingerprint = changes::local_fingerprint(&item.canonical)
            .map_err(PrepIssue::general)?;
        if local_fingerprint.is_empty() {
            return Err(PrepIssue::general(AppError::skill_fingerprint_failed(
                "empty local fingerprint",
            )));
        }
        match base_target {
            UpdateTarget::Tracking(TrackingTarget::Git { .. }) => {
                self.prepare_git_pinned(layout, item).await
            }
            UpdateTarget::Tracking(TrackingTarget::SkillHub(plan)) => {
                self.prepare_skillhub_pinned(layout, item, plan).await
            }
            UpdateTarget::Tracking(TrackingTarget::ClawHub { plan, .. }) => {
                self.prepare_clawhub_pinned(item, plan).await
            }
            UpdateTarget::Pinned(_) => Err(PrepIssue::general(AppError::cli_command_changed())),
        }
    }

    async fn prepare_git_pinned(
        &self,
        layout: &ScopeLayout,
        item: &UpdateItem,
    ) -> Result<PinnedPreparation, PrepIssue> {
        let entry = layout
            .lock()
            .map_err(PrepIssue::general)?
            .get(&item.name)
            .cloned()
            .ok_or_else(|| PrepIssue::general(AppError::cli_command_changed()))?;
        let target = crate::update_target::resolve(&entry).map_err(|error| {
            PrepIssue::general(AppError::skill_source_unresolvable(
                &item.name,
                error.detail(),
            ))
        })?;
        if target.cli_source() != item.source || entry.skill_folder_hash != item.lock_hash {
            return Err(PrepIssue::general(AppError::cli_command_changed()));
        }
        let skill_path = entry
            .skill_path
            .as_deref()
            .and_then(crate::update::github::normalize_tree_path)
            .ok_or_else(|| {
                PrepIssue::path_missing(AppError::update_preview_failed(tr!(
                    "update.prep.missing_skill_path"
                )))
            })?;
        let commit = self
            .archive
            .latest_commit(&target.source, target.reference.as_deref())
            .await
            .map_err(|error| PrepIssue::general(error.to_app_error()))?;
        let archives = SourceArchives::new(
            self.archive.clone(),
            CommitArchiveCache::new(&self.paths),
            Arc::new(crate::update::SystemClock),
            crate::update::UPDATE_CHECK_CACHE_TTL_MS,
            ArchiveLimits::default(),
        );
        let acquired = archives
            .acquire_commit(&target.source, &commit)
            .await
            .map_err(|error| {
                PrepIssue::general(archive_app_error(error))
            })?;
        let archive = acquired.archive;
        let base_source = target.source.clone();
        let folder_lookup = skill_path.clone();
        let (target_guard, target_fingerprint) = tokio::task::spawn_blocking(
            move || -> Result<(tempfile::TempDir, String), PrepIssue> {
                let folder = skill_folder(&archive, &folder_lookup).ok_or_else(|| {
                    PrepIssue::path_missing(AppError::update_preview_failed(tr!(
                        "update.prep.skill_path_gone"
                    )))
                })?;
                let guard = changes::extract_folder(&archive, &folder).map_err(PrepIssue::general)?;
                let fingerprint = changes::local_fingerprint(guard.path())
                    .map_err(PrepIssue::general)?;
                Ok((guard, fingerprint))
            },
        )
        .await
        .map_err(|error| {
            PrepIssue::general(AppError::task_internal(&tr!("update.prep.context_changes"), error))
        })??;
        let mut pinned = item.clone();
        pinned.prepared_target = Some(UpdateTarget::Pinned(PinnedTarget::Git {
            commit: commit.clone(),
            base_source,
            tracking_ref: target.reference.clone(),
            target_fingerprint: target_fingerprint.clone(),
        }));
        let reference = target.reference.clone();
        let evidence = ChangeEvidence {
            kind: "git".into(),
            label: format!(
                "commit {} · {}",
                &commit[..commit.len().min(12)],
                reference.as_deref().unwrap_or(&tr!("update.prep.default_branch"))
            ),
        };
        Ok(PinnedPreparation {
            target_root: target_guard.path().to_path_buf(),
            _target_guard: Some(target_guard),
            item: pinned,
            reference,
            evidence,
            staging_command: None,
        })
    }

    async fn prepare_skillhub_pinned(
        &self,
        layout: &ScopeLayout,
        item: &UpdateItem,
        plan: &SkillhubPlan,
    ) -> Result<PinnedPreparation, PrepIssue> {
        plan.check(&self.paths, layout).map_err(PrepIssue::general)?;
        let mut spec = plan.command();
        let staging_command = crate::cli::commands::display_command(&spec);
        spec.cli_context = Some(crate::cli::commands::CliCommandContext::background(
            "update-preview",
            Some(plan.publication.coordinate.canonical()),
        ));
        let output = self
            .executor
            .run(spec, CancelToken::new())
            .await
            .map_err(|error| {
                PrepIssue::general(crate::error::cli::classify_exec_error(
                    crate::error::cli::CliAction::Install,
                    error,
                ))
            })?;
        let root = crate::tasks::marketplace::validate_staged(plan, &output)
            .map_err(PrepIssue::general)?;
        let fingerprint_root = root.clone();
        let target_fingerprint = tokio::task::spawn_blocking(move || {
            changes::local_fingerprint(&fingerprint_root).map_err(PrepIssue::general)
        })
        .await
        .map_err(|error| {
            PrepIssue::general(AppError::task_internal(&tr!("update.prep.context_changes"), error))
        })??;
        let mut pinned_plan = plan.clone();
        pinned_plan.prestaged = true;
        let mut pinned = item.clone();
        pinned.prepared_target = Some(UpdateTarget::Pinned(PinnedTarget::SkillHub {
            plan: Box::new(pinned_plan),
            target_fingerprint: target_fingerprint.clone(),
        }));
        let evidence = ChangeEvidence {
            kind: "skillhub".into(),
            label: format!(
                "SkillHub {} · {}",
                plan.publication.coordinate.canonical(),
                plan.detail.summary.version
            ),
        };
        Ok(PinnedPreparation {
            target_root: root,
            _target_guard: None,
            item: pinned,
            reference: None,
            evidence,
            staging_command: Some(staging_command),
        })
    }

    async fn prepare_clawhub_pinned(
        &self,
        item: &UpdateItem,
        plan: &crate::tasks::marketplace::clawhub::Plan,
    ) -> Result<PinnedPreparation, PrepIssue> {
        let target = self
            .probe
            .clawhub_target(&plan.publication.coordinate)
            .await
            .map_err(PrepIssue::general)?;
        if target != plan.target() {
            return Err(PrepIssue::general(AppError::cli_command_changed()));
        }
        let staged = Arc::new(
            self.probe
                .stage_clawhub(&plan.publication.coordinate, &target)
                .await
                .map_err(PrepIssue::general)?,
        );
        let target_fingerprint = staged.content_hash.clone();
        let target_root = staged.path().to_path_buf();
        let mut pinned_plan = plan.clone();
        pinned_plan.attach_staged_shared(staged.clone());
        let mut pinned = item.clone();
        pinned.prepared_target = Some(UpdateTarget::Pinned(PinnedTarget::ClawHub {
            plan: Box::new(pinned_plan),
            staged,
            target_fingerprint: target_fingerprint.clone(),
        }));
        let evidence = ChangeEvidence {
            kind: "clawhub".into(),
            label: format!("ClawHub {}", plan.reference_label()),
        };
        Ok(PinnedPreparation {
            target_root,
            _target_guard: None,
            item: pinned,
            reference: None,
            evidence,
            staging_command: None,
        })
    }

    async fn prepare_marketplace_updates(
        &self,
        layout: &ScopeLayout,
        plan: &mut UpdatePlan,
    ) -> Result<(), AppError> {
        if !plan
            .items
            .iter()
            .any(|item| item.prepared_target.is_none() && item.marketplace_record().is_some())
        {
            return Ok(());
        }
        let single = plan.total() == 1;
        let needs_skillhub = plan.items.iter().any(|item| {
            item.marketplace_record().is_some_and(|record| {
                record.coordinate.source == MarketplaceSource::Skillhub
            })
        });
        let (runtime, cli_error) = if needs_skillhub {
            match self.probe.skillhub_runtime().await {
                Ok(runtime) => (Some(runtime), None),
                Err(error) => (None, Some(error)),
            }
        } else {
            (None, None)
        };
        for mut item in std::mem::take(&mut plan.items) {
            let Some(record) = item.marketplace_record().cloned() else {
                plan.items.push(item);
                continue;
            };
            if item.prepared_target.is_some() {
                plan.items.push(item);
                continue;
            }
            let prepared = self
                .prepare_marketplace_update_item(&item, &record, layout, &runtime, &cli_error)
                .await;
            match prepared {
                Ok(target) => {
                    item.prepared_target = Some(target);
                    plan.items.push(item);
                }
                Err(error) if single => return Err(error),
                Err(error) => plan.skipped.push(UpdateSkip {
                    name: item.name,
                    error,
                }),
            }
        }
        Ok(())
    }

    async fn prepare_marketplace_update_item(
        &self,
        item: &UpdateItem,
        record: &Installation,
        layout: &ScopeLayout,
        runtime: &Option<runtime::Runtime>,
        cli_error: &Option<AppError>,
    ) -> Result<UpdateTarget, AppError> {
        match record.coordinate.source {
            MarketplaceSource::Skillhub => {
                let runtime = runtime.clone().ok_or_else(|| {
                    cli_error.clone().unwrap_or_else(|| {
                        AppError::marketplace_cli_unavailable(tr!("update.prep.cli_unavailable"))
                    })
                })?;
                let detail = self.probe.skillhub_detail(&record.coordinate).await?;
                if detail.original_name.as_deref() != Some(&item.name) {
                    return Err(AppError::marketplace_unavailable(tr!(
                        "clawhub.original_name_changed",
                        new_name = &item.name
                    )));
                }
                if let Some(error) = &detail.install_error {
                    return Err(error.clone());
                }
                let paths = self.paths.clone();
                let layout = layout.clone();
                let item_snapshot = item.clone();
                let record = record.clone();
                let now = self.now_ms();
                let prepared = tokio::task::spawn_blocking(move || {
                    let previous_paths = crate::tasks::uninstall::plan_uninstall(
                        &paths,
                        &layout,
                        &layout.scope.skill_id(&item_snapshot.name),
                    )?;
                    let previous_fingerprint =
                        crate::baseline::fingerprint_folder(&item_snapshot.canonical)
                            .map_err(AppError::skill_fingerprint_failed)?
                            .content_hash;
                    let prepared = SkillhubPlan {
                        publication: crate::tasks::publication::Plan {
                            name: detail
                                .original_name
                                .clone()
                                .expect("validated original name"),
                            coordinate: detail.summary.coordinate.clone(),
                            layout: layout.clone(),
                            targets: item_snapshot.targets.clone(),
                            previous: Some(record.clone()),
                            previous_paths: Some(previous_paths),
                            previous_fingerprint: Some(previous_fingerprint),
                        },
                        detail,
                        runtime,
                        stage: StagingDirectory::new()?,
                        created_at: now,
                        prestaged: false,
                    };
                    prepared.check(&paths, &layout)?;
                    Ok::<_, AppError>(prepared)
                })
                .await
                .map_err(|error| {
                    AppError::task_internal(&tr!("update.prep.context_market_preview"), error)
                })??;
                Ok(UpdateTarget::Tracking(TrackingTarget::SkillHub(Box::new(
                    prepared,
                ))))
            }
            MarketplaceSource::Clawhub => {
                let prepared = self
                    .probe
                    .clawhub_update_plan(
                        &item.name,
                        record,
                        layout,
                        item.targets.clone(),
                    )
                    .await?;
                Ok(UpdateTarget::Tracking(TrackingTarget::ClawHub {
                    plan: Box::new(prepared),
                    staged: None,
                }))
            }
        }
    }
}

fn archive_app_error(error: ArchiveError) -> AppError {
    match error {
        ArchiveError::Fetch(fetch) => fetch.to_app_error(),
        ArchiveError::TooLarge { detail } | ArchiveError::Invalid { detail } => {
            AppError::update_preview_failed(detail)
        }
        ArchiveError::TooManyFiles { limit } => AppError::update_preview_failed(format!(
            "archive file count exceeds limit {limit}"
        )),
    }
}

struct PinnedPreparation {
    item: UpdateItem,
    reference: Option<String>,
    evidence: ChangeEvidence,
    staging_command: Option<String>,
    target_root: PathBuf,
    _target_guard: Option<tempfile::TempDir>,
}

#[cfg(test)]
mod tests;
