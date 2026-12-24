//! Mutation task foundation: task ids, per-task channels, phases, progress,
//! single-writer mutation permits, and cancellable preview tasks.

use std::collections::HashMap;
use crate::tr;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use tokio::sync::{Notify, Semaphore};

use crate::cli::CliRuntimeProvider;
use crate::error::cli::{self, CliAction};
use crate::error::{AppError, ErrorCode};
use crate::interrupted::{InterruptedMutation, MarkerStore, MutationKind};
use crate::paths::AppPaths;
#[cfg(test)]
use crate::process::ExecError;
use crate::process::{CancelToken, ProcessExecutor};
use crate::time::now_ms;

use super::conflicts::{ConflictInfo, ConflictProvider};
use super::install::{self, INSTALL_TIMEOUT, InstallPlan, InstallRequest, validate_request};
use super::parser::{ParsedSkill, PreviewParseOutcome};
use super::session;
use super::source::{SourceSpec, validate_source};
use super::uninstall as uninstall_task;
use super::update as update_task;

pub(crate) mod batch;
mod clawhub;
mod cli_preview;
mod expert_packs;
mod marketplace;
mod scoped_mutation;

pub type TaskId = String;
pub type EventSink = Arc<dyn Fn(TaskEvent) + Send + Sync>;

pub const PREVIEW_TIMEOUT: Duration = crate::timeouts::PREVIEW_TIMEOUT;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskPhase {
    Preparing,
    /// Preview clones the repository before parsing its SKILL.md files.
    Cloning,
    /// Update writes the mandatory pre-operation backup before the CLI runs.
    Backup,
    RunningCli,
    Verifying,
    Completed,
    Failed,
    Cancelled,
}

