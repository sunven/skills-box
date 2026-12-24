use super::*;
use super::super::UpdateAction;
use std::fs;
use std::io::Write as _;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;

use tokio::sync::{Notify, mpsc};

use crate::baseline::BaselineStore;
use crate::cli::CliRuntime;
use crate::marketplace::MarketplaceSource;
use crate::marketplace::provider::{Detail, Summary};
use crate::process::{CancelToken, CommandSpec, ExecError, ExecOutput, ProcessExecutor};
use crate::tasks::manager::{FinishOutcome, TaskAction, TaskEnvelope, TaskPhase, TaskSkillStatus};
use crate::tasks::session::{self, SessionContext};

const OLD: &str = "---\nname: sample\n---\nOld release\n";
const RELEASE: &str = "---\nname: sample\n---\nConfirmed release\n";
const GIT_LOCAL: &str = "---\nname: alpha\n---\nlocal\n";
const GIT_TARGET: &str = "---\nname: alpha\n---\ntarget\n";
const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

struct TestClock {
    now: AtomicU64,
}

impl TestClock {
    fn advance(&self, ms: u64) {
        self.now.fetch_add(ms, Ordering::SeqCst);
    }
}

struct TestRuntime {
    paths: AppPaths,
    available: AtomicBool,
    calls: AtomicUsize,
}

#[async_trait::async_trait]
impl CliRuntimeProvider for TestRuntime {
    async fn cli_runtime(&self) -> Result<CliRuntime, AppError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if !self.available.load(Ordering::SeqCst) {
            return Err(AppError::env_node_missing("test runtime unavailable"));
        }
        Ok(CliRuntime {
            npx_path: "/fake/bin/npx".into(),
            node_dir: "/fake/bin".into(),
            git_dir: None,
            cwd: self.paths.cli_cwd(),
            home: self.paths.home().into(),
            env: Default::default(),
            pinned_version: "test".into(),
        })
    }
}

struct TestProbe {
    paths: AppPaths,
    skillhub_runtime: Mutex<Result<runtime::Runtime, AppError>>,
    latest: Mutex<String>,
    target: Mutex<ClawhubInstallTarget>,
    markdown: Mutex<String>,
    releases: Mutex<Vec<String>>,
    probes: AtomicUsize,
    staged_paths: Mutex<Vec<PathBuf>>,
    stage_runs: AtomicUsize,
    pause_stage: AtomicBool,
    stage_entered: Notify,
    stage_release: Notify,
    staged_content: Mutex<String>,
}

impl TestProbe {
    fn new(paths: AppPaths) -> Self {
        Self {
            paths,
            skillhub_runtime: Mutex::new(Ok(runtime::Runtime {
                program: "/fake/skillhub".into(),
                env: Default::default(),
            })),
            latest: Mutex::new("2.0.0".into()),
            target: Mutex::new(ClawhubInstallTarget::Archive("2.0.0".into())),
            markdown: Mutex::new(RELEASE.into()),
            releases: Mutex::new(Vec::new()),
            probes: AtomicUsize::new(0),
            staged_paths: Mutex::new(Vec::new()),
            stage_runs: AtomicUsize::new(0),
            pause_stage: AtomicBool::new(false),
            stage_entered: Notify::new(),
            stage_release: Notify::new(),
            staged_content: Mutex::new(RELEASE.into()),
        }
    }
}

#[async_trait::async_trait]
impl SourceProbe for TestProbe {
    async fn skillhub_runtime(&self) -> Result<runtime::Runtime, AppError> {
        self.probes.fetch_add(1, Ordering::SeqCst);
        self.skillhub_runtime.lock().unwrap().clone()
    }

    async fn skillhub_detail(&self, coordinate: &Coordinate) -> Result<Detail, AppError> {
        Ok(Detail {
            summary: Summary {
                coordinate: coordinate.clone(),
                name: "sample".into(),
                publisher: "owner".into(),
                description: "test".into(),
                version: self.latest.lock().unwrap().clone(),
                official_url: coordinate.url(),
                stars: None,
                downloads: None,
            },
            original_name: Some("sample".into()),
            markdown: self.markdown.lock().unwrap().clone(),
            install_error: None,
            requirements: vec![],
        })
    }

    async fn skillhub_release(&self, _: &Coordinate, version: &str) -> Result<String, AppError> {
        self.releases.lock().unwrap().push(version.into());
        Ok(self.markdown.lock().unwrap().clone())
    }

    async fn clawhub_update_plan(
        &self,
        name: &str,
        record: &Installation,
        layout: &ScopeLayout,
        targets: Vec<crate::tasks::install::InstallTarget>,
    ) -> Result<crate::tasks::marketplace::clawhub::Plan, AppError> {
        Ok(crate::tasks::marketplace::clawhub::Plan {
            publication: crate::tasks::publication::Plan {
                name: name.to_string(),
                coordinate: record.coordinate.clone(),
                layout: layout.clone(),
                targets,
                previous: Some(record.clone()),
                previous_paths: Some(crate::tasks::uninstall::plan_uninstall(
                    &self.paths,
                    layout,
                    &layout.scope.skill_id(name),
                )?),
                previous_fingerprint: Some(
                    crate::baseline::fingerprint_folder(&layout.canonical_dir.join(name))
                        .unwrap()
                        .content_hash,
                ),
            },
            version: self.latest.lock().unwrap().clone(),
            canonical_url: record.coordinate.url(),
            staged: None,
            github: match &*self.target.lock().unwrap() {
                ClawhubInstallTarget::Github(reference) => Some(reference.clone()),
                _ => None,
            },
            created_at: 1_000_000,
        })
    }

    async fn clawhub_target(&self, _: &Coordinate) -> Result<ClawhubInstallTarget, AppError> {
        Ok(self.target.lock().unwrap().clone())
    }

    async fn stage_clawhub(
        &self,
        _: &Coordinate,
        _: &ClawhubInstallTarget,
    ) -> Result<StagedPackage, AppError> {
        self.stage_runs.fetch_add(1, Ordering::SeqCst);
        let folder = tempfile::tempdir().unwrap();
        fs::write(
            folder.path().join("SKILL.md"),
            self.staged_content.lock().unwrap().as_str(),
        )
        .unwrap();
        let staged = StagedPackage::from_folder(folder.path())?;
        self.staged_paths.lock().unwrap().push(staged.path().into());
        self.stage_entered.notify_one();
        if self.pause_stage.load(Ordering::SeqCst) {
            self.stage_release.notified().await;
        }
        Ok(staged)
    }
}

struct FakeExecutor {
    on_cli: Arc<dyn Fn(&CommandSpec) + Send + Sync>,
    fail_cli: AtomicBool,
    skillhub_runs: Arc<AtomicUsize>,
}

