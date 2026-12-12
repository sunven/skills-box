//! Interrupted-mutation marker and next-startup verification.
//!
//! A mutation writes `runtime/interrupted-mutation.json` before it touches the
//! disk and removes it after the task reaches a final state. If the process is
//! killed (confirmed exit while a mutation runs, crash, power loss), the marker
//! survives together with the mandatory backup snapshots.
//!
//! On the next start `inspect` re-reads the crashed Scope's Lock entry health
//! (global v3 or project v1) and reports which snapshots still exist, so the UI
//! can surface a warning instead of silently pretending the previous operation
//! either succeeded or never ran.

use std::fs;
use std::path::{Path, PathBuf};

use crate::tr;

use serde::{Deserialize, Serialize};

use crate::env::{LockHealth, lock_health};
use crate::paths::AppPaths;

pub const MARKER_FILE: &str = "interrupted-mutation.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MutationKind {
    Install,
    Update,
    Uninstall,
    Batch,
    /// Active-operation presentation only. Plugin recovery is stored separately.
    NativePlugin,
    IndependentMcp,
}

impl MutationKind {
    pub fn label(self) -> String {
        match self {
            Self::Install => tr!("mutation.kind_label.install"),
            Self::Update => tr!("mutation.kind_label.update"),
            Self::Uninstall => tr!("mutation.kind_label.uninstall"),
            Self::Batch => tr!("mutation.kind_label.batch"),
            Self::NativePlugin => tr!("mutation.kind_label.native_plugin"),
            Self::IndependentMcp => tr!("mutation.kind_label.independent_mcp"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InterruptedMutation {
    pub task_id: String,
    pub kind: MutationKind,
    /// Scope the mutation was started in. Legacy markers without a scope are
    /// read as global so the next launch still warns.
    #[serde(default)]
    pub scope: crate::scope::ScopeId,
    /// Lock entry the mutation actually wrote. A Project may be relocated or
    /// forgotten before the next launch, so the marker must be self-contained.
    /// Legacy markers omit it and fall back to the global lock.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lock_path: Option<String>,
    pub skills: Vec<String>,
    pub started_at_epoch_ms: u64,
    #[serde(default)]
    pub snapshot_paths: Vec<String>,
}

/// Serialized to the frontend through `EnvReport.interrupted`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InterruptedReport {
    pub marker_path: String,
    /// The marker existed but could not be parsed; the mutation may still have
    /// been interrupted, so this is still a warning.
    pub marker_corrupt: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub marker_error: Option<String>,
    pub task_id: Option<String>,
    pub kind: Option<MutationKind>,
    /// Scope that owns the interrupted record. `None` only for a corrupt
    /// marker; a legacy marker without a scope reports global.
    pub scope: Option<crate::scope::ScopeId>,
    pub skills: Vec<String>,
    pub started_at_epoch_ms: Option<u64>,
    pub snapshot_paths: Vec<String>,
    pub snapshots_present: Vec<String>,
    pub snapshots_missing: Vec<String>,
    pub lock: LockHealth,
    pub detected_at_epoch_ms: u64,
}

impl InterruptedReport {
    pub fn lock_is_healthy(&self) -> bool {
        self.lock.healthy()
    }

    pub fn snapshots_are_intact(&self) -> bool {
        self.snapshots_missing.is_empty()
    }
}

#[derive(Debug, Clone)]
pub struct MarkerStore {
    path: PathBuf,
    lock_path: PathBuf,
}

impl MarkerStore {
    pub fn new(paths: &AppPaths) -> Self {
        Self {
            path: paths.interrupted_marker_path(),
            lock_path: paths.lock_path(),
        }
    }

    pub fn from_paths(marker_path: impl Into<PathBuf>, lock_path: impl Into<PathBuf>) -> Self {
        Self {
            path: marker_path.into(),
            lock_path: lock_path.into(),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Persist a mutation marker before the operation starts. Each call
    /// replaces the previous marker; the single-writer permit guarantees that
    /// only one mutation is ever in flight.
    pub fn begin(&self, mutation: &InterruptedMutation) -> std::io::Result<()> {
        self.write(mutation)
    }

    /// Record a snapshot path as soon as the backup exists, so a crash after
    /// that point still tells the next launch where the snapshot lives.
    pub fn record_snapshots(&self, mutation: &mut InterruptedMutation, snapshot: &Path) {
        let snapshot = snapshot.to_string_lossy().into_owned();
        if mutation.snapshot_paths.contains(&snapshot) {
            return;
        }
        mutation.snapshot_paths.push(snapshot);
        let _ = self.write(mutation);
    }

    /// Remove the marker after a completed, failed or cancelled task. A marker
    /// that cannot be removed is reported, not swallowed: it re-warns on every
    /// launch, and the user needs to know why dismissing it did not stick.
    pub fn clear(&self) -> Result<(), std::io::Error> {
        match fs::remove_file(&self.path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error),
        }
    }

    pub fn read(&self) -> MarkerRead {
        let raw = match fs::read_to_string(&self.path) {
            Ok(raw) => raw,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return MarkerRead::Absent;
            }
            Err(error) => return MarkerRead::Corrupt(error.to_string()),
        };
        match serde_json::from_str::<InterruptedMutation>(&raw) {
            Ok(mutation) => MarkerRead::Present(mutation),
            Err(error) => MarkerRead::Corrupt(error.to_string()),
        }
    }

    /// Read the marker (if any), re-check the lock and snapshot existence.
    pub fn inspect(&self) -> Option<InterruptedReport> {
        let (marker_corrupt, mutation, corrupt_detail) = match self.read() {
            MarkerRead::Absent => return None,
            MarkerRead::Corrupt(detail) => (true, None, Some(detail)),
            MarkerRead::Present(mutation) => (false, Some(mutation), None),
        };
        let recorded_lock = mutation
            .as_ref()
            .and_then(|mutation| mutation.lock_path.as_deref());
        let (lock_path, lock_schema) = match recorded_lock {
            Some(path) => {
                let schema = match mutation.as_ref().map(|mutation| &mutation.scope) {
                    Some(crate::scope::ScopeId::Project(_)) => lock_health::LockSchema::Project,
                    _ => lock_health::LockSchema::GlobalV3,
                };
                (PathBuf::from(path), schema)
            }
            // A legacy marker has no recorded path; keep inspecting the global
            // lock even if its scope was serialized as a project.
            None => (self.lock_path.clone(), lock_health::LockSchema::GlobalV3),
        };
        let mut lock =
            lock_health::inspect_path(&lock_path, &lock_path.display().to_string(), lock_schema);
        if lock.healthy() {
            if let Err(error) = crate::marketplace::records::Records::read(&lock_path) {
                lock.path = crate::marketplace::records::path(&lock_path)
                    .display()
                    .to_string();
                lock.exists = true;
                lock.status = lock_health::LockStatus::Corrupt;
                lock.version = None;
                lock.skill_count = None;
                lock.error = Some(error);
            }
        }

        let mut snapshots_present = Vec::new();
        let mut snapshots_missing = Vec::new();
        if let Some(mutation) = &mutation {
            for snapshot in &mutation.snapshot_paths {
                if Path::new(snapshot).exists() {
                    snapshots_present.push(snapshot.clone());
                } else {
                    snapshots_missing.push(snapshot.clone());
                }
            }
        }
        Some(InterruptedReport {
            marker_path: self.path.display().to_string(),
            marker_corrupt,
            marker_error: corrupt_detail,
            task_id: mutation.as_ref().map(|mutation| mutation.task_id.clone()),
            kind: mutation.as_ref().map(|mutation| mutation.kind),
            scope: mutation.as_ref().map(|mutation| mutation.scope.clone()),
            skills: mutation
                .as_ref()
                .map(|mutation| mutation.skills.clone())
                .unwrap_or_default(),
            started_at_epoch_ms: mutation
                .as_ref()
                .map(|mutation| mutation.started_at_epoch_ms),
            snapshot_paths: mutation
                .as_ref()
                .map(|mutation| mutation.snapshot_paths.clone())
                .unwrap_or_default(),
            snapshots_present,
            snapshots_missing,
            lock,
            detected_at_epoch_ms: crate::time::now_ms(),
        })
    }

    fn write(&self, mutation: &InterruptedMutation) -> std::io::Result<()> {
        let body = serde_json::to_vec_pretty(mutation)
            .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
        crate::fsutil::write_atomic_durable(&self.path, &body)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MarkerRead {
    Absent,
    Present(InterruptedMutation),
    Corrupt(String),
}

pub fn inspect(paths: &AppPaths) -> Option<InterruptedReport> {
    MarkerStore::new(paths).inspect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> (tempfile::TempDir, AppPaths, MarkerStore) {
        let tmp = tempfile::tempdir().unwrap();
        let paths = AppPaths::new(tmp.path().join("home"), tmp.path().join("app-data"));
        fs::create_dir_all(paths.agents_root()).unwrap();
        paths.ensure_dirs().unwrap();
        let store = MarkerStore::new(&paths);
        (tmp, paths, store)
    }

    fn mutation(skills: &[&str]) -> InterruptedMutation {
        InterruptedMutation {
            task_id: "task-7".to_string(),
            kind: MutationKind::Update,
            scope: crate::scope::ScopeId::Global,
            lock_path: None,
            skills: skills.iter().map(|skill| skill.to_string()).collect(),
            started_at_epoch_ms: 1_700_000_000_000,
            snapshot_paths: Vec::new(),
        }
    }

    #[test]
    fn absent_marker_reports_nothing() {
        let (_tmp, _paths, store) = fixture();
        assert_eq!(store.read(), MarkerRead::Absent);
        assert!(store.inspect().is_none());
    }

    #[test]
    fn begin_read_record_and_clear_round_trip() {
        let (_tmp, _paths, store) = fixture();
        let mut record = mutation(&["alpha"]);
        store.begin(&record).unwrap();

        let MarkerRead::Present(read) = store.read() else {
            panic!("marker should parse");
        };
        assert_eq!(read, record);

        let snapshot = Path::new("/tmp/skills-box-snapshot");
        store.record_snapshots(&mut record, snapshot);
        store.record_snapshots(&mut record, snapshot);
        assert_eq!(record.snapshot_paths.len(), 1);

        store.clear();
        assert_eq!(store.read(), MarkerRead::Absent);
        store.clear(); // clearing twice is harmless
    }

    #[test]
    fn corrupt_marker_is_still_a_warning() {
        let (_tmp, _paths, store) = fixture();
        fs::create_dir_all(store.path().parent().unwrap()).unwrap();
        fs::write(store.path(), b"{not json").unwrap();
        let report = store.inspect().expect("corrupt marker must warn");
        assert!(report.marker_corrupt);
        assert!(report.task_id.is_none());
        assert!(!report.lock_is_healthy() || report.lock.healthy());
    }

    #[test]
    fn report_verifies_lock_health_and_snapshot_existence() {
        let (tmp, paths, store) = fixture();
        fs::write(
            paths.lock_path(),
            r#"{"version":3,"skills":{"alpha":{"source":"a/b"}}}"#,
        )
        .unwrap();
        fs::create_dir_all(paths.backups_dir()).unwrap();
        let present = paths.backups_dir().join("snapshot-present");
        fs::create_dir_all(&present).unwrap();
        let missing = tmp.path().join("snapshot-missing");

        let mut record = mutation(&["alpha"]);
        record.snapshot_paths = vec![
            present.to_string_lossy().into_owned(),
            missing.to_string_lossy().into_owned(),
        ];
        store.begin(&record).unwrap();

        let report = store.inspect().unwrap();
        assert!(!report.marker_corrupt);
        assert_eq!(report.kind, Some(MutationKind::Update));
        assert_eq!(report.skills, vec!["alpha"]);
        assert_eq!(report.lock.status, crate::env::LockStatus::Ok);
        assert!(report.lock_is_healthy());
        assert_eq!(report.snapshots_present, vec![present.to_string_lossy()]);
        assert_eq!(report.snapshots_missing, vec![missing.to_string_lossy()]);
        assert!(!report.snapshots_are_intact());
    }

    #[test]
    fn corrupt_marketplace_records_are_reported_by_startup_verification() {
        let (_tmp, paths, store) = fixture();
        let record_path = crate::marketplace::records::path(&paths.lock_path());
        fs::write(&record_path, "{invalid").unwrap();
        store.begin(&mutation(&["market-skill"])).unwrap();
        let report = store.inspect().unwrap();
        assert!(!report.lock_is_healthy());
        assert_eq!(report.lock.path, record_path.display().to_string());
        assert!(
            report
                .lock
                .error
                .unwrap()
                .hint
                .unwrap()
                .contains(crate::marketplace::records::FILE_NAME)
        );
    }

    #[test]
    fn corrupt_lock_is_reported_by_the_startup_verification() {
        let (_tmp, paths, store) = fixture();
        fs::write(paths.lock_path(), b"{broken").unwrap();
        store.begin(&mutation(&["alpha"])).unwrap();
        let report = store.inspect().unwrap();
        assert_eq!(report.lock.status, crate::env::LockStatus::Corrupt);
        assert!(!report.lock_is_healthy());
        assert!(report.snapshots_are_intact(), "no snapshots were recorded");
    }

    #[test]
    fn project_marker_inspects_the_project_lock() {
        let (tmp, paths, store) = fixture();
        let project_root = tmp.path().join("project");
        fs::create_dir_all(&project_root).unwrap();
        let project_lock = project_root.join("skills-lock.json");
        fs::write(
            &project_lock,
            r#"{"version":1,"skills":{"alpha":{"source":"a/b"}}}"#,
        )
        .unwrap();
        // A corrupt global lock must not contaminate the project verdict.
        fs::create_dir_all(paths.agents_root()).unwrap();
        fs::write(paths.lock_path(), b"{broken").unwrap();

        let mut record = mutation(&["alpha"]);
        record.scope = crate::scope::ScopeId::project(uuid::Uuid::new_v4());
        record.lock_path = Some(project_lock.to_string_lossy().into_owned());
        store.begin(&record).unwrap();

        let report = store.inspect().unwrap();
        assert_eq!(report.lock.path, project_lock.to_string_lossy());
        assert_eq!(report.lock.status, crate::env::LockStatus::Ok);
        assert!(report.lock_is_healthy());

        fs::write(&project_lock, b"{broken").unwrap();
        let report = store.inspect().unwrap();
        assert_eq!(report.lock.status, crate::env::LockStatus::Corrupt);
        assert!(!report.lock_is_healthy());
    }

    #[test]
    fn legacy_marker_without_a_lock_path_inspects_the_global_lock() {
        let (_tmp, paths, store) = fixture();
        fs::create_dir_all(paths.agents_root()).unwrap();
        fs::write(paths.lock_path(), b"{broken").unwrap();
        let legacy = r#"{
            "taskId": "task-legacy",
            "kind": "update",
            "skills": ["alpha"],
            "startedAtEpochMs": 1,
            "snapshotPaths": []
        }"#;
        fs::write(store.path(), legacy).unwrap();

        let report = store.inspect().unwrap();
        assert_eq!(report.lock.path, paths.lock_path().display().to_string());
        assert_eq!(report.lock.status, crate::env::LockStatus::Corrupt);
    }

    #[test]
    fn marker_and_report_carry_the_scope_that_started_the_mutation() {
        let (_tmp, _paths, store) = fixture();
        let mut record = mutation(&["alpha"]);
        record.scope = crate::scope::ScopeId::project(uuid::Uuid::new_v4());
        store.begin(&record).unwrap();

        let report = store.inspect().unwrap();
        assert_eq!(report.scope, Some(record.scope.clone()));

        // A legacy marker without a `scope` field still parses as global.
        let legacy = r#"{
            "taskId": "task-legacy",
            "kind": "update",
            "skills": ["alpha"],
            "startedAtEpochMs": 1,
            "snapshotPaths": []
        }"#;
        fs::write(store.path(), legacy).unwrap();
        let report = store.inspect().unwrap();
        assert_eq!(report.scope, Some(crate::scope::ScopeId::Global));
    }

    #[test]
    fn kind_labels_are_chinese() {
        assert_eq!(MutationKind::Install.label(), "安装");
        assert_eq!(MutationKind::Update.label(), "更新");
        assert_eq!(MutationKind::Uninstall.label(), "卸载");
    }
}