impl TaskPhase {
    pub fn is_final(self) -> bool {
        matches!(self, Self::Completed | Self::Failed | Self::Cancelled)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskAction {
    Preview,
    Install,
    Update,
    Uninstall,
    Batch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskOverall {
    Success,
    Partial,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskSkillStatus {
    Installed,
    Updated,
    Removed,
    Skipped,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskSkillResult {
    pub name: String,
    pub status: TaskSkillStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<AppError>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub backup_path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskResult {
    /// Which mutation produced this result (`preview` for read-only tasks).
    pub action: TaskAction,
    /// Scope that owns this result; results never cross scopes.
    pub scope: crate::scope::ScopeId,
    pub overall: TaskOverall,
    pub skills: Vec<TaskSkillResult>,
    pub warnings: Vec<AppError>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub backup_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub log_path: Option<String>,
    /// Epoch milliseconds; set when the task was registered.
    pub started_at: u64,
    pub finished_at_epoch_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preview: Option<PreviewSummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub batch: Option<super::batch::BatchResult>,
}

/// Identity of a running task, captured at registration. The session builds
/// its `TaskResult` from this, so a completed result is valid at construction
/// instead of being patched by `finish`.
#[derive(Debug, Clone)]
pub struct TaskEnvelope {
    pub action: TaskAction,
    pub scope: crate::scope::ScopeId,
    pub started_at: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewSkill {
    pub name: String,
    pub description: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub conflict: Option<ConflictInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewSummary {
    /// Normalized GitHub shorthand or HTTPS Git clone URL.
    pub source: String,
    pub skills: Vec<PreviewSkill>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub raw_output: Option<String>,
    pub parse_failed: bool,
    pub no_skills: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskEvent {
    pub task_id: String,
    pub phase: TaskPhase,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skill: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub completed: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<TaskResult>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<AppError>,
}

impl TaskEvent {
    pub(super) fn progress(
        task_id: &str,
        phase: TaskPhase,
        message: impl Into<String>,
        completed: u32,
        total: u32,
    ) -> Self {
        Self {
            task_id: task_id.to_string(),
            phase,
            message: message.into(),
            skill: None,
            completed: Some(completed),
            total: Some(total),
            result: None,
            error: None,
        }
    }

    fn finished(
        task_id: &str,
        phase: TaskPhase,
        message: impl Into<String>,
        completed: u32,
        total: u32,
        result: TaskResult,
        error: Option<AppError>,
    ) -> Self {
        Self {
            task_id: task_id.to_string(),
            phase,
            message: message.into(),
            skill: None,
            completed: Some(completed),
            total: Some(total),
            result: Some(result),
            error,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CancelAck {
    pub task_id: String,
    pub accepted: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// Snapshot of the one in-flight mutation, returned to the exit dialog and
/// attached to the `exit-requested` event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActiveMutationInfo {
    pub task_id: String,
    pub scope: crate::scope::ScopeId,
    pub kind: MutationKind,
    pub skills: Vec<String>,
    pub started_at_epoch_ms: u64,
    pub snapshot_paths: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShutdownReport {
    /// The mutation that was active when shutdown started, if any.
    pub active: Option<ActiveMutationInfo>,
    pub cancelled_tasks: usize,
    /// True when a mutation did not reach a final state within the grace
    /// period; the process group may still have been killed by the executor.
    pub timed_out: bool,
}

#[derive(Debug, Clone)]
pub struct TaskManagerConfig {
    pub preview_timeout: Duration,
    pub install_timeout: Duration,
}

impl Default for TaskManagerConfig {
    fn default() -> Self {
        Self {
            preview_timeout: PREVIEW_TIMEOUT,
            install_timeout: INSTALL_TIMEOUT,
        }
    }
}

pub struct TaskManager {
    inner: Arc<Inner>,
}

pub struct NativeMutationGuard {
    manager: TaskManager,
    _permit: MutationPermit,
}
impl Drop for NativeMutationGuard {
    fn drop(&mut self) {
        *self.manager.inner.native_mutation.lock().unwrap_or_else(|e| e.into_inner()) = None;
        self.manager.inner.finished_notify.notify_waiters();
    }
}

struct Inner {
    runtime: Arc<dyn CliRuntimeProvider>,
    executor: Arc<dyn ProcessExecutor>,
    conflicts: Arc<dyn ConflictProvider>,
    paths: AppPaths,
    projects: Arc<crate::projects::ProjectRegistry>,
    marker: MarkerStore,
    tasks: Mutex<HashMap<TaskId, TaskEntry>>,
    native_mutation: Mutex<Option<ActiveMutationInfo>>,
    next_id: AtomicU64,
    mutation_slots: Arc<Semaphore>,
    config: TaskManagerConfig,
    batch_previews: crate::preview_cache::PreviewCache<super::batch::BatchPlan>,
    pack_previews: crate::preview_cache::PreviewCache<super::expert_packs::Plan>,
    marketplace_previews: crate::preview_cache::PreviewCache<super::marketplace::Plan>,
    clawhub_previews: crate::preview_cache::PreviewCache<super::marketplace::clawhub::Plan>,
    update_targets: update_task::UpdateTargets,
    shutting_down: AtomicBool,
    finished_notify: Notify,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TaskState {
    Running,
    /// The write is done but the retention sweep and the final event are not.
    /// Shutdown must keep waiting, or an exit can interrupt a backup delete
    /// and leave a half-deleted snapshot that can never be selected again.
    Finishing,
    Finished,
}

#[derive(Debug, Clone)]
struct MutationState {
    scope: crate::scope::ScopeId,
    /// Lock entry this mutation writes; recorded in the interruption marker so
    /// the next launch inspects the crashed Scope, not the global store.
    lock_path: String,
    kind: MutationKind,
    skills: Vec<String>,
    started_at_epoch_ms: u64,
    snapshot_paths: Vec<String>,
}

struct TaskEntry {
    state: TaskState,
    scope: crate::scope::ScopeId,
    cancel: CancelToken,
    /// Install tasks become non-cancellable immediately before the CLI spawns.
    cancellable: bool,
    /// Present for install/update/uninstall (never for preview).
    mutation: Option<MutationState>,
    action: TaskAction,
    started_at_epoch_ms: u64,
}

struct RegisteredMutation {
    task_id: TaskId,
    cancel: CancelToken,
    envelope: TaskEnvelope,
}

#[derive(Debug)]
pub(super) enum FinishOutcome {
    Completed(TaskResult, String),
    Failed(AppError),
    Cancelled,
}

/// Held for the duration of a mutation or a Project root change.
/// `try_acquire_mutation` backs the serialized write slot; preview never takes
/// this permit. Lock order is always permit, then the Project registry mutex.
pub struct MutationPermit {
    _policy: crate::app_data::coordination::Operation,
    _permit: tokio::sync::OwnedSemaphorePermit,
}

/// Held across a Relocate or Forget so no mutation can pin a layout to a root
/// while the registry rewrites that root. Add, active-scope switching, reads
/// and project update checks stay outside the slot.
#[must_use = "hold the guard until the registry write finishes"]
pub struct RegistryChangeGuard {
    _permit: MutationPermit,
}

impl std::fmt::Debug for RegistryChangeGuard {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("RegistryChangeGuard")
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for MutationPermit {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("MutationPermit")
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for TaskManager {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let count = self
            .inner
            .tasks
            .lock()
            .map(|tasks| tasks.len())
            .unwrap_or_default();
        formatter
            .debug_struct("TaskManager")
            .field("tasks", &count)
            .finish_non_exhaustive()
    }
}

/// One marker record for a running mutation. The two marker writers share it
/// so the recorded lock path cannot drift from the task state.
fn mutation_record(task_id: &str, mutation: &MutationState) -> InterruptedMutation {
    InterruptedMutation {
        task_id: task_id.to_string(),
        kind: mutation.kind,
        scope: mutation.scope.clone(),
        lock_path: Some(mutation.lock_path.clone()),
        skills: mutation.skills.clone(),
        started_at_epoch_ms: mutation.started_at_epoch_ms,
        snapshot_paths: mutation.snapshot_paths.clone(),
    }
}

pub(crate) enum AutoUpdateStart {
    Started(TaskId),
    Skipped(&'static str),
}

enum UpdateStartFailure {
    Expired,
    Drift,
    App(AppError),
}

impl UpdateStartFailure {
    fn from_prep(failure: update_task::StartPrepFailure) -> Self {
        match failure {
            update_task::StartPrepFailure::Expired => Self::Expired,
            update_task::StartPrepFailure::Drift => Self::Drift,
            update_task::StartPrepFailure::Preparation(error) => Self::App(error),
        }
    }

    fn from_bind(failure: update_task::BindFailure) -> Self {
        match failure {
            update_task::BindFailure::Expired => Self::Expired,
            update_task::BindFailure::Drift => Self::Drift,
            update_task::BindFailure::StagingInvalid(error)
            | update_task::BindFailure::Other(error) => Self::App(error),
        }
    }

    fn into_manual_app_error(self) -> AppError {
        match self {
            Self::Expired | Self::Drift => AppError::cli_command_changed(),
            Self::App(error) => error,
        }
    }
}

impl TaskManager {
    pub fn new(
        runtime: Arc<dyn CliRuntimeProvider>,
        executor: Arc<dyn ProcessExecutor>,
        conflicts: Arc<dyn ConflictProvider>,
        paths: AppPaths,
        config: TaskManagerConfig,
    ) -> Self {
        let projects = Arc::new(crate::projects::ProjectRegistry::new(paths.clone()));
        Self::with_projects(runtime, executor, conflicts, paths, projects, config)
    }

    /// Production shares the app registry so a scope switch and a task see one
    /// registry file.
    pub fn with_projects(
        runtime: Arc<dyn CliRuntimeProvider>,
        executor: Arc<dyn ProcessExecutor>,
        conflicts: Arc<dyn ConflictProvider>,
        paths: AppPaths,
        projects: Arc<crate::projects::ProjectRegistry>,
        config: TaskManagerConfig,
    ) -> Self {
        let archive: Arc<dyn crate::update::archive::ArchiveClient> = Arc::new(
            crate::update::archive::SourceArchiveClient::new(paths.clone()),
        );
        Self::with_projects_and_archive(
            runtime, executor, conflicts, paths, projects, config, archive,
        )
    }

    pub fn with_projects_and_archive(
        runtime: Arc<dyn CliRuntimeProvider>,
        executor: Arc<dyn ProcessExecutor>,
        conflicts: Arc<dyn ConflictProvider>,
        paths: AppPaths,
        projects: Arc<crate::projects::ProjectRegistry>,
        config: TaskManagerConfig,
        archive: Arc<dyn crate::update::archive::ArchiveClient>,
    ) -> Self {
        Self {
            inner: Arc::new(Inner {
                update_targets: update_task::UpdateTargets::new(
                    paths.clone(),
                    runtime.clone(),
                    executor.clone(),
                    archive,
                ),
                runtime,
                executor,
                conflicts,
                marker: MarkerStore::new(&paths),
                paths,
                projects,
                tasks: Mutex::new(HashMap::new()),
                native_mutation: Mutex::new(None),
                next_id: AtomicU64::new(1),
                mutation_slots: Arc::new(Semaphore::new(1)),
                config,
                batch_previews: crate::preview_cache::PreviewCache::new_evict_oldest(
                    30 * 60 * 1000,
                    32,
                ),
                pack_previews: crate::preview_cache::PreviewCache::new(900_000, 32),
                marketplace_previews: crate::preview_cache::PreviewCache::new(900_000, 32),
                clawhub_previews: crate::preview_cache::PreviewCache::new(900_000, 32),
                shutting_down: AtomicBool::new(false),
                finished_notify: Notify::new(),
            }),
        }
    }

    /// Resolve a ready Scope. The scoped-mutation module acquires the write
    /// slot before calling this and owns it until work actually finishes.
    /// Preview resolves without the slot because it is read-only; a concurrent
    /// Relocate can make it fail as a Scope error.
    fn scope_layout(
        &self,
        scope: &crate::scope::ScopeId,
    ) -> Result<crate::scope_layout::ScopeLayout, AppError> {
        let layout = crate::scope_layout::ScopeLayout::resolve_detected(
            &self.inner.paths,
            &self.inner.projects,
            scope,
        )?;
        layout.ensure_mutation_ready()?;
        Ok(layout)
    }

    /// Try to become the single active writer. Concurrent callers get
    /// `task.busy` immediately (no queueing) so the UI can report it. Every
    /// mutation takes this before resolving its layout, so a held permit is
    /// also what keeps a Project root from moving.
    pub fn try_acquire_mutation(&self) -> Result<MutationPermit, AppError> {
        self.ensure_not_shutting_down()?;
        let permit = Arc::clone(&self.inner.mutation_slots)
            .try_acquire_owned()
            .map_err(|_| AppError::task_busy())?;
        // Shutdown may begin between the first check and slot acquisition.
        self.ensure_not_shutting_down()?;
        Ok(MutationPermit {
            _policy: self
                .inner
                .paths
                .data_coordination
                .operation(crate::settings::data_preferences(&self.inner.paths)),
            _permit: permit,
        })
    }

    fn ensure_not_shutting_down(&self) -> Result<(), AppError> {
        if self.inner.shutting_down.load(Ordering::SeqCst) {
            return Err(AppError::task_shutting_down());
        }
        Ok(())
    }

    /// The single in-flight install/update/uninstall, if any. Preview tasks are
    /// read-only and intentionally excluded: closing the window during a
    /// preview does not risk a half-written skill store.
    pub fn active_mutation(&self) -> Option<ActiveMutationInfo> {
        if let Some(active) = self.inner.native_mutation.lock().unwrap_or_else(|e| e.into_inner()).clone() {
            return Some(active);
        }
        let tasks = self.lock_tasks();
        tasks.iter().find_map(|(task_id, entry)| {
            if entry.state == TaskState::Finished {
                return None;
            }
            entry.mutation.as_ref().map(|mutation| ActiveMutationInfo {
                task_id: task_id.clone(),
                scope: mutation.scope.clone(),
                kind: mutation.kind,
                skills: mutation.skills.clone(),
                started_at_epoch_ms: mutation.started_at_epoch_ms,
                snapshot_paths: mutation.snapshot_paths.clone(),
            })
        })
    }

    pub fn has_running_mutation(&self) -> bool {
        self.active_mutation().is_some()
    }

    /// Native plugin workers share the write slot, but never enter Skill locks,
    /// snapshots, cancellation tokens or interruption records.
    pub fn begin_native_plugin(&self, target: String) -> Result<NativeMutationGuard, AppError> {
        self.begin_native_operation(MutationKind::NativePlugin, crate::scope::ScopeId::global(), target)
    }

    pub fn begin_mcp(&self, scope: crate::scope::ScopeId, target: String) -> Result<NativeMutationGuard, AppError> {
        self.begin_native_operation(MutationKind::IndependentMcp, scope, target)
    }

    fn begin_native_operation(&self, kind: MutationKind, scope: crate::scope::ScopeId, target: String) -> Result<NativeMutationGuard, AppError> {
        let permit = self.try_acquire_mutation()?;
        *self.inner.native_mutation.lock().unwrap_or_else(|e| e.into_inner()) = Some(ActiveMutationInfo {
            task_id: uuid::Uuid::new_v4().to_string(),
            scope,
            kind,
            skills: vec![target],
            started_at_epoch_ms: now_ms(),
            snapshot_paths: vec![],
        });
        Ok(NativeMutationGuard { manager: self.clone(), _permit: permit })
    }

    /// Acquire the write slot for a Project root change. Relocate and Forget
    /// hold the guard across the whole registry call, so no mutation can pin a
    /// layout to a root while it moves. The busy detail names a registered
    /// task; native attach/detach hold the permit without registering, so the
    /// generic message is the honest fallback.
    pub fn begin_registry_change(&self) -> Result<RegistryChangeGuard, AppError> {
        match self.try_acquire_mutation() {
            Ok(permit) => Ok(RegistryChangeGuard { _permit: permit }),
            Err(error) if error.code == ErrorCode::TaskBusy => match self.active_mutation() {
                Some(active) => Err(error.detail(tr!(
                    "task.manager.busy_rejected",
                    kind = active.kind.label(),
                    skills = crate::i18n::join_list(&active.skills)
                ))),
                None => Err(error.detail(tr!("task.manager.another_write_running"))),
            },
            Err(error) => Err(error),
        }
    }

    /// Write the interruption marker before the first disk write. Failures are
    /// non-fatal: the operation still runs, only crash forensics degrade.
    fn begin_marker(&self, task_id: &str) {
        let record = {
            let tasks = self.lock_tasks();
            let Some(mutation) = tasks.get(task_id).and_then(|entry| entry.mutation.as_ref())
            else {
                return;
            };
            mutation_record(task_id, mutation)
        };
        let _ = self.inner.marker.begin(&record);
    }

    /// Record a mandatory backup snapshot as soon as it exists so the next
    /// startup report can point at it.
    fn record_snapshot(&self, task_id: &str, snapshot: &Path) {
        let record = {
            let mut tasks = self.lock_tasks();
            let Some(entry) = tasks.get_mut(task_id) else {
                return;
            };
            let Some(mutation) = entry.mutation.as_mut() else {
                return;
            };
            let snapshot = snapshot.to_string_lossy().into_owned();
            if !mutation.snapshot_paths.contains(&snapshot) {
                mutation.snapshot_paths.push(snapshot);
            }
            mutation_record(task_id, mutation)
        };
        let _ = self.inner.marker.begin(&record);
    }

    /// Cancel every running task (preview included). Mutation tokens bypass the
    /// user-facing `cancellable` seal: a confirmed app exit must kill the
    /// process group even while a CLI is writing.
    pub fn cancel_all_tasks(&self) -> usize {
        let mut tasks = self.lock_tasks();
        let mut cancelled = 0;
        for entry in tasks.values_mut() {
            if entry.state == TaskState::Running {
                entry.cancel.cancel();
                cancelled += 1;
            }
        }
        cancelled
    }

    /// Stop for application exit: keep the marker (so the next launch warns),
    /// cancel all tasks and wait briefly for mutation process groups to be
    /// reaped. The executor escalates SIGTERM -> 3s -> SIGKILL, so six seconds
    /// covers that cleanup. Unregistered native workers cannot be cancelled;
    /// shutdown waits for them to release the write slot before exiting.
    pub async fn shutdown_mutations(&self) -> ShutdownReport {
        self.inner.shutting_down.store(true, Ordering::SeqCst);
        let active = self.active_mutation();
        let cancelled_tasks = self.cancel_all_tasks();
        if active.as_ref().is_none_or(|task| matches!(task.kind, MutationKind::NativePlugin | MutationKind::IndependentMcp)) {
            // Native Attach/Detach and blocking planning own the write slot
            // without a registry entry. They cannot be cancelled safely, so
            // wait for their actual worker to release it before app.exit().
            // The wait is bounded: a worker stuck on a slow or network mount
            // must not leave a closed window with a process that never exits.
            let timed_out = tokio::time::timeout(
                Duration::from_secs(6),
                self.inner.mutation_slots.acquire(),
            )
            .await
            .is_err();
            return ShutdownReport {
                active,
                cancelled_tasks,
                timed_out,
            };
        }

        let deadline = tokio::time::Instant::now() + Duration::from_secs(6);
        let timed_out = self.wait_for_mutations_to_settle(deadline).await;
        // Unlike forced standalone shutdown, a settled batch writer and its
        // verification have completed cleanly. Do not report a graceful stop
        // as a crash; keep the marker if the writer timed out mid-flight.
        if !timed_out
            && active
                .as_ref()
                .is_some_and(|task| task.kind == MutationKind::Batch)
        {
            let _ = self.inner.marker.clear();
        }
        ShutdownReport {
            active,
            cancelled_tasks,
            timed_out,
        }
    }

    async fn wait_for_mutations_to_settle(&self, deadline: tokio::time::Instant) -> bool {
        loop {
            if !self.has_running_mutation() {
                return false;
            }
            let notified = self.inner.finished_notify.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if !self.has_running_mutation() {
                return false;
            }
            tokio::select! {
                _ = notified => {}
                _ = tokio::time::sleep_until(deadline) => return true,
            }
        }
    }

    /// App replacement already holds the mutation permit. Stop and reap the
    /// remaining read-only preview processes before handing off to a new app.
    pub async fn shutdown_for_restart(&self) -> Result<(), AppError> {
        self.inner.shutting_down.store(true, Ordering::SeqCst);
        self.cancel_all_tasks();
        let deadline = tokio::time::Instant::now() + Duration::from_secs(6);
        loop {
            let notified = self.inner.finished_notify.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if !self
                .lock_tasks()
                .values()
                .any(|entry| entry.state != TaskState::Finished)
            {
                return Ok(());
            }
            tokio::select! {
                _ = notified => {},
                _ = tokio::time::sleep_until(deadline) => {
                    return Err(AppError::app_update_install_failed(tr!("task.manager.restart_pending")));
                }
            }
        }
    }

    /// Remove the startup interruption marker after the user acknowledges it.
    pub fn dismiss_interrupted_marker(&self) -> Result<(), AppError> {
        self.inner
            .marker
            .clear()
            .map_err(|error| AppError::task_internal(&tr!("interrupted.marker_clear_failed"), error))
    }

    /// Read the startup interruption report for tests and diagnostics.
    pub fn interrupted_report(&self) -> Option<crate::interrupted::InterruptedReport> {
        self.inner.marker.inspect()
    }

    /// Validate the source synchronously, then run a read-only preview task.
    /// Preview does not acquire the mutation semaphore.
    pub async fn start_preview(
        &self,
        scope: crate::scope::ScopeId,
        source: &str,
        on_event: EventSink,
    ) -> Result<TaskId, AppError> {
        self.ensure_not_shutting_down()?;
        let layout = self.scope_layout(&scope)?;
        let spec = validate_source(source)?;
        let task_id = format!("task-{}", self.inner.next_id.fetch_add(1, Ordering::SeqCst));
        let cancel = CancelToken::new();
        {
            let mut tasks = self.lock_tasks();
            self.ensure_not_shutting_down()?;
            tasks.insert(
                task_id.clone(),
                TaskEntry {
                    state: TaskState::Running,
                    scope: scope.clone(),
                    cancel: cancel.clone(),
                    cancellable: true,
                    mutation: None,
                    action: TaskAction::Preview,
                    started_at_epoch_ms: now_ms(),
                },
            );
        }

        let manager = self.clone();
        let spawned_id = task_id.clone();
        tokio::spawn(async move {
            manager
                .run_preview(spawned_id, spec, layout, cancel, on_event)
                .await;
        });
        Ok(task_id)
    }

    /// Register one install/update/uninstall task and write the interruption
    /// marker. The task entry and its mutation share one clock read.
    fn register_mutation(
        &self,
        action: TaskAction,
        kind: MutationKind,
        skills: Vec<String>,
        scope: crate::scope::ScopeId,
        lock_path: String,
    ) -> Result<RegisteredMutation, AppError> {
        let task_id = format!("task-{}", self.inner.next_id.fetch_add(1, Ordering::SeqCst));
        let cancel = CancelToken::new();
        let started_at_epoch_ms = now_ms();
        let envelope = TaskEnvelope {
            action,
            scope: scope.clone(),
            started_at: started_at_epoch_ms,
        };
        {
            let mut tasks = self.lock_tasks();
            // Check while holding the task-map lock: shutdown either observes
            // this registration or prevents it, including after planning.
            self.ensure_not_shutting_down()?;
            tasks.insert(
                task_id.clone(),
                TaskEntry {
                    state: TaskState::Running,
                    scope: scope.clone(),
                    cancel: cancel.clone(),
                    cancellable: true,
                    mutation: Some(MutationState {
                        scope,
                        lock_path,
                        kind,
                        skills,
                        started_at_epoch_ms,
                        snapshot_paths: Vec::new(),
                    }),
                    action,
                    started_at_epoch_ms,
                },
            );
        }
        self.begin_marker(&task_id);
        Ok(RegisteredMutation {
            task_id,
            cancel,
            envelope,
        })
    }

    /// Validate a mutation request synchronously, acquire the single-writer
    /// permit, and run the install task. Same-name conflicts are rejected
    /// before a task exists.
    pub async fn start_install(
        &self,
        scope: crate::scope::ScopeId,
        request: InstallRequest,
        on_event: EventSink,
    ) -> Result<TaskId, AppError> {
        self.start_install_with_preview(scope, request, None, on_event)
            .await
    }

    pub async fn start_install_with_preview(
        &self,
        scope: crate::scope::ScopeId,
        request: InstallRequest,
        preview_id: Option<String>,
        on_event: EventSink,
    ) -> Result<TaskId, AppError> {
        let planned = self
            .plan_scoped_mutation(scope, MutationKind::Install, move |paths, layout| {
                let plan = validate_request(paths, layout, &request)?;
                let retry_source = plan.retry.then_some(plan.source.as_str());
                if let Some(conflict) =
                    install::conflicts_for(paths, layout, &plan.skills, retry_source)?
                {
                    return Err(conflict);
                }
                Ok::<InstallPlan, AppError>(plan)
            })
            .await?;
        let skills = planned.plan().skills.clone();
        let planned = planned.with_command_preview(preview_id).await?;
        planned.start(skills, on_event, |layout, task_id| {
            install::InstallAction::new(
                self.inner.paths.clone(),
                layout,
                self.inner.config.install_timeout,
                task_id,
            )
        })
    }

    pub fn cancel_task(&self, task_id: &str) -> Result<CancelAck, AppError> {
        let tasks = self.lock_tasks();
        let Some(entry) = tasks.get(task_id) else {
            return Err(AppError::task_not_found());
        };
        if entry.state != TaskState::Running || !entry.cancellable {
            return Err(AppError::task_cannot_cancel());
        }
        entry.cancel.cancel();
        Ok(CancelAck {
            task_id: task_id.to_string(),
            accepted: true,
            message: Some(tr!("task.manager.cancel_requested")),
        })
    }

    /// Run a serialized native detach. The single-writer permit is acquired
    /// before layout resolution or any filesystem scan, so detach cannot
    /// interleave with an install/update/uninstall or a root change. No CLI
    /// process is ever spawned here.
    pub async fn detach_agent(
        &self,
        scope: crate::scope::ScopeId,
        skill_id: String,
        agent_id: String,
    ) -> Result<crate::detach::DetachResult, AppError> {
        self.run_scoped_native(
            scope,
            move |paths, layout| crate::detach::detach_agent(paths, layout, &skill_id, &agent_id),
            |error| AppError::agent_detach_failed(tr!("task.manager.detach_failed", error = error)),
        )
        .await
    }

    /// Serialized native attach (the inverse of detach). Takes the same
    /// single-writer permit before resolving the layout; no CLI process is
    /// spawned.
    pub async fn attach_agent(
        &self,
        scope: crate::scope::ScopeId,
        skill_id: String,
        agent_id: String,
    ) -> Result<crate::attach::AttachResult, AppError> {
        self.run_scoped_native(
            scope,
            move |paths, layout| crate::attach::attach_agent(paths, layout, &skill_id, &agent_id),
            |error| AppError::agent_attach_failed(tr!("task.manager.attach_failed", error = error)),
        )
        .await
    }

    /// Persist a user-defined extra agent. Serialized so an install never sees
    /// a half-written configuration file.
    pub async fn add_extra_agent(
        &self,
        entry: crate::agents::extras::UserExtraAgent,
    ) -> Result<crate::agents::extras::ExtraAgent, AppError> {
        self.ensure_not_shutting_down()?;
        let permit = self.try_acquire_mutation()?;
        let paths = self.inner.paths.clone();
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            crate::agents::extras::add_user_agent(&paths, &entry)
        })
        .await
        .map_err(|error| AppError::extra_agent_config(tr!("task.manager.save_extra_agent_failed", error = error)))?
    }

    /// Change or clear one user extra's project skills directory. The project
    /// guard runs before the configuration is written; live project mounts must
    /// be detached first.
    pub async fn update_extra_agent(
        &self,
        agent_id: String,
        project_skills_dir: Option<String>,
    ) -> Result<crate::agents::extras::ExtraAgent, AppError> {
        self.ensure_not_shutting_down()?;
        let permit = self.try_acquire_mutation()?;
        let paths = self.inner.paths.clone();
        let projects = std::sync::Arc::clone(&self.inner.projects);
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            let existing = crate::agents::extras::find(&paths, &agent_id)
                .ok_or_else(|| AppError::extra_agent_not_found(&agent_id))?;
            if existing.builtin {
                return Err(AppError::extra_agent_builtin(&existing.display_name));
            }
            let normalized = match project_skills_dir.as_deref() {
                Some(raw) => Some(
                    crate::agents::extras::normalize_project_skills_dir(raw)
                        .map_err(AppError::extra_agent_invalid)?,
                ),
                None => None,
            };
            crate::extra_agent_guard::ensure_project_dir_change_allowed(
                &paths,
                &projects,
                &agent_id,
                existing.project_skills_dir.as_deref(),
                normalized.as_deref(),
            )?;
            crate::agents::extras::set_project_skills_dir(&paths, &agent_id, normalized.as_deref())
        })
        .await
        .map_err(|error| AppError::extra_agent_config(tr!("task.manager.save_extra_agent_failed", error = error)))?
    }

    /// Detach every attached skill, then remove one user-defined extra agent.
    /// A failed detach aborts before the definition is removed, so leftovers
    /// never become invisible orphans.
    pub async fn remove_extra_agent(
        &self,
        agent_id: String,
    ) -> Result<crate::agents::extras::RemoveExtraAgentResult, AppError> {
        self.ensure_not_shutting_down()?;
        let permit = self.try_acquire_mutation()?;
        let paths = self.inner.paths.clone();
        let projects = std::sync::Arc::clone(&self.inner.projects);
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            crate::extra_agent_guard::remove_extra_agent(&paths, &projects, &agent_id)
        })
        .await
        .map_err(|error| AppError::extra_agent_config(tr!("task.manager.delete_extra_agent_failed", error = error)))?
    }

    /// Test-only unpinned entry. UI Update IPC always supplies a preview handle
    /// via `start_update_with_preview` (ADR-0047).
    #[cfg(test)]
    pub(crate) async fn start_update(
        &self,
        scope: crate::scope::ScopeId,
        skill_ids: Vec<String>,
        on_event: EventSink,
    ) -> Result<TaskId, AppError> {
        self.ensure_not_shutting_down()?;
        crate::tasks::install::validate_skill_names(&skill_ids)?;
        let planned = self
            .plan_scoped_mutation(scope, MutationKind::Update, move |paths, layout| {
                update_task::plan_updates(paths, layout, &skill_ids)
                    .and_then(|plan| plan.into_execution())
            })
            .await?;
        let skills = planned.plan().skill_names();
        planned.start(skills, on_event, |layout, _| {
            update_task::UpdateAction::new(
                self.inner.paths.clone(),
                layout,
                self.inner.config.install_timeout,
            )
        })
    }

    /// Start an Update consuming one confirmed preview handle issued by the
    /// Update target module (Tracking or Pinned target).
    pub async fn start_update_with_preview(
        &self,
        scope: crate::scope::ScopeId,
        skill_ids: Vec<String>,
        preview_id: String,
        on_event: EventSink,
    ) -> Result<TaskId, AppError> {
        self.start_update_internal(scope, skill_ids, preview_id, None, on_event)
            .await
            .map_err(UpdateStartFailure::into_manual_app_error)
    }

    /// One unattended update consuming one Pinned target handle prepared by
    /// `prepare_auto_update_target`.
    pub(crate) async fn start_auto_update_skill(
        &self,
        scope: crate::scope::ScopeId,
        skill_id: String,
        handle_id: String,
        authorization: crate::skill_auto_update::Authorization,
        on_event: EventSink,
    ) -> AutoUpdateStart {
        match self
            .start_update_internal(
                scope,
                vec![skill_id],
                handle_id,
                Some(authorization),
                on_event,
            )
            .await
        {
            Ok(task_id) => AutoUpdateStart::Started(task_id),
            Err(UpdateStartFailure::Expired) => {
                AutoUpdateStart::Skipped("preview_expired")
            }
            Err(UpdateStartFailure::Drift) => AutoUpdateStart::Skipped("preview_drift"),
            Err(UpdateStartFailure::App(error)) => {
                if error.code == crate::error::ErrorCode::TaskBusy {
                    AutoUpdateStart::Skipped("task_busy")
                } else {
                    // Preparation/staging failures before a registered write are
                    // spec skip reasons (`preview_failed`), not execution failures.
                    AutoUpdateStart::Skipped("preview_failed")
                }
            }
        }
    }

    async fn start_update_internal(
        &self,
        scope: crate::scope::ScopeId,
        skill_ids: Vec<String>,
        preview_id: String,
        authorization: Option<crate::skill_auto_update::Authorization>,
        on_event: EventSink,
    ) -> Result<TaskId, UpdateStartFailure> {
        self.ensure_not_shutting_down()
            .map_err(UpdateStartFailure::App)?;
        let update_targets = self.inner.update_targets.clone();
        let prepared = update_targets
            .prepare_start(&scope, &skill_ids, &preview_id)
            .await
            .map_err(UpdateStartFailure::from_prep)?;
        let planned = self
            .plan_scoped_mutation(scope, MutationKind::Update, move |paths, layout| {
                Ok(update_targets.bind(prepared, paths, layout))
            })
            .await
            .map_err(UpdateStartFailure::App)?;
        let bound = match planned.plan() {
            Ok(bound) => bound.clone(),
            Err(failure) => return Err(UpdateStartFailure::from_bind(failure.clone())),
        };
        let expected = bound.expected_commands.clone();
        let skills = bound.plan.skill_names();
        let planned = planned
            .map_plan(move |_| bound.plan)
            .with_update_target_commands(&expected)
            .await
            .map_err(|error| {
                if error.code == crate::error::ErrorCode::CliCommandChanged {
                    UpdateStartFailure::Drift
                } else {
                    UpdateStartFailure::App(error)
                }
            })?;
        let result = planned.start(skills, on_event, |layout, _| {
            let mut action = update_task::UpdateAction::new(
                self.inner.paths.clone(),
                layout,
                self.inner.config.install_timeout,
            );
            action.auto_update = authorization;
            action
        });
        self.inner
            .update_targets
            .registered(Some(&preview_id), result)
            .map_err(UpdateStartFailure::App)
    }

    /// One-shot preparation of one Pinned update target for Skill auto-update.
    pub(crate) async fn prepare_auto_update_target(
        &self,
        scope: crate::scope::ScopeId,
        skill_id: String,
    ) -> Result<
        Result<update_task::AutoTargetReady, update_task::AutoTargetSkip>,
        AppError,
    > {
        let layout = self.scope_layout(&scope)?;
        Ok(self
            .inner
            .update_targets
            .prepare_auto_update(layout, &skill_id)
            .await)
    }

    /// Read-only preparation of the target content for one update candidate.
    pub async fn preview_update_changes(
        &self,
        scope: crate::scope::ScopeId,
        skill_id: String,
        command_preview_id: String,
    ) -> Result<update_task::UpdateChangePreview, AppError> {
        let layout = self.scope_layout(&scope)?;
        self.inner
            .update_targets
            .preview_changes(layout, &skill_id, &command_preview_id)
            .await
    }

    /// Validate an uninstall target synchronously, acquire the single-writer
    /// permit, and run the destructive task. Managed and copy-only skills are
    /// allowed; unmanaged skills and copy attachments referenced by another
    /// agent's symlink are rejected before a task exists.
    pub async fn start_uninstall(
        &self,
        scope: crate::scope::ScopeId,
        skill_id: String,
        on_event: EventSink,
    ) -> Result<TaskId, AppError> {
        self.start_uninstall_with_preview(scope, skill_id, None, on_event)
            .await
    }

    pub async fn start_uninstall_with_preview(
        &self,
        scope: crate::scope::ScopeId,
        skill_id: String,
        preview_id: Option<String>,
        on_event: EventSink,
    ) -> Result<TaskId, AppError> {
        let planned = self
            .plan_scoped_mutation(scope, MutationKind::Uninstall, move |paths, layout| {
                uninstall_task::plan_uninstall(paths, layout, &skill_id)
            })
            .await?;
        let skills = vec![planned.plan().name.clone()];
        let planned = planned.with_command_preview(preview_id).await?;
        planned.start(skills, on_event, |layout, _| {
            uninstall_task::UninstallAction::new(
                self.inner.paths.clone(),
                layout,
                self.inner.config.install_timeout,
            )
        })
    }

    /// Toggle cancellation acceptance for update tasks. Updates accept a
    /// cancel request between skills only, never while one skill is being
    /// backed up, written, or verified.
    fn set_task_cancellable(&self, task_id: &str, cancellable: bool) {
        let mut tasks = self.lock_tasks();
        if let Some(entry) = tasks.get_mut(task_id) {
            entry.cancellable = cancellable;
        }
    }

    /// Narrow session handle: the session never touches the task map or the
    /// marker directly.
    fn session_context(
        &self,
        task: &RegisteredMutation,
        sink: EventSink,
    ) -> session::SessionContext {
        let snapshot_manager = self.clone();
        let snapshot_task = task.task_id.clone();
        let record_snapshot = Arc::new(move |path: &Path| {
            snapshot_manager.record_snapshot(&snapshot_task, path);
        });
        let cancellable_manager = self.clone();
        let cancellable_task = task.task_id.clone();
        let set_cancellable = Arc::new(move |value: bool| {
            cancellable_manager.set_task_cancellable(&cancellable_task, value);
        });
        session::SessionContext {
            task_id: task.task_id.clone(),
            sink,
            cancel: task.cancel.clone(),
            envelope: task.envelope.clone(),
            runtime: Arc::clone(&self.inner.runtime),
            executor: Arc::clone(&self.inner.executor),
            record_snapshot,
            set_cancellable,
            expected_commands: None,
        }
    }

    /// Envelope of a registered task. Preview tasks finish only after
    /// registration, so the entry must exist.
    fn task_envelope(&self, task_id: &str) -> TaskEnvelope {
        let tasks = self.lock_tasks();
        let entry = tasks
            .get(task_id)
            .expect("preview task is registered before its result");
        TaskEnvelope {
            action: entry.action,
            scope: entry.scope.clone(),
            started_at: entry.started_at_epoch_ms,
        }
    }

    fn preview_result(
        &self,
        task_id: &str,
        warnings: Vec<AppError>,
        preview: PreviewSummary,
    ) -> TaskResult {
        let envelope = self.task_envelope(task_id);
        TaskResult {
            action: envelope.action,
            scope: envelope.scope,
            overall: TaskOverall::Success,
            skills: Vec::new(),
            warnings,
            backup_path: None,
            log_path: None,
            started_at: envelope.started_at,
            finished_at_epoch_ms: now_ms(),
            preview: Some(preview),
            batch: None,
        }
    }

    async fn run_preview(
        &self,
        task_id: TaskId,
        source: SourceSpec,
        layout: crate::scope_layout::ScopeLayout,
        cancel: CancelToken,
        sink: EventSink,
    ) {
        emit(
            &sink,
            TaskEvent::progress(&task_id, TaskPhase::Preparing, tr!("task.manager.preview_preparing"), 0, 1),
        );
        if cancel.is_cancelled() {
            self.finish(&task_id, &sink, FinishOutcome::Cancelled);
            return;
        }

        emit(
            &sink,
            TaskEvent::progress(
                &task_id,
                TaskPhase::Cloning,
                tr!("task.manager.preview_cloning"),
                0,
                1,
            ),
        );
        let (output, parsed) = match super::preview::source_preview(
            self.inner.runtime.as_ref(),
            self.inner.executor.as_ref(),
            &self.inner.paths,
            &layout,
            &source.normalized,
            self.inner.config.preview_timeout,
            cancel.clone(),
            Some(crate::cli::commands::CliCommandContext::task(
                &task_id,
                layout.scope.clone(),
            )),
        )
        .await
        {
            Ok(result) => result,
            Err(_) if cancel.is_cancelled() => {
                self.finish(&task_id, &sink, FinishOutcome::Cancelled);
                return;
            }
            Err(error) => {
                self.finish(&task_id, &sink, FinishOutcome::Failed(error));
                return;
            }
        };

        match parsed {
            PreviewParseOutcome::Skills(skills) => {
                let total = skills.len().max(1) as u32;
                emit(
                    &sink,
                    TaskEvent::progress(
                        &task_id,
                        TaskPhase::Verifying,
                        tr!("task.manager.preview_parsing"),
                        0,
                        total,
                    ),
                );
                let conflicts = self.lookup_conflicts(&layout, &skills).await;
                let preview_skills: Vec<PreviewSkill> = skills
                    .iter()
                    .map(|skill| PreviewSkill {
                        name: skill.name.clone(),
                        description: skill.description.clone(),
                        group: skill.group.clone(),
                        conflict: conflicts.get(&skill.name).cloned(),
                    })
                    .collect();
                let count = preview_skills.len() as u32;
                let result = self.preview_result(
                    &task_id,
                    Vec::new(),
                    PreviewSummary {
                        source: source.normalized.clone(),
                        skills: preview_skills,
                        raw_output: None,
                        parse_failed: false,
                        no_skills: false,
                    },
                );
                self.finish(
                    &task_id,
                    &sink,
                    FinishOutcome::Completed(result, tr!("task.manager.preview_completed", count = count)),
                );
            }
            PreviewParseOutcome::NoSkills => {
                emit(
                    &sink,
                    TaskEvent::progress(&task_id, TaskPhase::Verifying, tr!("task.manager.preview_confirming"), 0, 1),
                );
                let result = self.preview_result(
                    &task_id,
                    Vec::new(),
                    PreviewSummary {
                        source: source.normalized.clone(),
                        skills: Vec::new(),
                        raw_output: None,
                        parse_failed: false,
                        no_skills: true,
                    },
                );
                self.finish(
                    &task_id,
                    &sink,
                    FinishOutcome::Completed(
                        result,
                        tr!("task.manager.no_installable_skill"),
                    ),
                );
            }
            PreviewParseOutcome::Failed { raw } => {
                if output.success() {
                    emit(
                        &sink,
                        TaskEvent::progress(
                            &task_id,
                            TaskPhase::Verifying,
                            tr!("task.manager.preview_unparsed_keep"),
                            0,
                            1,
                        ),
                    );
                    let warning = AppError::source_preview_failed(
                        tr!("task.manager.preview_unparsed_manual"),
                    );
                    let result = self.preview_result(
                        &task_id,
                        vec![warning],
                        PreviewSummary {
                            source: source.normalized.clone(),
                            skills: Vec::new(),
                            raw_output: Some(raw),
                            parse_failed: true,
                            no_skills: false,
                        },
                    );
                    self.finish(
                        &task_id,
                        &sink,
                        FinishOutcome::Completed(
                            result,
                            tr!("task.manager.preview_unparsed_raw"),
                        ),
                    );
                } else {
                    self.finish(
                        &task_id,
                        &sink,
                        FinishOutcome::Failed(
                            cli::classify_add_failure(&output.stdout, &output.stderr)
                                .to_app_error(CliAction::Preview),
                        ),
                    );
                }
            }
        }
    }

    async fn lookup_conflicts(
        &self,
        layout: &crate::scope_layout::ScopeLayout,
        skills: &[ParsedSkill],
    ) -> HashMap<String, ConflictInfo> {
        let names: Vec<String> = skills.iter().map(|skill| skill.name.clone()).collect();
        if names.is_empty() {
            return HashMap::new();
        }
        let provider = Arc::clone(&self.inner.conflicts);
        let layout = layout.clone();
        tokio::task::spawn_blocking(move || provider.lookup(&layout, &names))
            .await
            .unwrap_or_default()
    }

    fn finish(&self, task_id: &str, sink: &EventSink, outcome: FinishOutcome) {
        let (cancel_requested, clear_marker, action, scope, started_at, snapshots) = {
            let mut tasks = self.lock_tasks();
            let Some(entry) = tasks.get_mut(task_id) else {
                return;
            };
            if entry.state != TaskState::Running {
                return;
            }
            entry.state = TaskState::Finishing;
            (
                entry.cancel.is_cancelled(),
                // A confirmed application exit keeps the marker so the next
                // launch can warn and point at the retained snapshots.
                entry.mutation.is_some() && !self.inner.shutting_down.load(Ordering::SeqCst),
                entry.action,
                entry.scope.clone(),
                entry.started_at_epoch_ms,
                entry
                    .mutation
                    .as_ref()
                    .map(|m| m.snapshot_paths.clone())
                    .unwrap_or_default(),
            )
        };
        if clear_marker {
            // The task is already settled; a marker that cannot be removed
            // only re-warns next launch. The dismiss path reports the failure.
            let _ = self.inner.marker.clear();
        }
        let outcome = if cancel_requested {
            match outcome {
                // A cancellation that races with the final event keeps the
                // per-skill results instead of discarding what already ran.
                FinishOutcome::Completed(mut result, _)
                    if !result.skills.is_empty() || result.batch.is_some() =>
                {
                    result.overall = TaskOverall::Cancelled;
                    FinishOutcome::Completed(result, tr!("task.manager.operation_cancelled"))
                }
                _ => FinishOutcome::Cancelled,
            }
        } else {
            outcome
        };
        let event = match outcome {
            FinishOutcome::Completed(mut result, message) => {
                if clear_marker {
                    crate::app_data::finish_successful_backups(
                        &self.inner.paths,
                        &mut result,
                        &snapshots,
                    );
                }
                debug_assert_eq!(result.action, action);
                debug_assert_eq!(result.scope, scope);
                debug_assert_eq!(result.started_at, started_at);
                let phase = if result.overall == TaskOverall::Cancelled {
                    TaskPhase::Cancelled
                } else {
                    TaskPhase::Completed
                };
                let error =
                    (result.overall == TaskOverall::Cancelled).then(AppError::task_cancelled);
                let batch_progress = result.batch.as_ref().map(|batch| {
                    let total = batch.rows.iter().filter(|r| r.target.eligible).count() as u32;
                    let completed = batch
                        .rows
                        .iter()
                        .filter(|r| {
                            r.target.eligible && r.status != super::batch::BatchStatus::NotExecuted
                        })
                        .count() as u32;
                    (completed, total)
                });
                let total = result
                    .preview
                    .as_ref()
                    .map(|preview| preview.skills.len().max(1) as u32)
                    .or_else(|| (!result.skills.is_empty()).then_some(result.skills.len() as u32))
                    .unwrap_or(1);
                TaskEvent::finished(
                    task_id,
                    phase,
                    message,
                    batch_progress.map_or(total, |p| p.0),
                    batch_progress.map_or(total, |p| p.1),
                    result,
                    error,
                )
            }
            FinishOutcome::Failed(error) => TaskEvent::finished(
                task_id,
                TaskPhase::Failed,
                error.message.clone(),
                0,
                1,
                TaskResult {
                    action,
                    scope: scope.clone(),
                    overall: TaskOverall::Failed,
                    skills: Vec::new(),
                    warnings: Vec::new(),
                    backup_path: None,
                    log_path: None,
                    started_at,
                    finished_at_epoch_ms: now_ms(),
                    preview: None,
                    batch: None,
                },
                Some(error),
            ),
            FinishOutcome::Cancelled => TaskEvent::finished(
                task_id,
                TaskPhase::Cancelled,
                tr!("task.manager.task_cancelled"),
                0,
                1,
                TaskResult {
                    action,
                    scope,
                    overall: TaskOverall::Cancelled,
                    skills: Vec::new(),
                    warnings: Vec::new(),
                    backup_path: None,
                    log_path: None,
                    started_at,
                    finished_at_epoch_ms: now_ms(),
                    preview: None,
                    batch: None,
                },
                Some(AppError::task_cancelled()),
            ),
        };
        emit(sink, event);
        // Only now may shutdown stop waiting: the retention sweep and the final
        // event are complete.
        {
            let mut tasks = self.lock_tasks();
            if let Some(entry) = tasks.get_mut(task_id) {
                entry.state = TaskState::Finished;
            }
        }
        self.inner.finished_notify.notify_waiters();
    }

    fn lock_tasks(&self) -> std::sync::MutexGuard<'_, HashMap<TaskId, TaskEntry>> {
        self.inner
            .tasks
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

fn emit(sink: &EventSink, event: TaskEvent) {
    sink(event);
}

impl Clone for TaskManager {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

#[cfg(test)]
mod tests {
    mod marketplace;
    mod scoped_cli;
    mod update_changes;

    use super::*;
    use crate::baseline::BaselineStore;
    use crate::cli::CliRuntime;
    use crate::error::ErrorCode;
    use crate::process::fake::{ScriptedExecutor, ScriptedResponse};
    use crate::process::{CommandSpec, ExecOutput};
    use crate::projects::ProjectRegistry;
    use crate::tasks::conflicts::ConflictProvider;
    use std::collections::BTreeMap;
    use std::fs;
    use std::path::PathBuf;
    use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};

    const SINGLE_CI: &str = include_str!("../../tests/fixtures/cli/single-skill-ci.txt");
    const NO_SKILLS: &str = include_str!("../../tests/fixtures/cli/no-skills.txt");
    const NETWORK: &str = include_str!("../../tests/fixtures/cli/network-failure.txt");

    struct FakeRuntime {
        result: Result<CliRuntime, AppError>,
    }

    impl FakeRuntime {
        fn ok() -> Self {
            Self {
                result: Ok(CliRuntime {
                    npx_path: PathBuf::from("/node/bin/npx"),
                    node_dir: PathBuf::from("/node/bin"),
                    git_dir: Some(PathBuf::from("/usr/bin")),
                    cwd: PathBuf::from("/tmp/skills-box-cwd"),
                    home: PathBuf::from("/tmp/skills-box-home"),
                    env: BTreeMap::from([
                        ("CI".to_string(), "true".to_string()),
                        ("DISABLE_TELEMETRY".to_string(), "1".to_string()),
                    ]),
                    pinned_version: "latest".to_string(),
                }),
            }
        }

        fn err(error: AppError) -> Self {
            Self { result: Err(error) }
        }
    }

    #[async_trait::async_trait]
    impl CliRuntimeProvider for FakeRuntime {
        async fn cli_runtime(&self) -> Result<CliRuntime, AppError> {
            self.result.clone()
        }
    }

    struct HangingRuntime;

    #[async_trait::async_trait]
    impl CliRuntimeProvider for HangingRuntime {
        async fn cli_runtime(&self) -> Result<CliRuntime, AppError> {
            std::future::pending().await
        }
    }

    #[derive(Default)]
    struct FakeConflicts {
        map: HashMap<String, ConflictInfo>,
    }

    impl ConflictProvider for FakeConflicts {
        fn lookup(
            &self,
            _layout: &crate::scope_layout::ScopeLayout,
            names: &[String],
        ) -> HashMap<String, ConflictInfo> {
            self.map
                .iter()
                .filter(|(name, _)| names.contains(name))
                .map(|(name, info)| (name.clone(), info.clone()))
                .collect()
        }
    }

    fn sink() -> (EventSink, UnboundedReceiver<TaskEvent>) {
        let (sender, receiver) = unbounded_channel();
        let sink: EventSink = Arc::new(move |event| {
            let _ = sender.send(event);
        });
        (sink, receiver)
    }

    fn manager(
        executor: ScriptedExecutor,
        conflicts: HashMap<String, ConflictInfo>,
        preview_timeout: Duration,
    ) -> (TaskManager, Arc<ScriptedExecutor>) {
        manager_with_runtime(executor, conflicts, preview_timeout, FakeRuntime::ok())
    }

    fn manager_with_runtime(
        executor: ScriptedExecutor,
        conflicts: HashMap<String, ConflictInfo>,
        preview_timeout: Duration,
        runtime: FakeRuntime,
    ) -> (TaskManager, Arc<ScriptedExecutor>) {
        let executor = Arc::new(executor);
        let manager = TaskManager::new(
            Arc::new(runtime),
            executor.clone(),
            Arc::new(FakeConflicts { map: conflicts }),
            AppPaths::new("/tmp/skills-box-test-home", "/tmp/skills-box-test-data"),
            TaskManagerConfig {
                preview_timeout,
                install_timeout: INSTALL_TIMEOUT,
            },
        );
        (manager, executor)
    }

    async fn final_event(receiver: &mut UnboundedReceiver<TaskEvent>) -> TaskEvent {
        loop {
            let event = receiver.recv().await.expect("final event");
            if event.phase.is_final() {
                return event;
            }
        }
    }

    #[test]
    fn task_event_json_matches_the_frontend_contract() {
        let event = TaskEvent::progress("task-7", TaskPhase::Cloning, "正在克隆", 0, 3);
        let value = serde_json::to_value(&event).unwrap();
        assert_eq!(value["taskId"], "task-7");
        assert_eq!(value["phase"], "cloning");
        assert_eq!(value["message"], "正在克隆");
        assert_eq!(value["completed"], 0);
        assert_eq!(value["total"], 3);
        assert!(value.get("result").is_none());
        assert!(value.get("error").is_none());
    }

    #[tokio::test]
    async fn preview_success_streams_phases_progress_and_conflicts() {
        let (manager, executor) = manager(
            ScriptedExecutor::new().expect(
                "npx",
                &["skills@latest", "add", "owner/repo", "-l", "-g"],
                ScriptedResponse::ok(SINGLE_CI),
            ),
            HashMap::from([(
                "find-skills".to_string(),
                ConflictInfo {
                    management: crate::inventory::ManagementState::Managed,
                    source: Some("acme/skills".to_string()),
                    retryable: true,
                },
            )]),
            Duration::from_secs(60),
        );
        let (sink, mut receiver) = sink();
        let task_id = manager
            .start_preview(
                crate::scope::ScopeId::global(),
                "https://github.com/owner/repo",
                sink,
            )
            .await
            .unwrap();
        assert!(task_id.starts_with("task-"));

        let mut phases = Vec::new();
        let final_event = loop {
            let event = receiver.recv().await.unwrap();
            phases.push(event.phase);
            if event.phase.is_final() {
                break event;
            }
        };
        assert_eq!(
            phases,
            vec![
                TaskPhase::Preparing,
                TaskPhase::Cloning,
                TaskPhase::Verifying,
                TaskPhase::Completed
            ]
        );
        assert_eq!(final_event.completed, Some(1));
        assert_eq!(final_event.total, Some(1));
        let result = final_event.result.unwrap();
        assert_eq!(result.action, TaskAction::Preview);
        assert_eq!(result.scope, crate::scope::ScopeId::Global);
        assert!(result.started_at > 0);
        assert_eq!(result.overall, TaskOverall::Success);
        let preview = result.preview.unwrap();
        assert_eq!(preview.source, "owner/repo");
        assert_eq!(preview.skills.len(), 1);
        assert_eq!(preview.skills[0].name, "find-skills");
        assert_eq!(
            preview.skills[0]
                .conflict
                .as_ref()
                .unwrap()
                .source
                .as_deref(),
            Some("acme/skills")
        );

        let calls = executor.calls();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].program, PathBuf::from("/node/bin/npx"));
        assert_eq!(
            calls[0].args,
            vec!["-y", "skills@latest", "add", "owner/repo", "-l", "-g"]
        );
        assert_eq!(calls[0].timeout, Duration::from_secs(60));
        assert_eq!(calls[0].env["CI"], "true");
    }

    #[tokio::test]
    async fn unparseable_output_falls_back_to_raw_text() {
        let (manager, _) = manager(
            ScriptedExecutor::new().expect_any(ScriptedResponse::ok("garbage output")),
            HashMap::new(),
            Duration::from_secs(60),
        );
        let (sink, mut receiver) = sink();
        manager
            .start_preview(crate::scope::ScopeId::global(), "owner/repo", sink)
            .await
            .unwrap();
        let event = final_event(&mut receiver).await;

        assert_eq!(event.phase, TaskPhase::Completed);
        let result = event.result.unwrap();
        assert_eq!(result.overall, TaskOverall::Success);
        assert_eq!(result.warnings[0].code, ErrorCode::SourcePreviewFailed);
        let preview = result.preview.unwrap();
        assert!(preview.parse_failed);
        assert!(preview.raw_output.unwrap().contains("garbage output"));
    }

    #[tokio::test]
    async fn no_skills_is_a_completed_empty_state() {
        let (manager, _) = manager(
            ScriptedExecutor::new().expect_any(ScriptedResponse::Output {
                code: 1,
                stdout: NO_SKILLS.to_string(),
                stderr: String::new(),
            }),
            HashMap::new(),
            Duration::from_secs(60),
        );
        let (sink, mut receiver) = sink();
        manager
            .start_preview(crate::scope::ScopeId::global(), "owner/repo", sink)
            .await
            .unwrap();
        let event = final_event(&mut receiver).await;

        assert_eq!(event.phase, TaskPhase::Completed);
        let preview = event.result.unwrap().preview.unwrap();
        assert!(preview.no_skills);
        assert!(preview.skills.is_empty());
    }

    #[tokio::test]
    async fn network_failure_maps_to_network_error() {
        let (manager, _) = manager(
            ScriptedExecutor::new().expect_any(ScriptedResponse::Output {
                code: 1,
                stdout: NETWORK.to_string(),
                stderr: String::new(),
            }),
            HashMap::new(),
            Duration::from_secs(60),
        );
        let (sink, mut receiver) = sink();
        manager
            .start_preview(crate::scope::ScopeId::global(), "owner/repo", sink)
            .await
            .unwrap();
        let event = final_event(&mut receiver).await;

        assert_eq!(event.phase, TaskPhase::Failed);
        let error = event.error.unwrap();
        assert_eq!(error.code, ErrorCode::NetworkFetchFailed);
        assert!(error.retryable);
        assert!(error.message.contains("网络"));
    }

    #[tokio::test]
    async fn preview_timeout_fails_the_task() {
        let (manager, _) = manager(
            ScriptedExecutor::new().expect_any(ScriptedResponse::hang()),
            HashMap::new(),
            Duration::from_millis(30),
        );
        let (sink, mut receiver) = sink();
        manager
            .start_preview(crate::scope::ScopeId::global(), "owner/repo", sink)
            .await
            .unwrap();
        let event = tokio::time::timeout(Duration::from_secs(2), final_event(&mut receiver))
            .await
            .expect("timeout should finish the task");

        assert_eq!(event.phase, TaskPhase::Failed);
        assert_eq!(event.error.unwrap().code, ErrorCode::CliTimeout);
    }

    #[tokio::test]
    async fn preview_spawn_failure_maps_to_cli_spawn_failed() {
        let (manager, _) = manager(
            ScriptedExecutor::new().expect_any(ScriptedResponse::spawn_error("npx not found")),
            HashMap::new(),
            Duration::from_secs(60),
        );
        let (sink, mut receiver) = sink();
        manager
            .start_preview(crate::scope::ScopeId::global(), "owner/repo", sink)
            .await
            .unwrap();
        let event = tokio::time::timeout(Duration::from_secs(2), final_event(&mut receiver))
            .await
            .expect("spawn failure should finish the task");

        assert_eq!(event.phase, TaskPhase::Failed);
        assert_eq!(event.error.unwrap().code, ErrorCode::CliSpawnFailed);
    }

    #[tokio::test]
    async fn preview_can_be_cancelled_while_running() {
        let (manager, executor) = manager(
            ScriptedExecutor::new().expect_any(ScriptedResponse::hang()),
            HashMap::new(),
            Duration::from_secs(60),
        );
        let (sink, mut receiver) = sink();
        let task_id = manager
            .start_preview(crate::scope::ScopeId::global(), "owner/repo", sink)
            .await
            .unwrap();

        loop {
            let event = receiver.recv().await.unwrap();
            if event.phase == TaskPhase::Cloning {
                break;
            }
        }
        let ack = manager.cancel_task(&task_id).unwrap();
        assert!(ack.accepted);
        assert_eq!(ack.task_id, task_id);

        let event = tokio::time::timeout(Duration::from_secs(2), final_event(&mut receiver))
            .await
            .expect("cancellation should finish the task");
        assert_eq!(event.phase, TaskPhase::Cancelled);
        assert_eq!(event.result.unwrap().overall, TaskOverall::Cancelled);
        assert_eq!(executor.call_count(), 1);
    }

    #[tokio::test]
    async fn preview_can_be_cancelled_while_preparing_the_environment() {
        let manager = TaskManager::new(
            Arc::new(HangingRuntime),
            Arc::new(ScriptedExecutor::new()),
            Arc::new(FakeConflicts::default()),
            AppPaths::new("/tmp/skills-box-test-home", "/tmp/skills-box-test-data"),
            TaskManagerConfig {
                preview_timeout: Duration::from_secs(60),
                install_timeout: INSTALL_TIMEOUT,
            },
        );
        let (sink, mut receiver) = sink();
        let task_id = manager
            .start_preview(crate::scope::ScopeId::global(), "owner/repo", sink)
            .await
            .unwrap();
        let event = receiver.recv().await.unwrap();
        assert_eq!(event.phase, TaskPhase::Preparing);

        manager.cancel_task(&task_id).unwrap();
        let event = tokio::time::timeout(Duration::from_secs(2), final_event(&mut receiver))
            .await
            .expect("cancellation during environment preparation should finish");
        assert_eq!(event.phase, TaskPhase::Cancelled);
    }

    #[tokio::test]
    async fn cancel_after_completion_is_rejected() {
        let (manager, _) = manager(
            ScriptedExecutor::new().expect_any(ScriptedResponse::ok(SINGLE_CI)),
            HashMap::new(),
            Duration::from_secs(60),
        );
        let (sink, mut receiver) = sink();
        let task_id = manager
            .start_preview(crate::scope::ScopeId::global(), "owner/repo", sink)
            .await
            .unwrap();
        let event = final_event(&mut receiver).await;
        assert_eq!(event.phase, TaskPhase::Completed);

        let error = manager.cancel_task(&task_id).unwrap_err();
        assert_eq!(error.code, ErrorCode::TaskCannotCancel);
        let missing = manager.cancel_task("task-does-not-exist").unwrap_err();
        assert_eq!(missing.code, ErrorCode::TaskNotFound);
    }

    #[tokio::test]
    async fn mutation_slot_is_single_writer_and_preview_does_not_take_it() {
        let (manager, _) = manager(
            ScriptedExecutor::new().expect_any(ScriptedResponse::ok(SINGLE_CI)),
            HashMap::new(),
            Duration::from_secs(60),
        );
        let permit = manager.try_acquire_mutation().unwrap();
        let busy = manager.try_acquire_mutation().unwrap_err();
        assert_eq!(busy.code, ErrorCode::TaskBusy);

        let (sink, mut receiver) = sink();
        manager
            .start_preview(crate::scope::ScopeId::global(), "owner/repo", sink)
            .await
            .unwrap();
        let event = tokio::time::timeout(Duration::from_secs(2), final_event(&mut receiver))
            .await
            .expect("preview must not wait for the write lock");
        assert_eq!(event.phase, TaskPhase::Completed);

        drop(permit);
        assert!(manager.try_acquire_mutation().is_ok());
    }

    #[tokio::test]
    async fn registry_change_guard_shares_the_write_slot() {
        let (manager, _) = manager(
            ScriptedExecutor::new().expect_any(ScriptedResponse::ok(SINGLE_CI)),
            HashMap::new(),
            Duration::from_secs(60),
        );
        let permit = manager.try_acquire_mutation().unwrap();
        let busy = manager.begin_registry_change().unwrap_err();
        assert_eq!(busy.code, ErrorCode::TaskBusy);
        assert!(
            busy.detail.unwrap().contains("写入操作"),
            "native actions never register, so the generic fallback is used"
        );
        drop(permit);

        let guard = manager.begin_registry_change().unwrap();
        drop(guard);
    }

    #[tokio::test]
    async fn invalid_source_is_rejected_before_spawning() {
        let (manager, executor) = manager(
            ScriptedExecutor::new(),
            HashMap::new(),
            Duration::from_secs(60),
        );
        let (sink, mut receiver) = sink();
        let error = manager
            .start_preview(crate::scope::ScopeId::global(), "owner/repo/sub", sink)
            .await
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::SourceUnsupportedSubdir);
        assert_eq!(executor.call_count(), 0);
        assert!(receiver.try_recv().is_err(), "no task should be created");
    }

    #[tokio::test]
    async fn runtime_error_fails_the_task_without_spawning() {
        let (manager, executor) = manager_with_runtime(
            ScriptedExecutor::new(),
            HashMap::new(),
            Duration::from_secs(60),
            FakeRuntime::err(AppError::env_node_missing("no node")),
        );
        let (sink, mut receiver) = sink();
        manager
            .start_preview(crate::scope::ScopeId::global(), "owner/repo", sink)
            .await
            .unwrap();
        let event = final_event(&mut receiver).await;

        assert_eq!(event.phase, TaskPhase::Failed);
        assert_eq!(event.error.unwrap().code, ErrorCode::EnvNodeMissing);
        assert_eq!(executor.call_count(), 0);
    }

    // ------------------------------------------------------------------
    // Install execution
    // ------------------------------------------------------------------

    const INSTALL_SUCCESS: &str = include_str!("../../tests/fixtures/cli/install-success.txt");
    const INSTALL_PARTIAL: &str = include_str!("../../tests/fixtures/cli/install-partial.txt");
    const INSTALL_COPY: &str = include_str!("../../tests/fixtures/cli/install-copy.txt");
    const INSTALL_FATAL_CLONE: &str =
        include_str!("../../tests/fixtures/cli/install-fatal-clone.txt");

    struct InstallResponse {
        code: i32,
        stdout: String,
        stderr: String,
        delay: Duration,
        post: Option<Box<dyn FnOnce() + Send>>,
    }

    impl InstallResponse {
        fn success(stdout: &str, post: impl FnOnce() + Send + 'static) -> Self {
            Self {
                code: 0,
                stdout: stdout.to_string(),
                stderr: String::new(),
                delay: Duration::ZERO,
                post: Some(Box::new(post)),
            }
        }

        fn output(code: i32, stdout: &str, stderr: &str) -> Self {
            Self {
                code,
                stdout: stdout.to_string(),
                stderr: stderr.to_string(),
                delay: Duration::ZERO,
                post: None,
            }
        }

        fn delayed(mut self, delay: Duration) -> Self {
            self.delay = delay;
            self
        }
    }

    struct InstallExecutor {
        response: Mutex<Option<InstallResponse>>,
        calls: Mutex<Vec<CommandSpec>>,
    }

    impl InstallExecutor {
        fn new(response: InstallResponse) -> Self {
            Self {
                response: Mutex::new(Some(response)),
                calls: Mutex::new(Vec::new()),
            }
        }

        fn calls(&self) -> Vec<CommandSpec> {
            self.calls.lock().expect("calls mutex").clone()
        }

        fn call_count(&self) -> usize {
            self.calls.lock().expect("calls mutex").len()
        }
    }

    #[async_trait::async_trait]
    impl ProcessExecutor for InstallExecutor {
        async fn run(
            &self,
            spec: CommandSpec,
            _cancel: CancelToken,
        ) -> Result<ExecOutput, ExecError> {
            self.calls.lock().expect("calls mutex").push(spec);
            let response = self
                .response
                .lock()
                .expect("response mutex")
                .take()
                .expect("one scripted install response");
            if !response.delay.is_zero() {
                tokio::time::sleep(response.delay).await;
            }
            if let Some(post) = response.post {
                post();
            }
            Ok(ExecOutput {
                code: Some(response.code),
                signal: None,
                stdout: response.stdout,
                stderr: response.stderr,
                duration: Duration::ZERO,
            })
        }
    }

    struct InstallFixture {
        _tmp: tempfile::TempDir,
        home: PathBuf,
        paths: AppPaths,
        executor: Arc<InstallExecutor>,
        manager: TaskManager,
    }

    fn install_fixture(response: InstallResponse) -> InstallFixture {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(home.join(".qoder")).unwrap();
        let paths = AppPaths::new(&home, tmp.path().join("app-data"));
        paths.ensure_dirs().unwrap();
        let executor = Arc::new(InstallExecutor::new(response));
        let manager = TaskManager::new(
            Arc::new(FakeRuntime::ok()),
            executor.clone(),
            Arc::new(FakeConflicts::default()),
            paths.clone(),
            TaskManagerConfig {
                preview_timeout: Duration::from_secs(60),
                install_timeout: Duration::from_secs(5),
            },
        );
        InstallFixture {
            _tmp: tmp,
            home,
            paths,
            executor,
            manager,
        }
    }

    fn install_request(skills: &[&str], agents: &[&str]) -> InstallRequest {
        InstallRequest {
            source: "vercel-labs/skills".to_string(),
            skills: skills.iter().map(|value| value.to_string()).collect(),
            agents: agents.iter().map(|value| value.to_string()).collect(),
            retry: false,
        }
    }

    fn lock_json(names: &[String]) -> String {
        let mut skills = serde_json::Map::new();
        for name in names {
            skills.insert(
                name.clone(),
                serde_json::json!({
                    "source": "vercel-labs/skills",
                    "sourceType": "github",
                    "sourceUrl": "https://github.com/vercel-labs/skills.git",
                    "skillPath": format!("skills/{name}/SKILL.md"),
                    "skillFolderHash": "0123456789abcdef0123456789abcdef01234567",
                    "installedAt": "2026-01-01T00:00:00.000Z",
                    "updatedAt": "2026-01-01T00:00:00.000Z"
                }),
            );
        }
        serde_json::json!({ "version": 3, "skills": skills }).to_string()
    }

    fn write_pre_lock(paths: &AppPaths, names: &[&str]) {
        let names: Vec<String> = names.iter().map(|value| value.to_string()).collect();
        fs::create_dir_all(paths.agents_root()).unwrap();
        fs::write(paths.lock_path(), lock_json(&names)).unwrap();
    }

    struct PostSkill {
        name: &'static str,
        canonical: bool,
        agent_dir: Option<&'static str>,
        copy: bool,
        lock: bool,
    }

    impl PostSkill {
        fn installed(name: &'static str, agent_dir: &'static str) -> Self {
            Self {
                name,
                canonical: true,
                agent_dir: Some(agent_dir),
                copy: false,
                lock: true,
            }
        }

        fn copy(name: &'static str, agent_dir: &'static str) -> Self {
            Self {
                copy: true,
                ..Self::installed(name, agent_dir)
            }
        }

        fn lock_only(name: &'static str) -> Self {
            Self {
                name,
                canonical: false,
                agent_dir: None,
                copy: false,
                lock: true,
            }
        }
    }

    fn post_state(home: PathBuf, skills: Vec<PostSkill>) -> impl FnOnce() + Send + 'static {
        move || {
            let agents_root = home.join(".agents");
            let canonical_root = agents_root.join("skills");
            let mut lock_names = Vec::new();
            for skill in &skills {
                if skill.canonical {
                    let canonical = canonical_root.join(skill.name);
                    fs::create_dir_all(&canonical).unwrap();
                    fs::write(canonical.join("SKILL.md"), format!("# {}\n", skill.name)).unwrap();
                }
                if let Some(relative) = skill.agent_dir {
                    let agent_dir = home.join(relative);
                    fs::create_dir_all(&agent_dir).unwrap();
                    let attachment = agent_dir.join(skill.name);
                    if skill.copy {
                        fs::create_dir_all(&attachment).unwrap();
                    } else {
                        crate::fsutil::test_symlink(canonical_root.join(skill.name), &attachment)
                            .unwrap();
                    }
                }
                if skill.lock {
                    lock_names.push(skill.name.to_string());
                }
            }
            fs::create_dir_all(&agents_root).unwrap();
            fs::write(agents_root.join(".skill-lock.json"), lock_json(&lock_names)).unwrap();
        }
    }

    async fn run_install_task(
        manager: &TaskManager,
        request: InstallRequest,
    ) -> (Vec<TaskPhase>, TaskEvent) {
        let (sink, mut receiver) = sink();
        manager
            .start_install(crate::scope::ScopeId::global(), request, sink)
            .await
            .unwrap();
        let mut phases = Vec::new();
        let final_event = loop {
            let event = receiver.recv().await.expect("install event");
            phases.push(event.phase);
            if event.phase.is_final() {
                break event;
            }
        };
        (phases, final_event)
    }

    #[tokio::test]
    async fn install_success_streams_phases_verifies_and_snapshots_lock() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(home.join(".qoder")).unwrap();
        let paths = AppPaths::new(&home, tmp.path().join("app-data"));
        paths.ensure_dirs().unwrap();
        let executor = Arc::new(InstallExecutor::new(InstallResponse::success(
            INSTALL_SUCCESS,
            post_state(
                home.clone(),
                vec![PostSkill::installed("find-skills", ".qoder/skills")],
            ),
        )));
        let manager = TaskManager::new(
            Arc::new(FakeRuntime::ok()),
            executor.clone(),
            Arc::new(FakeConflicts::default()),
            paths.clone(),
            TaskManagerConfig {
                preview_timeout: Duration::from_secs(60),
                install_timeout: Duration::from_secs(5),
            },
        );
        write_pre_lock(&paths, &["existing"]);

        let (phases, final_event) =
            run_install_task(&manager, install_request(&["find-skills"], &["qoder"])).await;

        assert_eq!(final_event.phase, TaskPhase::Completed);
        assert_eq!(phases.first(), Some(&TaskPhase::Preparing));
        assert!(phases.contains(&TaskPhase::RunningCli));
        assert_eq!(phases.last(), Some(&TaskPhase::Completed));
        assert_eq!(final_event.completed, Some(1));
        assert_eq!(final_event.total, Some(1));

        let result = final_event.result.expect("install result");
        assert_eq!(result.action, TaskAction::Install);
        assert!(result.started_at > 0, "startedAt is populated");
        assert_eq!(result.overall, TaskOverall::Success);
        assert_eq!(result.skills.len(), 1);
        assert_eq!(result.skills[0].name, "find-skills");
        assert_eq!(result.skills[0].status, TaskSkillStatus::Installed);
        assert!(result.warnings.is_empty());
        // The verified folder becomes the known-good baseline so later local
        // modifications are detected (spec §3.6).
        let baseline = BaselineStore::new(&paths)
            .load("find-skills")
            .expect("baseline recorded after a verified install");
        assert!(baseline.verified);
        let backup = result.backup_path.expect("lock snapshot path");
        let snapshot = PathBuf::from(&backup).join("skill-lock.json");
        assert!(snapshot.is_file(), "snapshot at {snapshot:?}");
        let snapshot_json = fs::read_to_string(&snapshot).unwrap();
        assert!(snapshot_json.contains("existing"));
        assert!(home.join(".agents/skills/find-skills/SKILL.md").is_file());
        assert!(home.join(".qoder/skills/find-skills").is_symlink());

        let calls = executor.calls();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].program, PathBuf::from("/node/bin/npx"));
        assert_eq!(
            calls[0].args,
            vec![
                "-y",
                "skills@latest",
                "add",
                "vercel-labs/skills",
                "-g",
                "-s",
                "find-skills",
                "-a",
                "qoder",
                "-a",
                "universal",
                "-y",
                "--json"
            ]
        );
        assert_eq!(calls[0].timeout, Duration::from_secs(5));
        for forbidden in ["--all", "--copy", "*", "update", "check", "remove"] {
            assert!(!calls[0].args.iter().any(|arg| arg == forbidden));
        }
    }

    #[tokio::test]
    async fn install_partial_returns_per_skill_results_without_task_error() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(home.join(".qoder")).unwrap();
        let paths = AppPaths::new(&home, tmp.path().join("app-data"));
        paths.ensure_dirs().unwrap();
        let executor = Arc::new(InstallExecutor::new(InstallResponse::success(
            INSTALL_PARTIAL,
            post_state(
                home.clone(),
                vec![PostSkill::installed("find-skills", ".qoder/skills")],
            ),
        )));
        let manager = TaskManager::new(
            Arc::new(FakeRuntime::ok()),
            executor,
            Arc::new(FakeConflicts::default()),
            paths,
            TaskManagerConfig {
                preview_timeout: Duration::from_secs(60),
                install_timeout: Duration::from_secs(5),
            },
        );

        let (_phases, final_event) = run_install_task(
            &manager,
            install_request(&["find-skills", "no-such-skill"], &["qoder"]),
        )
        .await;

        assert_eq!(final_event.phase, TaskPhase::Completed);
        assert!(final_event.error.is_none());
        assert_eq!(final_event.completed, Some(2));
        assert_eq!(final_event.total, Some(2));
        let result = final_event.result.unwrap();
        assert_eq!(result.overall, TaskOverall::Partial);
        assert_eq!(result.skills[0].status, TaskSkillStatus::Installed);
        assert_eq!(result.skills[1].status, TaskSkillStatus::Skipped);
        assert_eq!(
            result.skills[1].error.as_ref().unwrap().code,
            ErrorCode::SkillNotInSource
        );
    }

    #[tokio::test]
    async fn install_detects_silent_copy_fallback_as_a_warning() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(home.join(".qoder")).unwrap();
        let paths = AppPaths::new(&home, tmp.path().join("app-data"));
        paths.ensure_dirs().unwrap();
        let executor = Arc::new(InstallExecutor::new(InstallResponse::success(
            INSTALL_COPY,
            post_state(
                home.clone(),
                vec![PostSkill::copy("find-skills", ".qoder/skills")],
            ),
        )));
        let manager = TaskManager::new(
            Arc::new(FakeRuntime::ok()),
            executor,
            Arc::new(FakeConflicts::default()),
            paths,
            TaskManagerConfig {
                preview_timeout: Duration::from_secs(60),
                install_timeout: Duration::from_secs(5),
            },
        );

        let (_phases, final_event) =
            run_install_task(&manager, install_request(&["find-skills"], &["qoder"])).await;
        let result = final_event.result.unwrap();
        assert_eq!(result.overall, TaskOverall::Success);
        assert_eq!(result.skills[0].status, TaskSkillStatus::Installed);
        assert_eq!(result.warnings.len(), 1);
        assert_eq!(result.warnings[0].code, ErrorCode::VerifyCopyFallback);
    }

    #[tokio::test]
    async fn cli_exit_zero_without_canonical_is_a_failure() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(home.join(".qoder")).unwrap();
        let paths = AppPaths::new(&home, tmp.path().join("app-data"));
        paths.ensure_dirs().unwrap();
        let executor = Arc::new(InstallExecutor::new(InstallResponse::success(
            INSTALL_SUCCESS,
            post_state(home.clone(), vec![PostSkill::lock_only("find-skills")]),
        )));
        let manager = TaskManager::new(
            Arc::new(FakeRuntime::ok()),
            executor,
            Arc::new(FakeConflicts::default()),
            paths,
            TaskManagerConfig {
                preview_timeout: Duration::from_secs(60),
                install_timeout: Duration::from_secs(5),
            },
        );

        let (_phases, final_event) =
            run_install_task(&manager, install_request(&["find-skills"], &["qoder"])).await;
        assert_eq!(final_event.phase, TaskPhase::Completed);
        let result = final_event.result.unwrap();
        assert_eq!(result.overall, TaskOverall::Failed);
        assert_eq!(result.skills[0].status, TaskSkillStatus::Failed);
        assert_eq!(
            result.skills[0].error.as_ref().unwrap().code,
            ErrorCode::VerifyCanonicalMissing
        );
    }

    #[tokio::test]
    async fn install_rejects_a_new_local_skill_after_the_backup_without_invoking_the_writer() {
        let fixture = install_fixture(InstallResponse::output(0, INSTALL_SUCCESS, ""));
        let target = fixture.home.join(".agents/skills/find-skills");
        let injected_target = target.clone();
        let (sender, mut receiver) = unbounded_channel();
        let event_sink: EventSink = Arc::new(move |event| {
            if event.message.starts_with("已创建安装备份：") {
                fs::create_dir_all(&injected_target).unwrap();
                fs::write(
                    injected_target.join("SKILL.md"),
                    "LOCAL UNPUBLISHED CONTENT",
                )
                .unwrap();
            }
            let _ = sender.send(event);
        });
        fixture
            .manager
            .start_install(
                crate::scope::ScopeId::Global,
                install_request(&["find-skills"], &["qoder"]),
                event_sink,
            )
            .await
            .unwrap();

        let event = final_event(&mut receiver).await;
        assert_eq!(event.phase, TaskPhase::Failed);
        assert_eq!(event.error.unwrap().code, ErrorCode::SkillConflict);
        assert_eq!(fixture.executor.call_count(), 0);
        assert_eq!(
            fs::read_to_string(target.join("SKILL.md")).unwrap(),
            "LOCAL UNPUBLISHED CONTENT"
        );
    }

    #[tokio::test]
    async fn unparseable_json_is_fatal_even_with_exit_zero() {
        let fixture = install_fixture(InstallResponse::output(0, "garbage", ""));
        let (_phases, final_event) = run_install_task(
            &fixture.manager,
            install_request(&["find-skills"], &["qoder"]),
        )
        .await;
        assert_eq!(final_event.phase, TaskPhase::Failed);
        assert_eq!(final_event.error.unwrap().code, ErrorCode::CliInvalidJson);
        assert_eq!(fixture.executor.call_count(), 1);
    }

    #[tokio::test]
    async fn fatal_clone_failure_maps_to_network_error() {
        let fixture = install_fixture(InstallResponse::output(1, INSTALL_FATAL_CLONE, ""));
        let (_phases, final_event) = run_install_task(
            &fixture.manager,
            install_request(&["find-skills"], &["qoder"]),
        )
        .await;
        assert_eq!(final_event.phase, TaskPhase::Failed);
        assert_eq!(
            final_event.error.unwrap().code,
            ErrorCode::NetworkFetchFailed
        );
    }

    #[tokio::test]
    async fn same_name_conflict_is_rejected_before_spawning() {
        let fixture = install_fixture(InstallResponse::output(0, INSTALL_SUCCESS, ""));
        let taken = fixture.home.join(".agents/skills/find-skills");
        fs::create_dir_all(&taken).unwrap();
        fs::write(taken.join("SKILL.md"), "# find-skills\n").unwrap();

        let (sink, mut receiver) = sink();
        let error = fixture
            .manager
            .start_install(
                crate::scope::ScopeId::global(),
                install_request(&["find-skills"], &["qoder"]),
                sink,
            )
            .await
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::SkillConflict);
        assert_eq!(fixture.executor.call_count(), 0);
        assert!(receiver.try_recv().is_err());
        assert!(taken.join("SKILL.md").is_file(), "no overwrite");
    }