impl FakeExecutor {
    fn new(on_cli: impl Fn(&CommandSpec) + Send + Sync + 'static) -> Self {
        Self {
            on_cli: Arc::new(on_cli),
            fail_cli: AtomicBool::new(false),
            skillhub_runs: Arc::new(AtomicUsize::new(0)),
        }
    }
}

#[async_trait::async_trait]
impl ProcessExecutor for FakeExecutor {
    async fn run(&self, spec: CommandSpec, _: CancelToken) -> Result<ExecOutput, ExecError> {
        if spec.program == std::path::PathBuf::from("/fake/skillhub") {
            self.skillhub_runs.fetch_add(1, Ordering::SeqCst);
            let stage = PathBuf::from(
                &spec.args[spec.args.iter().position(|arg| arg == "--dir").unwrap() + 1],
            );
            let root = stage.join("@owner/sample");
            fs::create_dir_all(&root).unwrap();
            fs::write(root.join("SKILL.md"), RELEASE).unwrap();
            fs::write(
                stage.join(".skills_store_lock.json"),
                serde_json::json!({"skills":{"@owner/sample":{"zip_url":"https://api.skillhub.cn/api/v1/download?slug=sample&namespace=owner&version=2.0.0"}}})
                    .to_string(),
            )
            .unwrap();
            return Ok(ExecOutput {
                code: Some(0),
                signal: None,
                stdout: serde_json::json!({"success":true,"slug":"@owner/sample","targetDir":root})
                    .to_string(),
                stderr: String::new(),
                duration: Duration::ZERO,
            });
        }
        (self.on_cli)(&spec);
        let ok = !self.fail_cli.load(Ordering::SeqCst);
        let stdout = serde_json::json!([{
            "name": "alpha",
            "status": if ok { "installed" } else { "failed" },
            "error": if ok { serde_json::Value::Null } else { serde_json::Value::String("simulated failure".into()) },
            "source": "acme/skills",
            "ref": COMMIT,
            "hash": "1".repeat(64),
            "path": "",
            "scope": "global",
            "agents": [],
            "mode": "symlink",
            "security": null
        }])
        .to_string();
        Ok(ExecOutput {
            code: Some(if ok { 0 } else { 1 }),
            signal: None,
            stdout,
            stderr: String::new(),
            duration: Duration::ZERO,
        })
    }
}

struct GitArchiveClient {
    raw: Vec<u8>,
}

#[async_trait::async_trait]
impl ArchiveClient for GitArchiveClient {
    async fn latest_commit(
        &self,
        _: &str,
        _: Option<&str>,
    ) -> Result<String, crate::update::github::GitHubFetchError> {
        Ok(COMMIT.to_string())
    }

    async fn download_archive(&self, _: &str, _: &str) -> Result<Vec<u8>, crate::update::github::GitHubFetchError> {
        Ok(self.raw.clone())
    }
}

fn tar_of(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut builder = tar::Builder::new(Vec::new());
    for (path, content) in files {
        let mut header = tar::Header::new_gnu();
        header.set_size(content.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        builder
            .append_data(
                &mut header,
                format!("repo-sha/{path}"),
                std::io::Cursor::new(*content),
            )
            .unwrap();
    }
    let raw = builder.into_inner().unwrap();
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(&raw).unwrap();
    encoder.finish().unwrap()
}

fn git_tar() -> Vec<u8> {
    tar_of(&[
        ("skills/alpha/SKILL.md", GIT_TARGET.as_bytes()),
        ("skills/alpha/scripts/new.sh", b"#!/bin/sh\necho new\n"),
    ])
}

fn write_git_target(canonical: &Path) {
    fs::write(canonical.join("SKILL.md"), GIT_TARGET).unwrap();
    fs::create_dir_all(canonical.join("scripts")).unwrap();
    fs::write(canonical.join("scripts/new.sh"), b"#!/bin/sh\necho new\n").unwrap();
}

fn set_lock_ref(lock_path: &Path, reference: Option<&str>) {
    let raw = fs::read_to_string(lock_path).unwrap();
    let mut value: serde_json::Value = serde_json::from_str(&raw).unwrap();
    match reference {
        Some(reference) => {
            value["skills"]["alpha"]["ref"] = serde_json::Value::String(reference.to_string());
        }
        None => {
            value["skills"]["alpha"].as_object_mut().unwrap().remove("ref");
        }
    }
    fs::write(lock_path, value.to_string()).unwrap();
}

struct ModuleFixture {
    _tmp: tempfile::TempDir,
    paths: AppPaths,
    layout: ScopeLayout,
    probe: Arc<TestProbe>,
    git: Arc<TestRuntime>,
    clock: Arc<TestClock>,
    skillhub_stage_runs: Arc<AtomicUsize>,
    targets: UpdateTargets,
}

impl ModuleFixture {
    fn marketplace(source: MarketplaceSource) -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let root = crate::fsutil::canonicalize(tmp.path()).unwrap();
        let paths = AppPaths::new(root.join("home"), root.join("data"));
        paths.ensure_dirs().unwrap();
        fs::create_dir_all(paths.canonical_skills_dir().join("sample")).unwrap();
        fs::write(paths.canonical_skills_dir().join("sample/SKILL.md"), OLD).unwrap();
        let coordinate = Coordinate {
            source,
            namespace: "owner".into(),
            slug: "sample".into(),
        };
        let mut records = Records::default();
        records.skills.insert(
            "sample".into(),
            Installation::fixture("sample", coordinate, "1.0.0"),
        );
        records.save(&paths.lock_path()).unwrap();
        let layout = ScopeLayout::global(&paths, vec![]);
        Self::build(tmp, paths, layout, None)
    }

    fn git_global(ref_value: Option<&str>) -> Self {
        Self::git_scope(ref_value, false, 3)
    }

    fn git_scope(ref_value: Option<&str>, project: bool, lock_version: u64) -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let root = crate::fsutil::canonicalize(tmp.path()).unwrap();
        let paths = AppPaths::new(root.join("home"), root.join("data"));
        paths.ensure_dirs().unwrap();
        let (canonical, layout) = if project {
            let project_root = root.join("repo-project");
            fs::create_dir_all(project_root.join(".agents/skills/alpha")).unwrap();
            let registry = crate::projects::ProjectRegistry::new(paths.clone());
            let project = registry.add(project_root.to_str().unwrap()).unwrap().project;
            let layout = ScopeLayout::project(&paths, project);
            (layout.canonical_dir.join("alpha"), layout)
        } else {
            let canonical = paths.canonical_skills_dir().join("alpha");
            fs::create_dir_all(&canonical).unwrap();
            (canonical, ScopeLayout::global(&paths, vec![]))
        };
        fs::write(canonical.join("SKILL.md"), GIT_LOCAL).unwrap();
        let mut entry = serde_json::json!({
            "source": "acme/skills",
            "sourceType": "github",
            "sourceUrl": "https://github.com/acme/skills.git",
            "skillPath": "skills/alpha/SKILL.md"
        });
        if let Some(reference) = ref_value {
            entry["ref"] = serde_json::Value::String(reference.to_string());
        }
        if project {
            entry["computedHash"] = serde_json::Value::String("a".repeat(64));
        } else {
            entry["skillFolderHash"] = serde_json::Value::String("0".repeat(40));
            entry["installedAt"] = serde_json::Value::String("2026-01-01T00:00:00.000Z".into());
            entry["updatedAt"] = serde_json::Value::String("2026-01-01T00:00:00.000Z".into());
        }
        fs::write(
            &layout.lock_path,
            serde_json::json!({"version": lock_version, "skills": {"alpha": entry}})
                .to_string(),
        )
        .unwrap();
        if !project {
            BaselineStore::new(&paths)
                .record_from_dir("alpha", &canonical, true)
                .unwrap();
        }
        Self::build(tmp, paths, layout, Some(canonical))
    }

    fn build(
        tmp: tempfile::TempDir,
        paths: AppPaths,
        layout: ScopeLayout,
        git_canonical: Option<PathBuf>,
    ) -> Self {
        let probe = Arc::new(TestProbe::new(paths.clone()));
        let git = Arc::new(TestRuntime {
            paths: paths.clone(),
            available: AtomicBool::new(true),
            calls: AtomicUsize::new(0),
        });
        let clock = Arc::new(TestClock {
            now: AtomicU64::new(1_000_000),
        });
        let now: Arc<dyn Fn() -> u64 + Send + Sync> = {
            let clock = clock.clone();
            Arc::new(move || clock.now.load(Ordering::SeqCst))
        };
        let (executor, skillhub_stage_runs): (Arc<dyn ProcessExecutor>, Arc<AtomicUsize>) =
            match git_canonical {
                Some(canonical) => {
                    let lock_path = layout.lock_path.clone();
                    let executor = Arc::new(FakeExecutor::new(move |_spec| {
                        write_git_target(&canonical);
                        set_lock_ref(&lock_path, Some(COMMIT));
                    }));
                    let runs = executor.skillhub_runs.clone();
                    (executor, runs)
                }
                None => {
                    let executor = Arc::new(FakeExecutor::new(|_| {}));
                    let runs = executor.skillhub_runs.clone();
                    (executor, runs)
                }
            };
        let archive = Arc::new(GitArchiveClient { raw: git_tar() });
        let targets = UpdateTargets {
            paths: paths.clone(),
            runtime: git.clone(),
            executor,
            archive,
            probe: probe.clone(),
            now,
            handles: Arc::new(Mutex::new(HashMap::new())),
            seq_counter: Arc::new(AtomicU64::new(0)),
        };
        Self {
            _tmp: tmp,
            paths,
            layout,
            probe,
            git,
            clock,
            skillhub_stage_runs,
            targets,
        }
    }

    async fn tracking_preview(&self, names: &[&str]) -> CliCommandPreview {
        self.targets
            .preview(
                self.layout.clone(),
                names.iter().map(|s| s.to_string()).collect(),
            )
            .await
            .unwrap()
    }

    fn unchanged_git(&self) {
        assert_eq!(
            fs::read_to_string(self.layout.canonical_dir.join("alpha/SKILL.md")).unwrap(),
            GIT_LOCAL
        );
    }

    fn unchanged_market(&self) {
        assert_eq!(
            fs::read_to_string(self.paths.canonical_skills_dir().join("sample/SKILL.md")).unwrap(),
            OLD
        );
        assert_eq!(fs::read_dir(self.paths.backups_dir()).unwrap().count(), 0);
    }

    async fn run_bound_session(&self, bound: &BoundUpdate, cancelled: bool) -> FinishOutcome {
        let cancel = CancelToken::new();
        if cancelled {
            cancel.cancel();
        }
        let context = SessionContext {
            task_id: "target-test".into(),
            sink: Arc::new(|_| {}),
            cancel,
            envelope: TaskEnvelope {
                action: TaskAction::Update,
                scope: self.layout.scope.clone(),
                started_at: 0,
            },
            runtime: self.git.clone(),
            executor: self.targets.executor.clone(),
            record_snapshot: Arc::new(|_| {}),
            set_cancellable: Arc::new(|_| {}),
            expected_commands: Some(bound.expected_commands.clone()),
        };
        session::run(
            context,
            UpdateAction::new(self.paths.clone(), self.layout.clone(), Duration::from_secs(5)),
            bound.plan.clone(),
        )
        .await
    }

    async fn execute_market(&self, preview_id: &str, skill: &str, cancelled: bool) -> FinishOutcome {
        let names = vec![skill.to_string()];
        let prepared = self
            .targets
            .prepare_start(&self.layout.scope, &names, preview_id)
            .await
            .unwrap();
        let bound = self.targets.bind(prepared, &self.paths, &self.layout).unwrap();
        self.targets.registered(Some(preview_id), Ok(())).unwrap();
        let outcome = self.run_bound_session(&bound, cancelled).await;
        drop(bound);
        outcome
    }
}

// ---------------------------------------------------------------------------
// Marketplace Tracking & Pinned lifecycles
// ---------------------------------------------------------------------------

#[tokio::test]
async fn tracking_skillhub_executes_confirmed_release_and_consumes_handle() {
    let f = ModuleFixture::marketplace(MarketplaceSource::Skillhub);
    let preview = f.tracking_preview(&["sample"]).await;
    assert!(preview.entries[0].command.is_some());
    *f.probe.latest.lock().unwrap() = "3.0.0".into();
    let outcome = f.execute_market(&preview.id, "sample", false).await;
    let FinishOutcome::Completed(result, _) = outcome else {
        panic!("expected completion")
    };
    assert_eq!(result.skills[0].status, TaskSkillStatus::Updated);
    assert_eq!(
        Records::read(&f.paths.lock_path()).unwrap().skills["sample"].version,
        "2.0.0"
    );
    assert_eq!(
        fs::read_to_string(f.layout.canonical_dir.join("sample/SKILL.md")).unwrap(),
        RELEASE
    );
    assert_eq!(*f.probe.releases.lock().unwrap(), vec!["2.0.0"]);
    assert_eq!(f.git.calls.load(Ordering::SeqCst), 0);
    assert!(matches!(
        f.targets
            .prepare_start(&f.layout.scope, &["sample".into()], &preview.id)
            .await,
        Err(StartPrepFailure::Drift)
    ));
}

#[tokio::test]
async fn tracking_clawhub_stages_at_start_without_cli_probes() {
    let f = ModuleFixture::marketplace(MarketplaceSource::Clawhub);
    let preview = f.tracking_preview(&["sample"]).await;
    assert!(preview.entries[0].command.is_none());
    assert!(f.probe.staged_paths.lock().unwrap().is_empty());
    let outcome = f.execute_market(&preview.id, "sample", false).await;
    let FinishOutcome::Completed(result, _) = outcome else {
        panic!("expected completion")
    };
    assert_eq!(result.skills[0].status, TaskSkillStatus::Updated);
    assert_eq!(
        Records::read(&f.paths.lock_path()).unwrap().skills["sample"].version,
        "2.0.0"
    );
    assert_eq!(f.probe.probes.load(Ordering::SeqCst), 0);
    assert_eq!(f.git.calls.load(Ordering::SeqCst), 0);
    assert!(
        f.probe
            .staged_paths
            .lock()
            .unwrap()
            .iter()
            .all(|path| !path.exists())
    );
}