    #[tokio::test]
    async fn explicit_retry_may_overwrite_a_same_source_partial_install() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(home.join(".qoder")).unwrap();
        let paths = AppPaths::new(&home, tmp.path().join("app-data"));
        paths.ensure_dirs().unwrap();
        let executor = Arc::new(InstallExecutor::new(InstallResponse::success(
            INSTALL_SUCCESS,
            post_state(
                home.clone(),
                vec![PostSkill::installed("find-skills", ".qoder/skills")],
            ),
        )));
        let manager = TaskManager::new(
            Arc::new(FakeRuntime::ok()),
            executor.clone(),
            Arc::new(FakeConflicts::default()),
            paths.clone(),
            TaskManagerConfig {
                preview_timeout: Duration::from_secs(60),
                install_timeout: Duration::from_secs(5),
            },
        );
        // A previous attempt partially wrote the same source: managed lock
        // entry plus canonical folder, but the agent attachment is missing.
        write_pre_lock(&paths, &["find-skills"]);
        let canonical = home.join(".agents/skills/find-skills");
        fs::create_dir_all(&canonical).unwrap();
        fs::write(canonical.join("SKILL.md"), "# old attempt\n").unwrap();
        let copy = home.join(".claude/skills/find-skills");
        fs::create_dir_all(&copy).unwrap();
        fs::write(copy.join("SKILL.md"), "# local copy edits\n").unwrap();