#[tokio::test]
async fn tracking_skillhub_drift_invalidates_handle_and_requires_fresh_preview() {
    for change_program in [false, true] {
        let f = ModuleFixture::marketplace(MarketplaceSource::Skillhub);
        let preview = f.tracking_preview(&["sample"]).await;
        if change_program {
            f.probe.skillhub_runtime.lock().unwrap().as_mut().unwrap().program =
                "/changed/skillhub".into();
        } else {
            *f.probe.markdown.lock().unwrap() = "changed content".into();
        }
        let prepared = f
            .targets
            .prepare_start(&f.layout.scope, &["sample".into()], &preview.id)
            .await;
        assert!(matches!(prepared, Err(StartPrepFailure::Drift)));
        f.unchanged_market();
        f.probe.skillhub_runtime.lock().unwrap().as_mut().unwrap().program =
            "/fake/skillhub".into();
        *f.probe.markdown.lock().unwrap() = RELEASE.into();
        assert!(matches!(
            f.targets
                .prepare_start(&f.layout.scope, &["sample".into()], &preview.id)
                .await,
            Err(StartPrepFailure::Drift)
        ));
    }
}

#[tokio::test]
async fn handle_ttl_boundaries_and_expiry_cleanup() {
    let f = ModuleFixture::marketplace(MarketplaceSource::Clawhub);
    let preview = f.tracking_preview(&["sample"]).await;
    f.clock.advance(899_999);
    let prepared = f
        .targets
        .prepare_start(&f.layout.scope, &["sample".into()], &preview.id)
        .await
        .unwrap();
    let staged_path = f.probe.staged_paths.lock().unwrap()[0].clone();
    assert!(staged_path.exists());
    drop(prepared);
    assert!(!staged_path.exists());

    f.clock.advance(1); // 900_000 ms inclusive boundary.
    assert!(f
        .targets
        .prepare_start(&f.layout.scope, &["sample".into()], &preview.id)
        .await
        .is_ok());

    f.clock.advance(1); // 900_001 ms -> expired.
    assert!(matches!(
        f.targets
            .prepare_start(&f.layout.scope, &["sample".into()], &preview.id)
            .await,
        Err(StartPrepFailure::Expired)
    ));
    f.unchanged_market();
}

#[tokio::test]
async fn pinned_change_preview_ttl_starts_at_its_own_completion_not_base_open() {
    let f = ModuleFixture::marketplace(MarketplaceSource::Clawhub);
    let base = f.tracking_preview(&["sample"]).await;
    f.clock.advance(14 * 60 * 1000);
    let changes = f
        .targets
        .preview_changes(f.layout.clone(), "sample", &base.id)
        .await
        .unwrap();
    f.clock.advance(5 * 60 * 1000); // 19 min since base, 5 min since Pinned handle.
    let names = ["sample".to_string()];
    let prepared = f
        .targets
        .prepare_start(&f.layout.scope, &names, &changes.command_preview.id)
        .await
        .expect("TTL measured from Pinned handle completion");
    assert!(f.targets.bind(prepared, &f.paths, &f.layout).is_ok());
}

#[tokio::test]
async fn local_and_record_drift_reject_bind_as_drift_without_backup_or_batch_codes() {
    for source in [MarketplaceSource::Skillhub, MarketplaceSource::Clawhub] {
        let f = ModuleFixture::marketplace(source);
        let preview = f.tracking_preview(&["sample"]).await;
        fs::write(f.layout.canonical_dir.join("sample/SKILL.md"), "local edit").unwrap();
        let prepared = f
            .targets
            .prepare_start(&f.layout.scope, &["sample".into()], &preview.id)
            .await
            .unwrap();
        assert!(matches!(
            f.targets.bind(prepared, &f.paths, &f.layout),
            Err(BindFailure::Drift)
        ));
        assert_eq!(
            fs::read_to_string(f.layout.canonical_dir.join("sample/SKILL.md")).unwrap(),
            "local edit"
        );
        assert_eq!(fs::read_dir(f.paths.backups_dir()).unwrap().count(), 0);

        let f2 = ModuleFixture::marketplace(source);
        let preview2 = f2.tracking_preview(&["sample"]).await;
        let mut records = Records::read(&f2.layout.lock_path).unwrap();
        records.skills.get_mut("sample").unwrap().version = "1.1.0".into();
        records.save(&f2.layout.lock_path).unwrap();
        let prepared2 = f2
            .targets
            .prepare_start(&f2.layout.scope, &["sample".into()], &preview2.id)
            .await
            .unwrap();
        assert!(matches!(
            f2.targets.bind(prepared2, &f2.paths, &f2.layout),
            Err(BindFailure::Drift)
        ));
        f2.unchanged_market();
    }
}

#[tokio::test]
async fn staging_integrity_failure_maps_to_verify_failed() {
    let f = ModuleFixture::marketplace(MarketplaceSource::Clawhub);
    let base = f.tracking_preview(&["sample"]).await;
    let changes = f
        .targets
        .preview_changes(f.layout.clone(), "sample", &base.id)
        .await
        .unwrap();
    let stage = f.probe.staged_paths.lock().unwrap()[0].clone();
    assert!(stage.exists());
    fs::rename(&stage, stage.with_file_name("moved-away-stage")).unwrap();
    let names = ["sample".to_string()];
    let prepared = f
        .targets
        .prepare_start(&f.layout.scope, &names, &changes.command_preview.id)
        .await
        .unwrap();
    match f.targets.bind(prepared, &f.paths, &f.layout) {
        Err(BindFailure::StagingInvalid(error)) => {
            assert_eq!(error.code, ErrorCode::VerifyFailed)
        }
        other => panic!("expected StagingInvalid, got {:?}", other.map(|_| ())),
    }
}

#[tokio::test]
async fn registration_outcome_controls_consumption_and_bound_arc_keeps_stage_alive() {
    let f = ModuleFixture::marketplace(MarketplaceSource::Skillhub);
    let preview = f.tracking_preview(&["sample"]).await;
    let names = ["sample".to_string()];
    let prepared1 = f
        .targets
        .prepare_start(&f.layout.scope, &names, &preview.id)
        .await
        .unwrap();
    let bound1 = f.targets.bind(prepared1, &f.paths, &f.layout).unwrap();
    let failed: Result<(), _> = f.targets.registered(Some(&preview.id), Err(AppError::task_busy()));
    assert!(failed.is_err());
    drop(bound1);
    assert!(f
        .targets
        .prepare_start(&f.layout.scope, &names, &preview.id)
        .await
        .is_ok());

    let prepared2 = f
        .targets
        .prepare_start(&f.layout.scope, &names, &preview.id)
        .await
        .unwrap();
    let bound2 = f.targets.bind(prepared2, &f.paths, &f.layout).unwrap();
    let stage = match bound2.plan.items[0].target.skillhub_plan() {
        Some(plan) => plan.stage.path().to_path_buf(),
        None => unreachable!(),
    };
    f.targets.registered(Some(&preview.id), Ok(())).unwrap();
    assert!(stage.is_dir(), "bound plan still owns staged Arc");
    assert!(matches!(
        f.targets
            .prepare_start(&f.layout.scope, &names, &preview.id)
            .await,
        Err(StartPrepFailure::Drift)
    ));
    drop(bound2);
    assert!(!stage.exists());
}

#[tokio::test]
async fn capacity_evicts_only_oldest_entry_and_keeps_unrelated_handles() {
    let f = ModuleFixture::marketplace(MarketplaceSource::Skillhub);
    let first = f.tracking_preview(&["sample"]).await;
    let held = f
        .targets
        .prepare_start(&f.layout.scope, &["sample".into()], &first.id)
        .await
        .unwrap();
    let first_stage = {
        let handles = f.targets.lock_handles();
        match &handles.get(&first.id).unwrap().plan {
            HandlePlan::Tracking(plan) => match plan.items[0].prepared_target.as_ref().unwrap() {
                UpdateTarget::Tracking(TrackingTarget::SkillHub(p)) => p.stage.path().to_path_buf(),
                _ => unreachable!(),
            },
            _ => unreachable!(),
        }
    };
    let mut others = Vec::new();
    for _ in 1..MAX_HANDLES {
        f.clock.advance(1);
        others.push(f.tracking_preview(&["sample"]).await.id);
    }
    f.clock.advance(1);
    let _newest = f.tracking_preview(&["sample"]).await;
    assert_eq!(f.targets.lock_handles().len(), MAX_HANDLES);
    assert!(first_stage.exists(), "held PreparedStart keeps staging alive");
    assert!(
        others.iter().any(|id| f.targets.lock_handles().contains_key(id)),
        "unrelated handles survive capacity eviction"
    );
    drop(held);
    assert!(!first_stage.exists());
}

#[tokio::test]
async fn repreparing_pinned_for_same_skill_releases_previous_staging_directory() {
    let f = ModuleFixture::marketplace(MarketplaceSource::Clawhub);
    let base1 = f.tracking_preview(&["sample"]).await;
    let pinned1 = f
        .targets
        .preview_changes(f.layout.clone(), "sample", &base1.id)
        .await
        .unwrap();
    let stage1 = f.probe.staged_paths.lock().unwrap()[0].clone();
    assert!(stage1.exists());
    let base2 = f.tracking_preview(&["sample"]).await;
    let pinned2 = f
        .targets
        .preview_changes(f.layout.clone(), "sample", &base2.id)
        .await
        .unwrap();
    assert_ne!(pinned1.command_preview.id, pinned2.command_preview.id);
    assert!(!stage1.exists(), "old Pinned staging released on re-prepare");
    let stage2 = f.probe.staged_paths.lock().unwrap()[1].clone();
    assert!(stage2.exists(), "new Pinned staging retained");
}

#[tokio::test]
async fn dropping_paused_clawhub_start_future_cleans_in_progress_stage() {
    let f = ModuleFixture::marketplace(MarketplaceSource::Clawhub);
    let preview = f.tracking_preview(&["sample"]).await;
    f.probe.pause_stage.store(true, Ordering::SeqCst);
    let targets = f.targets.clone();
    let scope = f.layout.scope.clone();
    let id = preview.id.clone();
    let request = tokio::spawn(async move {
        targets.prepare_start(&scope, &["sample".into()], &id).await
    });
    tokio::time::timeout(Duration::from_secs(3), f.probe.stage_entered.notified())
        .await
        .unwrap();
    let stage = f.probe.staged_paths.lock().unwrap()[0].clone();
    assert!(stage.exists());
    request.abort();
    assert!(request.await.err().unwrap().is_cancelled());
    assert!(!stage.exists());
    f.probe.pause_stage.store(false, Ordering::SeqCst);
    f.unchanged_market();
}

#[tokio::test]
async fn cancelled_and_failed_sessions_keep_confirmation_consumed_and_release_staging() {
    let f = ModuleFixture::marketplace(MarketplaceSource::Skillhub);
    let preview = f.tracking_preview(&["sample"]).await;
    assert!(matches!(
        f.execute_market(&preview.id, "sample", true).await,
        FinishOutcome::Cancelled
    ));
    assert!(f
        .probe
        .staged_paths
        .lock()
        .unwrap()
        .iter()
        .all(|p| !p.exists()));
    f.unchanged_market();

    let f2 = ModuleFixture::marketplace(MarketplaceSource::Skillhub);
    let preview2 = f2.tracking_preview(&["sample"]).await;
    let names = ["sample".to_string()];
    let prepared = f2
        .targets
        .prepare_start(&f2.layout.scope, &names, &preview2.id)
        .await
        .unwrap();
    let bound = f2.targets.bind(prepared, &f2.paths, &f2.layout).unwrap();
    f2.targets.registered(Some(&preview2.id), Ok(())).unwrap();
    let bad_executor: Arc<dyn ProcessExecutor> = f2.targets.executor.clone();
    let context = SessionContext {
        task_id: "bad-stage".into(),
        sink: Arc::new(|_| {}),
        cancel: CancelToken::new(),
        envelope: TaskEnvelope {
            action: TaskAction::Update,
            scope: f2.layout.scope.clone(),
            started_at: 0,
        },
        runtime: f2.git.clone(),
        executor: bad_executor,
        record_snapshot: Arc::new(|_| {}),
        set_cancellable: Arc::new(|_| {}),
        expected_commands: Some(bound.expected_commands.clone()),
    };
    // `FakeExecutor` handles SkillHub successfully; force mismatch expected_commands to test failure release:
    let outcome = session::run(
        {
            let mut ctx = context;
            ctx.expected_commands = Some(vec!["different command".into()]);
            ctx
        },
        UpdateAction::new(f2.paths.clone(), f2.layout.clone(), Duration::from_secs(5)),
        bound.plan.clone(),
    )
    .await;
    assert!(matches!(outcome, FinishOutcome::Failed(_)));
    drop(bound);
    assert!(f2
        .probe
        .staged_paths
        .lock()
        .unwrap()
        .iter()
        .all(|p| !p.exists()));
}