        let (sink, _receiver) = sink();
        let error = manager
            .start_install(
                crate::scope::ScopeId::global(),
                install_request(&["find-skills"], &["qoder"]),
                sink,
            )
            .await
            .unwrap_err();
        assert_eq!(
            error.code,
            ErrorCode::SkillConflict,
            "plain duplicate rejected"
        );
        assert_eq!(executor.call_count(), 0);

        let mut retry = install_request(&["find-skills"], &["qoder"]);
        retry.retry = true;
        let (_phases, final_event) = run_install_task(&manager, retry).await;
        assert_eq!(final_event.phase, TaskPhase::Completed);
        let result = final_event.result.expect("retry result");
        assert_eq!(result.overall, TaskOverall::Success);
        assert_eq!(result.skills[0].status, TaskSkillStatus::Installed);
        assert_eq!(executor.call_count(), 1);
        let backup = PathBuf::from(result.backup_path.expect("retry backup"));
        assert_eq!(
            fs::read_to_string(backup.join("skills/find-skills/canonical/SKILL.md")).unwrap(),
            "# old attempt\n"
        );
        assert_eq!(
            fs::read_to_string(backup.join("skills/find-skills/attachments/claude-code/SKILL.md"))
                .unwrap(),
            "# local copy edits\n"
        );
    }

    #[tokio::test]
    async fn corrupt_lock_blocks_install_before_spawning() {
        let fixture = install_fixture(InstallResponse::output(0, INSTALL_SUCCESS, ""));
        fs::create_dir_all(fixture.paths.agents_root()).unwrap();
        fs::write(fixture.paths.lock_path(), "{not json").unwrap();

        let (sink, _receiver) = sink();
        let error = fixture
            .manager
            .start_install(
                crate::scope::ScopeId::global(),
                install_request(&["find-skills"], &["qoder"]),
                sink,
            )
            .await
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::LockCorrupt);
        assert_eq!(fixture.executor.call_count(), 0);
    }

    #[tokio::test]
    async fn install_can_be_cancelled_before_spawn_without_touching_the_lock() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(home.join(".qoder")).unwrap();
        let paths = AppPaths::new(&home, tmp.path().join("app-data"));
        paths.ensure_dirs().unwrap();
        write_pre_lock(&paths, &["existing"]);
        let before = fs::read_to_string(paths.lock_path()).unwrap();
        let executor = Arc::new(InstallExecutor::new(InstallResponse::output(
            0,
            INSTALL_SUCCESS,
            "",
        )));
        let manager = TaskManager::new(
            Arc::new(HangingRuntime),
            executor.clone(),
            Arc::new(FakeConflicts::default()),
            paths.clone(),
            TaskManagerConfig {
                preview_timeout: Duration::from_secs(60),
                install_timeout: Duration::from_secs(5),
            },
        );

        let (sink, mut receiver) = sink();
        let task_id = manager
            .start_install(
                crate::scope::ScopeId::global(),
                install_request(&["find-skills"], &["qoder"]),
                sink,
            )
            .await
            .unwrap();
        loop {
            let event = receiver.recv().await.unwrap();
            if event.phase == TaskPhase::Preparing {
                break;
            }
        }
        let ack = manager.cancel_task(&task_id).unwrap();
        assert!(ack.accepted);
        assert!(paths.interrupted_marker_path().exists());
        let final_event = tokio::time::timeout(Duration::from_secs(2), final_event(&mut receiver))
            .await
            .expect("cancel should finish the task");
        assert_eq!(final_event.phase, TaskPhase::Cancelled);
        assert_eq!(final_event.result.unwrap().overall, TaskOverall::Cancelled);
        assert_eq!(executor.call_count(), 0);
        assert_eq!(fs::read_to_string(paths.lock_path()).unwrap(), before);
        assert!(
            !paths.interrupted_marker_path().exists(),
            "a pre-spawn cancel clears the interruption marker"
        );
    }

    #[tokio::test]
    async fn install_cannot_be_cancelled_after_spawn() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(home.join(".qoder")).unwrap();
        let paths = AppPaths::new(&home, tmp.path().join("app-data"));
        paths.ensure_dirs().unwrap();
        let executor = Arc::new(InstallExecutor::new(
            InstallResponse::success(
                INSTALL_SUCCESS,
                post_state(
                    home.clone(),
                    vec![PostSkill::installed("find-skills", ".qoder/skills")],
                ),
            )
            .delayed(Duration::from_millis(120)),
        ));
        let manager = TaskManager::new(
            Arc::new(FakeRuntime::ok()),
            executor,
            Arc::new(FakeConflicts::default()),
            paths,
            TaskManagerConfig {
                preview_timeout: Duration::from_secs(60),
                install_timeout: Duration::from_secs(5),
            },
        );

        let (sink, mut receiver) = sink();
        let task_id = manager
            .start_install(
                crate::scope::ScopeId::global(),
                install_request(&["find-skills"], &["qoder"]),
                sink,
            )
            .await
            .unwrap();
        loop {
            let event = receiver.recv().await.unwrap();
            if event.phase == TaskPhase::RunningCli {
                break;
            }
        }
        let error = manager.cancel_task(&task_id).unwrap_err();
        assert_eq!(error.code, ErrorCode::TaskCannotCancel);

        let final_event = tokio::time::timeout(Duration::from_secs(2), final_event(&mut receiver))
            .await
            .expect("install should finish");
        assert_eq!(final_event.phase, TaskPhase::Completed);
    }

    #[tokio::test]
    async fn second_install_is_rejected_with_task_busy() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(home.join(".qoder")).unwrap();
        let paths = AppPaths::new(&home, tmp.path().join("app-data"));
        paths.ensure_dirs().unwrap();
        let executor = Arc::new(InstallExecutor::new(
            InstallResponse::success(
                INSTALL_SUCCESS,
                post_state(
                    home.clone(),
                    vec![PostSkill::installed("find-skills", ".qoder/skills")],
                ),
            )
            .delayed(Duration::from_millis(150)),
        ));
        let manager = TaskManager::new(
            Arc::new(FakeRuntime::ok()),
            executor,
            Arc::new(FakeConflicts::default()),
            paths,
            TaskManagerConfig {
                preview_timeout: Duration::from_secs(60),
                install_timeout: Duration::from_secs(5),
            },
        );

        let (event_sink, mut receiver) = sink();
        manager
            .start_install(
                crate::scope::ScopeId::global(),
                install_request(&["find-skills"], &["qoder"]),
                event_sink,
            )
            .await
            .unwrap();
        let (second_sink, _second_receiver) = sink();
        let error = manager
            .start_install(
                crate::scope::ScopeId::global(),
                install_request(&["other-skill"], &["qoder"]),
                second_sink,
            )
            .await
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::TaskBusy);

        let final_event = tokio::time::timeout(Duration::from_secs(2), final_event(&mut receiver))
            .await
            .expect("first install should finish");
        assert_eq!(final_event.phase, TaskPhase::Completed);
    }

    #[tokio::test]
    async fn project_registry_changes_wait_for_a_running_mutation() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(home.join(".qoder")).unwrap();
        let paths = AppPaths::new(&home, tmp.path().join("app-data"));
        paths.ensure_dirs().unwrap();
        let old_root = tmp.path().join("project-old");
        let new_root = tmp.path().join("project-new");
        fs::create_dir_all(&old_root).unwrap();
        fs::create_dir_all(&new_root).unwrap();
        let projects = Arc::new(ProjectRegistry::new(paths.clone()));
        let entry = projects.add(old_root.to_str().unwrap()).unwrap();
        let old_canonical = crate::fsutil::canonicalize(&old_root).unwrap();
        let new_canonical = crate::fsutil::canonicalize(&new_root).unwrap();
        assert_eq!(
            projects.lookup(entry.project.id).unwrap().project.root,
            old_canonical
        );

        let executor = Arc::new(InstallExecutor::new(
            InstallResponse::success(
                INSTALL_SUCCESS,
                post_state(
                    home.clone(),
                    vec![PostSkill::installed("find-skills", ".qoder/skills")],
                ),
            )
            .delayed(Duration::from_millis(150)),
        ));
        let manager = TaskManager::with_projects(
            Arc::new(FakeRuntime::ok()),
            executor,
            Arc::new(FakeConflicts::default()),
            paths,
            Arc::clone(&projects),
            TaskManagerConfig::default(),
        );

        let (event_sink, mut receiver) = sink();
        manager
            .start_install(
                crate::scope::ScopeId::global(),
                install_request(&["find-skills"], &["qoder"]),
                event_sink,
            )
            .await
            .unwrap();

        let error = manager.begin_registry_change().unwrap_err();
        assert_eq!(error.code, ErrorCode::TaskBusy);
        assert!(error.detail.unwrap().contains("安装"));
        assert_eq!(
            projects.lookup(entry.project.id).unwrap().project.root,
            old_canonical,
            "the root must not move while the install holds the slot"
        );

        let final_event = tokio::time::timeout(Duration::from_secs(2), final_event(&mut receiver))
            .await
            .expect("install should finish");
        assert_eq!(final_event.phase, TaskPhase::Completed);

        {
            // The finishing worker emits the event while it still owns the
            // permit. Wait for its return instead of racing that final drop.
            let _change = tokio::time::timeout(Duration::from_secs(2), async {
                loop {
                    match manager.begin_registry_change() {
                        Ok(guard) => break guard,
                        Err(error) if error.code == ErrorCode::TaskBusy => {
                            tokio::task::yield_now().await
                        }
                        Err(error) => panic!("unexpected refusal: {error}"),
                    }
                }
            })
            .await
            .expect("completed worker releases the write slot");
            projects
                .relocate(&entry.project.id.to_string(), new_root.to_str().unwrap())
                .unwrap();
        }
        assert_eq!(
            projects.lookup(entry.project.id).unwrap().project.root,
            new_canonical
        );
    }

    #[tokio::test]
    async fn detach_is_serialized_and_never_spawns_a_cli() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        fs::create_dir_all(home.join(".qoder")).unwrap();
        let paths = AppPaths::new(&home, tmp.path().join("app-data"));
        paths.ensure_dirs().unwrap();
        let canonical = paths.canonical_skills_dir().join("alpha");
        fs::create_dir_all(&canonical).unwrap();
        fs::write(canonical.join("SKILL.md"), "# alpha\n").unwrap();
        let skills_dir = home.join(".qoder/skills");
        fs::create_dir_all(&skills_dir).unwrap();
        crate::fsutil::test_symlink(&canonical, skills_dir.join("alpha")).unwrap();
        write_pre_lock(&paths, &["alpha"]);
        let lock_before = fs::read(paths.lock_path()).unwrap();

        // A hanging runtime proves detach never waits for Node/npx discovery.
        let executor = Arc::new(ScriptedExecutor::new());
        let manager = TaskManager::new(
            Arc::new(HangingRuntime),
            executor.clone(),
            Arc::new(FakeConflicts::default()),
            paths.clone(),
            TaskManagerConfig::default(),
        );

        let permit = manager.try_acquire_mutation().unwrap();
        let error = manager
            .detach_agent(
                crate::scope::ScopeId::global(),
                "alpha".to_string(),
                "qoder".to_string(),
            )
            .await
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::TaskBusy);
        assert!(skills_dir.join("alpha").is_symlink());
        drop(permit);

        let result = manager
            .detach_agent(
                crate::scope::ScopeId::global(),
                "alpha".to_string(),
                "qoder".to_string(),
            )
            .await
            .unwrap();
        assert_eq!(result.skill_id, "alpha");
        assert_eq!(result.agent_id, "qoder");
        assert_eq!(result.agent_name, "Qoder");
        assert_eq!(result.mode, crate::inventory::AttachmentMode::Link);
        assert!(fs::symlink_metadata(skills_dir.join("alpha")).is_err());
        assert!(canonical.join("SKILL.md").is_file());
        assert_eq!(fs::read(paths.lock_path()).unwrap(), lock_before);
        assert_eq!(executor.call_count(), 0, "detach must not spawn a CLI");
    }

    #[tokio::test]
    async fn detach_is_rejected_while_the_app_is_shutting_down() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = AppPaths::new(tmp.path().join("home"), tmp.path().join("app-data"));
        paths.ensure_dirs().unwrap();
        let manager = TaskManager::new(
            Arc::new(FakeRuntime::ok()),
            Arc::new(ScriptedExecutor::new()),
            Arc::new(FakeConflicts::default()),
            paths,
            TaskManagerConfig::default(),
        );
        manager.shutdown_mutations().await;
        let error = manager
            .detach_agent(
                crate::scope::ScopeId::global(),
                "alpha".to_string(),
                "qoder".to_string(),
            )
            .await
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::TaskShuttingDown);
    }

    // ------------------------------------------------------------------
    // Interrupted-mutation marker and exit protection (ticket 10)
    // ------------------------------------------------------------------

    fn hanging_install_fixture() -> (
        tempfile::TempDir,
        PathBuf,
        AppPaths,
        Arc<ScriptedExecutor>,
        TaskManager,
    ) {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        fs::create_dir_all(home.join(".qoder")).unwrap();
        let paths = AppPaths::new(&home, tmp.path().join("app-data"));
        paths.ensure_dirs().unwrap();
        let executor = Arc::new(ScriptedExecutor::new().expect_any(ScriptedResponse::hang()));
        let manager = TaskManager::new(
            Arc::new(FakeRuntime::ok()),
            executor.clone(),
            Arc::new(FakeConflicts::default()),
            paths.clone(),
            TaskManagerConfig {
                preview_timeout: Duration::from_secs(60),
                install_timeout: Duration::from_secs(5),
            },
        );
        (tmp, home, paths, executor, manager)
    }

    async fn wait_for_phase(
        receiver: &mut tokio::sync::mpsc::UnboundedReceiver<TaskEvent>,
        phase: TaskPhase,
    ) {
        loop {
            let event = receiver.recv().await.unwrap();
            if event.phase == phase {
                return;
            }
        }
    }

    #[tokio::test]
    async fn mutation_writes_the_interruption_marker_and_clears_it_on_completion() {
        let fixture = install_fixture(InstallResponse::success(INSTALL_SUCCESS, || {}));
        let marker = fixture.paths.interrupted_marker_path();
        let (sink, mut receiver) = sink();
        fixture
            .manager
            .start_install(
                crate::scope::ScopeId::global(),
                install_request(&["find-skills"], &["qoder"]),
                sink,
            )
            .await
            .unwrap();

        let record = crate::interrupted::MarkerStore::new(&fixture.paths).read();
        let crate::interrupted::MarkerRead::Present(record) = record else {
            panic!("mutation marker should exist while the task runs");
        };
        assert_eq!(record.kind, MutationKind::Install);
        assert_eq!(record.skills, vec!["find-skills"]);
        assert!(marker.exists());

        let final_event = tokio::time::timeout(Duration::from_secs(2), final_event(&mut receiver))
            .await
            .expect("install should finish");
        assert_eq!(final_event.phase, TaskPhase::Completed);
        assert!(!marker.exists(), "normal completion must clear the marker");
    }

    #[tokio::test]
    async fn active_mutation_reports_kind_skills_and_the_lock_snapshot() {
        let (_tmp, _home, paths, executor, manager) = hanging_install_fixture();
        let (event_sink, mut receiver) = sink();
        let task_id = manager
            .start_install(
                crate::scope::ScopeId::global(),
                install_request(&["find-skills"], &["qoder"]),
                event_sink,
            )
            .await
            .unwrap();
        wait_for_phase(&mut receiver, TaskPhase::RunningCli).await;

        let active = manager.active_mutation().expect("mutation is running");
        assert_eq!(active.task_id, task_id);
        assert_eq!(active.scope, crate::scope::ScopeId::Global);
        assert_eq!(active.kind, MutationKind::Install);
        assert_eq!(active.skills, vec!["find-skills"]);
        assert_eq!(active.snapshot_paths.len(), 1);
        assert!(Path::new(&active.snapshot_paths[0]).exists());
        assert!(manager.has_running_mutation());
        assert_eq!(executor.call_count(), 1);

        manager.cancel_all_tasks();
        let final_event = tokio::time::timeout(Duration::from_secs(2), final_event(&mut receiver))
            .await
            .expect("cancelled install should finish");
        assert_eq!(final_event.phase, TaskPhase::Cancelled);
        assert!(!manager.has_running_mutation());
        assert!(!paths.interrupted_marker_path().exists());
    }

    #[test]
    fn mutation_task_result_and_marker_records_carry_the_scope() {
        let (_tmp, _home, _paths, _executor, manager) = hanging_install_fixture();
        let scope = crate::scope::ScopeId::project(uuid::Uuid::new_v4());
        let lock_path = "/tmp/project/skills-lock.json".to_string();
        let _registered = manager
            .register_mutation(
                TaskAction::Update,
                MutationKind::Update,
                vec!["alpha".to_string()],
                scope.clone(),
                lock_path.clone(),
            )
            .unwrap();
        assert_eq!(manager.active_mutation().unwrap().scope, scope);
        let record = MarkerStore::new(&manager.inner.paths).read();
        let crate::interrupted::MarkerRead::Present(record) = record else {
            panic!("mutation marker should exist");
        };
        assert_eq!(record.scope, scope);
        assert_eq!(record.lock_path, Some(lock_path));
    }

    #[tokio::test]
    async fn confirmed_exit_cancels_a_sealed_mutation_and_keeps_the_marker() {
        let (_tmp, _home, paths, _executor, manager) = hanging_install_fixture();
        let (event_sink, mut receiver) = sink();
        manager
            .start_install(
                crate::scope::ScopeId::global(),
                install_request(&["find-skills"], &["qoder"]),
                event_sink,
            )
            .await
            .unwrap();
        wait_for_phase(&mut receiver, TaskPhase::RunningCli).await;

        // The task is sealed: a user-facing cancel is rejected, but shutdown
        // must still cancel it.
        let error = manager.cancel_task("task-1").unwrap_err();
        assert_eq!(error.code, ErrorCode::TaskCannotCancel);

        let report = manager.shutdown_mutations().await;
        assert_eq!(report.cancelled_tasks, 1);
        assert!(!report.timed_out);
        let active = report.active.as_ref().expect("active mutation is reported");
        assert_eq!(active.kind, MutationKind::Install);
        assert_eq!(active.snapshot_paths.len(), 1);
        assert!(!manager.has_running_mutation());

        // The marker and the mandatory lock snapshot survive.
        let startup = manager
            .interrupted_report()
            .expect("next startup must report the interruption");
        assert_eq!(startup.kind, Some(MutationKind::Install));
        assert_eq!(startup.skills, vec!["find-skills"]);
        assert!(startup.lock_is_healthy());
        assert_eq!(startup.snapshots_present.len(), 1);
        assert!(startup.snapshots_are_intact());
        assert!(paths.interrupted_marker_path().exists());

        // No new task may start while the app is exiting.
        let (again_sink, _again_receiver) = sink();
        let error = manager
            .start_install(
                crate::scope::ScopeId::global(),
                install_request(&["other"], &["qoder"]),
                again_sink,
            )
            .await
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::TaskShuttingDown);

        // Dismissing the warning removes the marker but keeps the snapshot.
        manager.dismiss_interrupted_marker();
        assert!(manager.interrupted_report().is_none());
        assert!(Path::new(&startup.snapshots_present[0]).exists());
    }

    #[test]
    fn task_result_serializes_action_and_started_at_for_the_frontend() {
        let result = TaskResult {
            action: TaskAction::Uninstall,
            scope: crate::scope::ScopeId::Global,
            overall: TaskOverall::Success,
            skills: Vec::new(),
            warnings: Vec::new(),
            backup_path: None,
            log_path: None,
            started_at: 1_793_163_988_000,
            finished_at_epoch_ms: 1_793_163_989_000,
            preview: None,
            batch: None,
        };
        let json = serde_json::to_value(&result).unwrap();
        assert_eq!(json["action"], "uninstall");
        assert_eq!(json["scope"], "global");
        assert_eq!(json["startedAt"], 1_793_163_988_000u64);
        assert_eq!(json["finishedAtEpochMs"], 1_793_163_989_000u64);
    }

    #[tokio::test]
    async fn cancelled_preview_never_leaves_an_interruption_marker() {
        let (manager, _executor) = manager(
            ScriptedExecutor::new().expect_any(ScriptedResponse::hang()),
            HashMap::new(),
            Duration::from_secs(60),
        );
        let (event_sink, mut receiver) = sink();
        let task_id = manager
            .start_preview(crate::scope::ScopeId::global(), "owner/repo", event_sink)
            .await
            .unwrap();
        wait_for_phase(&mut receiver, TaskPhase::Cloning).await;
        manager.cancel_task(&task_id).unwrap();
        let final_event = tokio::time::timeout(Duration::from_secs(2), final_event(&mut receiver))
            .await
            .unwrap();
        assert_eq!(final_event.phase, TaskPhase::Cancelled);
        assert!(manager.active_mutation().is_none());
    }
}