#[tokio::test]
async fn clawhub_github_reference_drift_rejects_before_download() {
    use crate::marketplace::clawhub::github::GithubReference;
    let reference = GithubReference {
        repo: "owner/repo".into(),
        path: "skills/sample".into(),
        commit: "a".repeat(40),
        content_hash: "b".repeat(64),
    };
    for field in ["repo", "path", "commit", "content_hash", "class"] {
        let f = ModuleFixture::marketplace(MarketplaceSource::Clawhub);
        *f.probe.target.lock().unwrap() = ClawhubInstallTarget::Github(reference.clone());
        let preview = f.tracking_preview(&["sample"]).await;
        let mut changed = reference.clone();
        match field {
            "repo" => changed.repo = "owner/other".into(),
            "path" => changed.path = "skills/other".into(),
            "commit" => changed.commit = "c".repeat(40),
            "content_hash" => changed.content_hash = "d".repeat(64),
            _ => {}
        }
        *f.probe.target.lock().unwrap() = if field == "class" {
            ClawhubInstallTarget::Archive("2.0.0".into())
        } else {
            ClawhubInstallTarget::Github(changed)
        };
        assert!(matches!(
            f.targets
                .prepare_start(&f.layout.scope, &["sample".into()], &preview.id)
                .await,
            Err(StartPrepFailure::Drift)
        ));
        assert!(f.probe.staged_paths.lock().unwrap().is_empty());
        f.unchanged_market();
    }
}

#[tokio::test]
async fn unknown_and_consumed_handles_reject_identically_for_git_and_marketplace() {
    for git in [false, true] {
        let f = if git {
            ModuleFixture::git_global(Some("main"))
        } else {
            ModuleFixture::marketplace(MarketplaceSource::Clawhub)
        };
        let name = if git { "alpha" } else { "sample" };
        assert!(matches!(
            f.targets
                .prepare_start(&f.layout.scope, &[name.into()], "nonexistent-handle")
                .await,
            Err(StartPrepFailure::Drift)
        ));
        let preview = f.tracking_preview(&[name]).await;
        f.targets.registered(Some(&preview.id), Ok(())).unwrap();
        assert!(matches!(
            f.targets
                .prepare_start(&f.layout.scope, &[name.into()], &preview.id)
                .await,
            Err(StartPrepFailure::Drift)
        ));
    }
}

#[tokio::test]
async fn confirmed_preview_skips_stay_skipped_even_if_runtime_recovers() {
    let f = ModuleFixture::marketplace(MarketplaceSource::Skillhub);
    let dir = f.layout.canonical_dir.join("git-skill");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("SKILL.md"), "---\nname: git-skill\n---\nGit content\n").unwrap();
    fs::write(
        &f.layout.lock_path,
        serde_json::json!({"version":3,"skills":{"git-skill":{
            "source":"owner/repo", "sourceType":"github", "sourceUrl":"https://github.com/owner/repo.git",
            "skillPath":"skills/git-skill/SKILL.md", "skillFolderHash":"a".repeat(40), "installedAt":"now", "updatedAt":"now"
        }}})
        .to_string(),
    )
    .unwrap();
    let names = vec!["sample".to_string(), "git-skill".to_string()];
    f.git.available.store(false, Ordering::SeqCst);
    let preview = f.targets.preview(f.layout.clone(), names.clone()).await.unwrap();
    f.git.available.store(true, Ordering::SeqCst);
    let prepared = f
        .targets
        .prepare_start(&f.layout.scope, &names, &preview.id)
        .await
        .unwrap();
    let bound = f.targets.bind(prepared, &f.paths, &f.layout).unwrap();
    assert_eq!(bound.plan.skill_names(), vec!["sample"]);
}

#[tokio::test]
async fn skillhub_pinned_preview_stages_once_and_start_skips_remote_reobservation() {
    let f = ModuleFixture::marketplace(MarketplaceSource::Skillhub);
    let base = f.tracking_preview(&["sample"]).await;
    let changes = f
        .targets
        .preview_changes(f.layout.clone(), "sample", &base.id)
        .await
        .unwrap();
    assert_eq!(f.skillhub_stage_runs.load(Ordering::SeqCst), 1);
    assert!(changes.staging_command.as_deref().unwrap().contains("--dir"));
    assert_eq!(changes.evidence.kind, "skillhub");
    assert!(changes.command_preview.entries[0].command.is_none());
    assert_ne!(changes.command_preview.id, base.id);

    let probes_before = f.probe.probes.load(Ordering::SeqCst);
    *f.probe.skillhub_runtime.lock().unwrap() =
        Err(AppError::env_node_missing("runtime disappeared"));
    let names = ["sample".to_string()];
    let prepared = f
        .targets
        .prepare_start(&f.layout.scope, &names, &changes.command_preview.id)
        .await
        .unwrap();
    assert_eq!(f.probe.probes.load(Ordering::SeqCst), probes_before);
    assert!(f.probe.releases.lock().unwrap().is_empty());
    let bound = f.targets.bind(prepared, &f.paths, &f.layout).unwrap();
    assert_eq!(
        bound.plan.items[0].target.target_fingerprint(),
        Some(changes.target_fingerprint.as_str())
    );
}

#[tokio::test]
async fn clawhub_pinned_preview_reuses_staged_arc_without_redownload() {
    let f = ModuleFixture::marketplace(MarketplaceSource::Clawhub);
    let base = f.tracking_preview(&["sample"]).await;
    let changes = f
        .targets
        .preview_changes(f.layout.clone(), "sample", &base.id)
        .await
        .unwrap();
    assert_eq!(changes.evidence.kind, "clawhub");
    assert_eq!(f.probe.stage_runs.load(Ordering::SeqCst), 1);
    let stage = f.probe.staged_paths.lock().unwrap()[0].clone();
    assert!(stage.exists());
    let names = ["sample".to_string()];
    let prepared = f
        .targets
        .prepare_start(&f.layout.scope, &names, &changes.command_preview.id)
        .await
        .unwrap();
    let bound = f.targets.bind(prepared, &f.paths, &f.layout).unwrap();
    assert_eq!(f.probe.stage_runs.load(Ordering::SeqCst), 1);
    assert_eq!(
        bound.plan.items[0].target.target_fingerprint(),
        Some(changes.target_fingerprint.as_str())
    );
    assert!(stage.exists());
}

// ---------------------------------------------------------------------------
// Git Pinned target, Tracking ref restoration matrix, auto-update and TaskManager
// ---------------------------------------------------------------------------

#[tokio::test]
async fn git_pinned_projects_execution_command_without_rewriting_item_source() {
    let f = ModuleFixture::git_global(Some("main"));
    let base = f.tracking_preview(&["alpha"]).await;
    let changes = f
        .targets
        .preview_changes(f.layout.clone(), "alpha", &base.id)
        .await
        .unwrap();
    assert_eq!(changes.reference.as_deref(), Some("main"));
    assert!(!changes.source.contains(COMMIT));
    let pinned_cmd = changes.command_preview.entries[0].command.as_deref().unwrap();
    assert!(pinned_cmd.contains(&format!("acme/skills#{COMMIT}")));
}

#[tokio::test]
async fn git_pinned_restores_tracking_ref_matrix_across_locks_and_refs() {
    struct Case {
        project: bool,
        version: u64,
        initial_ref: Option<&'static str>,
    }
    let cases = [
        Case { project: false, version: 3, initial_ref: Some("main") },
        Case { project: true, version: 1, initial_ref: Some("main") },
        Case { project: true, version: 2, initial_ref: Some("main") },
        Case { project: true, version: 2, initial_ref: Some("v1.2.0") },
        Case { project: true, version: 1, initial_ref: None },
        Case { project: false, version: 3, initial_ref: None },
    ];
    for case in cases {
        let f = ModuleFixture::git_scope(case.initial_ref, case.project, case.version);
        let base = f.tracking_preview(&["alpha"]).await;
        let changes = f
            .targets
            .preview_changes(f.layout.clone(), "alpha", &base.id)
            .await
            .unwrap();
        let names = ["alpha".to_string()];
        let prepared = f
            .targets
            .prepare_start(&f.layout.scope, &names, &changes.command_preview.id)
            .await
            .unwrap();
        let bound = f.targets.bind(prepared, &f.paths, &f.layout).unwrap();
        let outcome = f.run_bound_session(&bound, false).await;
        drop(bound);
        let FinishOutcome::Completed(result, _) = outcome else {
            panic!("expected completed session");
        };
        assert_eq!(
            result.skills[0].status,
            TaskSkillStatus::Updated,
            "project={} version={} result={:?}",
            case.project,
            case.version,
            result.skills
        );
        let raw: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&f.layout.lock_path).unwrap()).unwrap();
        assert_eq!(raw["version"].as_u64(), Some(case.version));
        match case.initial_ref {
            Some(reference) => {
                assert_eq!(
                    raw["skills"]["alpha"]["ref"].as_str(),
                    Some(reference),
                    "tracking ref restored after CLI set commit"
                );
            }
            None => {
                assert!(
                    raw["skills"]["alpha"].get("ref").is_none(),
                    "default branch removes ref key rather than pinning commit"
                );
            }
        }
    }
}

#[tokio::test]
async fn git_pinned_restores_tracking_ref_even_when_target_verification_fails() {
    let f = ModuleFixture::git_global(Some("main"));
    let base = f.tracking_preview(&["alpha"]).await;
    let changes = f
        .targets
        .preview_changes(f.layout.clone(), "alpha", &base.id)
        .await
        .unwrap();
    let names = ["alpha".to_string()];
    let prepared = f
        .targets
        .prepare_start(&f.layout.scope, &names, &changes.command_preview.id)
        .await
        .unwrap();
    let mut bound = f.targets.bind(prepared, &f.paths, &f.layout).unwrap();
    if let UpdateTarget::Pinned(PinnedTarget::Git {
        target_fingerprint, ..
    }) = &mut bound.plan.items[0].target
    {
        *target_fingerprint = "0".repeat(64);
    }
    bound.plan.items[0].item.prepared_target = Some(bound.plan.items[0].target.clone());
    let outcome = f.run_bound_session(&bound, false).await;
    drop(bound);
    let FinishOutcome::Completed(result, _) = outcome else {
        panic!("expected completed session");
    };
    assert_eq!(result.skills[0].status, TaskSkillStatus::Failed);
    assert_eq!(
        result.skills[0].error.as_ref().unwrap().code,
        ErrorCode::VerifyFailed
    );
    let lock = crate::lock::LockFile::read(&f.layout.lock_path).unwrap();
    assert_eq!(lock.get("alpha").unwrap().reference.as_deref(), Some("main"));
}

#[tokio::test]
async fn tracking_git_rejects_lock_source_change_since_preview() {
    let f = ModuleFixture::git_global(Some("main"));
    let base = f.tracking_preview(&["alpha"]).await;
    let mut lock: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&f.layout.lock_path).unwrap()).unwrap();
    lock["skills"]["alpha"]["source"] = "owner/other".into();
    lock["skills"]["alpha"]["sourceUrl"] = "https://github.com/owner/other.git".into();
    fs::write(&f.layout.lock_path, lock.to_string()).unwrap();
    let prepared = f
        .targets
        .prepare_start(&f.layout.scope, &["alpha".into()], &base.id)
        .await
        .unwrap();
    assert!(matches!(
        f.targets.bind(prepared, &f.paths, &f.layout),
        Err(BindFailure::Drift)
    ));
    f.unchanged_git();
}

#[cfg(unix)]
#[tokio::test]
async fn restore_reference_io_failure_reports_failed_and_skips_baseline() {
    use std::os::unix::fs::PermissionsExt;

    let tmp = tempfile::tempdir().unwrap();
    let root = crate::fsutil::canonicalize(tmp.path()).unwrap();
    let paths = AppPaths::new(root.join("home"), root.join("data"));
    paths.ensure_dirs().unwrap();
    let canonical = paths.canonical_skills_dir().join("alpha");
    fs::create_dir_all(&canonical).unwrap();
    fs::write(canonical.join("SKILL.md"), GIT_LOCAL).unwrap();
    fs::write(
        paths.lock_path(),
        serde_json::json!({"version":3,"skills":{"alpha":{
            "source":"acme/skills","sourceType":"github","sourceUrl":"https://github.com/acme/skills.git",
            "ref":"main","skillPath":"skills/alpha/SKILL.md","skillFolderHash":"0".repeat(40),
            "installedAt":"now","updatedAt":"now"
        }}})
        .to_string(),
    )
    .unwrap();
    BaselineStore::new(&paths)
        .record_from_dir("alpha", &canonical, true)
        .unwrap();
    let baseline_before = BaselineStore::new(&paths).load("alpha").unwrap().content_hash;
    let lock_dir = paths.lock_path().parent().unwrap().to_path_buf();
    // Put lock file into its own subdirectory is not supported by layout; only
    // mark the directory read-only during CLI completion and restore afterwards.
    let lock_path = paths.lock_path();
    let canonical_for_exec = canonical.clone();
    let lock_dir_for_exec = lock_dir.clone();
    let executor = Arc::new(FakeExecutor::new(move |_spec| {
        write_git_target(&canonical_for_exec);
        set_lock_ref(&lock_path, Some(COMMIT));
        fs::set_permissions(&lock_dir_for_exec, fs::Permissions::from_mode(0o555)).unwrap();
    }));
    let layout = ScopeLayout::global(&paths, vec![]);
    let probe = Arc::new(TestProbe::new(paths.clone()));
    let git = Arc::new(TestRuntime {
        paths: paths.clone(),
        available: AtomicBool::new(true),
        calls: AtomicUsize::new(0),
    });
    let clock = Arc::new(TestClock {
        now: AtomicU64::new(1_000_000),
    });
    let now: Arc<dyn Fn() -> u64 + Send + Sync> = {
        let clock = clock.clone();
        Arc::new(move || clock.now.load(Ordering::SeqCst))
    };
    let targets = UpdateTargets {
        paths: paths.clone(),
        runtime: git.clone(),
        executor,
        archive: Arc::new(GitArchiveClient { raw: git_tar() }),
        probe,
        now,
        handles: Arc::new(Mutex::new(HashMap::new())),
        seq_counter: Arc::new(AtomicU64::new(0)),
    };
    let base = targets.preview(layout.clone(), vec!["alpha".into()]).await.unwrap();
    let changes = targets
        .preview_changes(layout.clone(), "alpha", &base.id)
        .await
        .unwrap();
    let names = ["alpha".to_string()];
    let prepared = targets
        .prepare_start(&layout.scope, &names, &changes.command_preview.id)
        .await
        .unwrap();
    let bound = targets.bind(prepared, &paths, &layout).unwrap();
    let context = SessionContext {
        task_id: "restore-io-fail".into(),
        sink: Arc::new(|_| {}),
        cancel: CancelToken::new(),
        envelope: TaskEnvelope {
            action: TaskAction::Update,
            scope: layout.scope.clone(),
            started_at: 0,
        },
        runtime: git,
        executor: targets.executor.clone(),
        record_snapshot: Arc::new(|_| {}),
        set_cancellable: Arc::new(|_| {}),
        expected_commands: Some(bound.expected_commands.clone()),
    };
    let outcome = session::run(
        context,
        UpdateAction::new(paths.clone(), layout.clone(), Duration::from_secs(5)),
        bound.plan,
    )
    .await;
    fs::set_permissions(&lock_dir, fs::Permissions::from_mode(0o755)).unwrap();

    let FinishOutcome::Completed(result, _) = outcome else {
        panic!("expected completed session, got {:?}", matches!(outcome, FinishOutcome::Cancelled));
    };
    assert_eq!(result.skills[0].status, TaskSkillStatus::Failed);
    assert!(result.skills[0].error.is_some());
    let baseline_after = BaselineStore::new(&paths).load("alpha").unwrap().content_hash;
    assert_eq!(baseline_after, baseline_before, "baseline unchanged when restore failed");
    let actual_fp = crate::baseline::fingerprint_folder(&canonical)
        .unwrap()
        .content_hash;
    assert_ne!(actual_fp, baseline_before, "canonical content was already rewritten");
}

#[tokio::test]
async fn task_busy_preserves_handle_for_immediate_retry_without_repreview() {
    let tmp = tempfile::tempdir().unwrap();
    let root = crate::fsutil::canonicalize(tmp.path()).unwrap();
    let paths = AppPaths::new(root.join("home"), root.join("data"));
    paths.ensure_dirs().unwrap();
    let canonical = paths.canonical_skills_dir().join("alpha");
    fs::create_dir_all(&canonical).unwrap();
    fs::write(canonical.join("SKILL.md"), GIT_LOCAL).unwrap();
    fs::write(
        paths.lock_path(),
        serde_json::json!({"version":3,"skills":{"alpha":{
            "source":"acme/skills","sourceType":"github","sourceUrl":"https://github.com/acme/skills.git",
            "ref":"main","skillPath":"skills/alpha/SKILL.md","skillFolderHash":"0".repeat(40),
            "installedAt":"now","updatedAt":"now"
        }}})
        .to_string(),
    )
    .unwrap();
    BaselineStore::new(&paths)
        .record_from_dir("alpha", &canonical, true)
        .unwrap();
    let lock_path = paths.lock_path();
    let executor = Arc::new(FakeExecutor::new(move |_spec| {
        write_git_target(&canonical);
        set_lock_ref(&lock_path, Some(COMMIT));
    }));
    let manager = crate::tasks::manager::TaskManager::with_projects_and_archive(
        Arc::new(TestRuntime {
            paths: paths.clone(),
            available: AtomicBool::new(true),
            calls: AtomicUsize::new(0),
        }),
        executor,
        Arc::new(crate::tasks::InventoryConflictProvider::new(paths.clone())),
        paths.clone(),
        Arc::new(crate::projects::ProjectRegistry::new(paths.clone())),
        crate::tasks::manager::TaskManagerConfig::default(),
        Arc::new(GitArchiveClient { raw: git_tar() }),
    );
    let preview = manager
        .preview_cli_commands(
            ScopeId::Global,
            crate::cli::preview::CliCommandRequest::Update {
                skills: vec!["alpha".into()],
            },
        )
        .await
        .unwrap();
    let permit = manager.try_acquire_mutation().unwrap();
    let (tx, mut rx) = mpsc::unbounded_channel();
    let busy = manager
        .start_update_with_preview(
            ScopeId::Global,
            vec!["alpha".into()],
            preview.id.clone(),
            Arc::new(move |event| {
                let _ = tx.send(event);
            }),
        )
        .await
        .unwrap_err();
    assert_eq!(busy.code, ErrorCode::TaskBusy);
    drop(permit);

    let (tx2, mut rx2) = mpsc::unbounded_channel();
    manager
        .start_update_with_preview(
            ScopeId::Global,
            vec!["alpha".into()],
            preview.id.clone(),
            Arc::new(move |event| {
                let _ = tx2.send(event);
            }),
        )
        .await
        .expect("task.busy must not consume preview handle");
    let event = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            match rx2.recv().await {
                Some(e) if e.phase.is_final() => return Some(e),
                Some(_) => continue,
                None => return None,
            }
        }
    })
    .await
    .expect("task finished in time")
    .expect("final event delivered");
    assert_eq!(event.phase, TaskPhase::Completed, "{event:?}");
    assert_eq!(event.result.unwrap().skills[0].status, TaskSkillStatus::Updated);
    let _ = rx.try_recv();
}

#[tokio::test]
async fn auto_update_preparation_reports_no_update_by_fingerprint_and_pins_commit() {
    let mut f = ModuleFixture::git_global(Some("main"));
    let same_tar = tar_of(&[("skills/alpha/SKILL.md", GIT_LOCAL.as_bytes())]);
    f.targets.archive = Arc::new(GitArchiveClient { raw: same_tar });
    let skip = f
        .targets
        .prepare_auto_update(f.layout.clone(), "alpha")
        .await
        .unwrap_err();
    assert_eq!(skip, AutoTargetSkip::NoUpdate);
    assert_eq!(skip.reason(), "no_update");

    let f2 = ModuleFixture::git_global(Some("main"));
    let ready = f2
        .targets
        .prepare_auto_update(f2.layout.clone(), "alpha")
        .await
        .unwrap();
    assert!(ready.command.as_deref().unwrap().contains(COMMIT));
    assert_eq!(ready.evidence_kind, "git");
    let names = ["alpha".to_string()];
    assert!(f2
        .targets
        .prepare_start(&f2.layout.scope, &names, &ready.handle_id)
        .await
        .is_ok());
}
