use super::*;
use std::sync::Mutex;
use crate::{
    cli::CliRuntime,
    error::ErrorCode,
    marketplace::{
        MarketplaceSource,
        provider::{Detail, Summary},
    },
    process::{CancelToken, CommandSpec, ExecError, ExecOutput},
    tasks::{
        manager::{FinishOutcome, TaskAction, TaskEnvelope, TaskSkillStatus},
        session::{self, SessionContext},
    },
};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
    time::Duration,
};
use tokio::sync::Notify;

const OLD: &str = "---\nname: sample\n---\nOld release\n";
const RELEASE: &str = "---\nname: sample\n---\nConfirmed release\n";

struct GitRuntime {
    paths: AppPaths,
    available: AtomicBool,
    calls: AtomicUsize,
}
#[async_trait::async_trait]
impl CliRuntimeProvider for GitRuntime {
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

struct Observations {
    now: AtomicU64,
    runtime: Mutex<Result<runtime::Runtime, AppError>>,
    latest: Mutex<String>,
    target: Mutex<InstallTarget>,
    markdown: Mutex<String>,
    releases: Mutex<Vec<String>>,
    probes: AtomicUsize,
    staged_paths: Mutex<Vec<PathBuf>>,
    stage_runs: AtomicUsize,
    pause_stage: AtomicBool,
    stage_entered: Notify,
    stage_release: Notify,
}
impl Observations {
    fn new() -> Self {
        Self {
            now: AtomicU64::new(1_000_000),
            runtime: Mutex::new(Ok(runtime::Runtime {
                program: "/fake/skillhub".into(),
                env: Default::default(),
            })),
            latest: Mutex::new("2.0.0".into()),
            target: Mutex::new(InstallTarget::Archive("2.0.0".into())),
            markdown: Mutex::new(RELEASE.into()),
            releases: Mutex::new(Vec::new()),
            probes: AtomicUsize::new(0),
            staged_paths: Mutex::new(Vec::new()),
            stage_runs: AtomicUsize::new(0),
            pause_stage: AtomicBool::new(false),
            stage_entered: Notify::new(),
            stage_release: Notify::new(),
        }
    }
}
#[async_trait::async_trait]
impl Sources for Observations {
    fn now_ms(&self) -> u64 {
        self.now.load(Ordering::SeqCst)
    }
    async fn skillhub_runtime(&self) -> Result<runtime::Runtime, AppError> {
        self.probes.fetch_add(1, Ordering::SeqCst);
        self.runtime.lock().unwrap().clone()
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
    async fn clawhub_plan(
        &self,
        paths: &AppPaths,
        layout: &ScopeLayout,
        item: &UpdateItem,
        record: &Installation,
    ) -> Result<crate::tasks::marketplace::clawhub::Plan, AppError> {
        Ok(crate::tasks::marketplace::clawhub::Plan {
            publication: crate::tasks::publication::Plan {
                name: item.name.clone(),
                coordinate: record.coordinate.clone(),
                layout: layout.clone(),
                targets: item.targets.clone(),
                previous: Some(record.clone()),
                previous_paths: Some(crate::tasks::uninstall::plan_uninstall(
                    paths,
                    layout,
                    &layout.scope.skill_id(&item.name),
                )?),
                previous_fingerprint: Some(
                    crate::baseline::fingerprint_folder(&item.canonical)
                        .unwrap()
                        .content_hash,
                ),
            },
            version: self.latest.lock().unwrap().clone(),
            canonical_url: record.coordinate.url(),
            staged: None,
            github: match &*self.target.lock().unwrap() {
                InstallTarget::Github(reference) => Some(reference.clone()),
                _ => None,
            },
            created_at: self.now_ms(),
        })
    }
    async fn clawhub_target(&self, _: &Coordinate) -> Result<InstallTarget, AppError> {
        Ok(self.target.lock().unwrap().clone())
    }
    async fn stage_clawhub(
        &self,
        _: &Coordinate,
        _: &InstallTarget,
    ) -> Result<StagedPackage, AppError> {
        self.stage_runs.fetch_add(1, Ordering::SeqCst);
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join("SKILL.md"), RELEASE).unwrap();
        let staged = StagedPackage::from_folder(folder.path())?;
        self.staged_paths.lock().unwrap().push(staged.path().into());
        self.stage_entered.notify_one();
        if self.pause_stage.load(Ordering::SeqCst) {
            self.stage_release.notified().await;
        }
        Ok(staged)
    }
    async fn run_stage(&self, spec: CommandSpec) -> Result<ExecOutput, AppError> {
        self.stage_runs.fetch_add(1, Ordering::SeqCst);
        let stage =
            PathBuf::from(&spec.args[spec.args.iter().position(|arg| arg == "--dir").unwrap() + 1]);
        let root = stage.join("@owner/sample");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("SKILL.md"), RELEASE).unwrap();
        fs::write(
            stage.join(".skills_store_lock.json"),
            serde_json::json!({"skills":{"@owner/sample":{"zip_url":"https://api.skillhub.cn/api/v1/download?slug=sample&namespace=owner&version=2.0.0"}}}).to_string(),
        )
        .unwrap();
        Ok(ExecOutput {
            code: Some(0),
            signal: None,
            stdout: serde_json::json!({"success":true,"slug":"@owner/sample","targetDir":root})
                .to_string(),
            stderr: String::new(),
            duration: Duration::ZERO,
        })
    }
}

struct Download;
#[async_trait::async_trait]
impl ProcessExecutor for Download {
    async fn run(&self, spec: CommandSpec, _: CancelToken) -> Result<ExecOutput, ExecError> {
        assert_eq!(spec.program, PathBuf::from("/fake/skillhub"));
        assert!(spec.args.contains(&"sample@2.0.0".to_string()));
        let stage =
            PathBuf::from(&spec.args[spec.args.iter().position(|arg| arg == "--dir").unwrap() + 1]);
        let root = stage.join("@owner/sample");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("SKILL.md"), RELEASE).unwrap();
        fs::write(stage.join(".skills_store_lock.json"), serde_json::json!({"skills":{"@owner/sample":{"zip_url":"https://api.skillhub.cn/api/v1/download?slug=sample&namespace=owner&version=2.0.0"}}}).to_string()).unwrap();
        Ok(ExecOutput {
            code: Some(0),
            signal: None,
            stdout: serde_json::json!({"success":true,"slug":"@owner/sample","targetDir":root})
                .to_string(),
            stderr: String::new(),
            duration: Duration::ZERO,
        })
    }
}

struct Fixture {
    _tmp: tempfile::TempDir,
    paths: AppPaths,
    layout: ScopeLayout,
    sources: Arc<Observations>,
    git: Arc<GitRuntime>,
    updates: Arc<Updates>,
}
impl Fixture {
    fn new(source: MarketplaceSource) -> Self {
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
        let sources = Arc::new(Observations::new());
        let git = Arc::new(GitRuntime {
            paths: paths.clone(),
            available: AtomicBool::new(true),
            calls: AtomicUsize::new(0),
        });
        let updates = Arc::new(Updates {
            paths: paths.clone(),
            runtime: git.clone(),
            sources: sources.clone(),
            previews: crate::preview_cache::PreviewCache::bounded(32),
            changes: crate::preview_cache::PreviewCache::new(CHANGES_TTL_MS, 32),
        });
        Self {
            _tmp: tmp,
            paths,
            layout,
            sources,
            git,
            updates,
        }
    }
    async fn preview(&self) -> CliCommandPreview {
        self.updates
            .preview(self.layout.clone(), vec!["sample".into()])
            .await
            .unwrap()
    }
    async fn bind(&self, preview: &CliCommandPreview) -> Result<ExecutionPlan, AppError> {
        let prepared = self
            .updates
            .prepare_start(&["sample".into()], &Some(preview.id.clone()), &None)
            .await?;
        let plan = prepared.bind(&self.paths, &self.layout)?;
        plan.command_preview(&self.layout, None)
            .validate(&preview.id)?;
        Ok(plan)
    }
    fn unchanged(&self) {
        assert_eq!(
            fs::read_to_string(self.paths.canonical_skills_dir().join("sample/SKILL.md")).unwrap(),
            OLD
        );
        assert_eq!(fs::read_dir(self.paths.backups_dir()).unwrap().count(), 0);
    }
    async fn execute(&self, preview: &CliCommandPreview, cancelled: bool) -> FinishOutcome {
        self.execute_with(preview, cancelled, Arc::new(Download))
            .await
    }
    async fn execute_with(
        &self,
        preview: &CliCommandPreview,
        cancelled: bool,
        executor: Arc<dyn ProcessExecutor>,
    ) -> FinishOutcome {
        let plan = self.bind(preview).await.unwrap();
        let commands = plan
            .command_preview(&self.layout, None)
            .validate(&preview.id)
            .unwrap();
        self.updates
            .registered(Some(&preview.id), None, Ok(()))
            .unwrap();
        let cancel = CancelToken::new();
        if cancelled {
            cancel.cancel();
        }
        let context = SessionContext {
            task_id: "update-test".into(),
            sink: Arc::new(|_| {}),
            cancel,
            envelope: TaskEnvelope {
                action: TaskAction::Update,
                scope: self.layout.scope.clone(),
                started_at: 0,
            },
            runtime: self.git.clone(),
            executor,
            record_snapshot: Arc::new(|path| assert!(path.is_dir())),
            set_cancellable: Arc::new(|_| {}),
            expected_commands: Some(commands),
        };
        session::run(
            context,
            super::super::UpdateAction::new(
                self.paths.clone(),
                self.layout.clone(),
                Duration::from_secs(5),
            ),
            plan,
        )
        .await
    }
}

// Inspect the public command's staging argument, never the preview cache or plan.
fn stage_path(preview: &CliCommandPreview) -> PathBuf {
    let command = preview.entries[0].command.as_ref().unwrap();
    PathBuf::from(
        command
            .split(" --dir ")
            .nth(1)
            .unwrap()
            .split(" --json")
            .next()
            .unwrap()
            .trim_matches('\''),
    )
}

#[tokio::test]
async fn skillhub_preview_through_execution_keeps_confirmed_release_and_releases_stage() {
    let f = Fixture::new(MarketplaceSource::Skillhub);
    let preview = f.preview().await;
    let stage = stage_path(&preview);
    assert!(stage.is_dir());
    assert_eq!(
        fs::read_dir(&stage).unwrap().count(),
        0,
        "download belongs to the task"
    );
    *f.sources.latest.lock().unwrap() = "3.0.0".into();
    let FinishOutcome::Completed(result, _) = f.execute(&preview, false).await else {
        panic!("expected completion")
    };
    assert_eq!(
        result.skills[0].status,
        TaskSkillStatus::Updated,
        "{:?}",
        result.skills
    );
    assert_eq!(
        Records::read(&f.paths.lock_path()).unwrap().skills["sample"].version,
        "2.0.0"
    );
    assert_eq!(
        fs::read_to_string(f.layout.canonical_dir.join("sample/SKILL.md")).unwrap(),
        RELEASE
    );
    assert_eq!(*f.sources.releases.lock().unwrap(), vec!["2.0.0"]);
    assert_eq!(f.git.calls.load(Ordering::SeqCst), 0);
    assert!(!stage.exists());
    assert_eq!(
        f.bind(&preview).await.unwrap_err().code,
        ErrorCode::CliCommandChanged
    );
}

#[tokio::test]
async fn clawhub_preview_through_execution_stages_only_at_start_without_cli_probes() {
    let f = Fixture::new(MarketplaceSource::Clawhub);
    let preview = f.preview().await;
    assert!(f.sources.staged_paths.lock().unwrap().is_empty());
    let FinishOutcome::Completed(result, _) = f.execute(&preview, false).await else {
        panic!("expected completion")
    };
    assert_eq!(
        result.skills[0].status,
        TaskSkillStatus::Updated,
        "{:?}",
        result.skills
    );
    assert_eq!(
        Records::read(&f.paths.lock_path()).unwrap().skills["sample"].version,
        "2.0.0"
    );
    assert_eq!(f.sources.probes.load(Ordering::SeqCst), 0);
    assert_eq!(f.git.calls.load(Ordering::SeqCst), 0);
    assert!(
        f.sources
            .staged_paths
            .lock()
            .unwrap()
            .iter()
            .all(|path| !path.exists())
    );
}

#[tokio::test]
async fn changed_skillhub_markdown_or_program_rejects_before_writing_and_retains_preview() {
    for change_program in [false, true] {
        let f = Fixture::new(MarketplaceSource::Skillhub);
        let preview = f.preview().await;
        let stage = stage_path(&preview);
        if change_program {
            f.sources.runtime.lock().unwrap().as_mut().unwrap().program =
                "/changed/skillhub".into();
        } else {
            *f.sources.markdown.lock().unwrap() = "changed content".into();
        }
        assert_eq!(
            f.bind(&preview).await.unwrap_err().code,
            ErrorCode::CliCommandChanged
        );
        f.unchanged();
        assert!(stage.is_dir());
        f.sources.runtime.lock().unwrap().as_mut().unwrap().program = "/fake/skillhub".into();
        *f.sources.markdown.lock().unwrap() = RELEASE.into();
        assert!(
            f.bind(&preview).await.is_ok(),
            "failed start retains confirmation"
        );
    }
}

#[tokio::test]
async fn marketplace_confirmation_expires_after_fifteen_minutes_without_sweeping_resources() {
    for source in [MarketplaceSource::Skillhub, MarketplaceSource::Clawhub] {
        let f = Fixture::new(source);
        let preview = f.preview().await;
        f.sources.now.fetch_add(900_000, Ordering::SeqCst);
        drop(f.bind(&preview).await.unwrap());
        f.sources.now.fetch_add(1, Ordering::SeqCst);
        assert_eq!(
            f.bind(&preview).await.unwrap_err().code,
            ErrorCode::CliCommandChanged
        );
        f.unchanged();
        if source == MarketplaceSource::Skillhub {
            assert!(stage_path(&preview).is_dir());
        }
    }
}

#[tokio::test]
async fn local_drift_after_confirmation_is_rejected_before_backup() {
    for source in [MarketplaceSource::Skillhub, MarketplaceSource::Clawhub] {
        let f = Fixture::new(source);
        let preview = f.preview().await;
        fs::write(f.layout.canonical_dir.join("sample/SKILL.md"), "local edit").unwrap();
        assert!(f.bind(&preview).await.is_err());
        assert_eq!(fs::read_dir(f.paths.backups_dir()).unwrap().count(), 0);
        assert_eq!(
            fs::read_to_string(f.layout.canonical_dir.join("sample/SKILL.md")).unwrap(),
            "local edit"
        );
        assert!(
            f.sources
                .staged_paths
                .lock()
                .unwrap()
                .iter()
                .all(|path| !path.exists())
        );
    }
}

#[tokio::test]
async fn registration_failure_retains_cache_success_transfers_ownership_to_execution() {
    let f = Fixture::new(MarketplaceSource::Skillhub);
    let preview = f.preview().await;
    let stage = stage_path(&preview);
    let bound = f.bind(&preview).await.unwrap();
    let failed: Result<(), _> = f.updates.registered(
        Some(&preview.id),
        None,
        Err(AppError::cli_command_changed()),
    );
    assert!(failed.is_err());
    drop(bound);
    assert!(stage.is_dir());
    let bound = f.bind(&preview).await.unwrap();
    f.updates
        .registered(Some(&preview.id), None, Ok(()))
        .unwrap();
    assert!(stage.is_dir(), "execution still owns the staging directory");
    assert_eq!(
        f.bind(&preview).await.unwrap_err().code,
        ErrorCode::CliCommandChanged
    );
    drop(bound);
    assert!(!stage.exists());
    f.unchanged();
}

#[tokio::test]
async fn cache_capacity_releases_only_directories_without_other_owners() {
    let f = Fixture::new(MarketplaceSource::Skillhub);
    let first = f.preview().await;
    let held = f
        .updates
        .prepare_start(&["sample".into()], &Some(first.id.clone()), &None)
        .await
        .unwrap();
    let mut stages = vec![stage_path(&first)];
    for _ in 1..32 {
        stages.push(stage_path(&f.preview().await));
    }
    assert!(stages.iter().all(|path| path.is_dir()));
    let newest = f.preview().await;
    assert!(stage_path(&newest).is_dir());
    assert!(stages[0].is_dir());
    assert!(stages[1..].iter().all(|path| !path.exists()));
    assert_eq!(
        f.bind(&first).await.unwrap_err().code,
        ErrorCode::CliCommandChanged
    );
    drop(held);
    assert!(!stages[0].exists());
}

#[tokio::test]
async fn dropping_start_future_releases_in_progress_native_stage() {
    let f = Fixture::new(MarketplaceSource::Clawhub);
    let preview = f.preview().await;
    f.sources.pause_stage.store(true, Ordering::SeqCst);
    let updates = f.updates.clone();
    let id = preview.id.clone();
    let request = tokio::spawn(async move {
        updates
            .prepare_start(&["sample".into()], &Some(id), &None)
            .await
    });
    tokio::time::timeout(Duration::from_secs(3), f.sources.stage_entered.notified())
        .await
        .unwrap();
    let stage = f.sources.staged_paths.lock().unwrap()[0].clone();
    assert!(stage.is_dir());
    request.abort();
    assert!(request.await.err().unwrap().is_cancelled());
    assert!(!stage.exists());
    f.unchanged();
    f.sources.pause_stage.store(false, Ordering::SeqCst);
    drop(f.bind(&preview).await.unwrap());
}

#[tokio::test]
async fn cancellation_after_registration_consumes_preview_and_releases_stage() {
    let f = Fixture::new(MarketplaceSource::Skillhub);
    let preview = f.preview().await;
    let stage = stage_path(&preview);
    assert!(matches!(
        f.execute(&preview, true).await,
        FinishOutcome::Cancelled
    ));
    assert!(!stage.exists());
    assert_eq!(
        f.bind(&preview).await.unwrap_err().code,
        ErrorCode::CliCommandChanged
    );
    f.unchanged();
}

#[tokio::test]
async fn session_failure_consumes_confirmation_and_releases_skillhub_stage() {
    use crate::process::fake::{ScriptedExecutor, ScriptedResponse};
    let f = Fixture::new(MarketplaceSource::Skillhub);
    let preview = f.preview().await;
    let stage = stage_path(&preview);
    let executor = Arc::new(ScriptedExecutor::new().expect_any(ScriptedResponse::Timeout));
    let FinishOutcome::Completed(result, _) = f.execute_with(&preview, false, executor).await
    else {
        panic!("expected failed unit result");
    };
    assert_eq!(result.skills[0].status, TaskSkillStatus::Failed);
    assert!(result.skills[0].backup_path.is_some());
    assert_eq!(
        fs::read_to_string(f.layout.canonical_dir.join("sample/SKILL.md")).unwrap(),
        OLD
    );
    assert!(!stage.exists());
    assert_eq!(
        f.bind(&preview).await.unwrap_err().code,
        ErrorCode::CliCommandChanged
    );
}

#[tokio::test]
async fn clawhub_checks_complete_github_reference_and_source_class_before_download() {
    use crate::marketplace::clawhub::github::GithubReference;
    let reference = GithubReference {
        repo: "owner/repo".into(),
        path: "skills/sample".into(),
        commit: "a".repeat(40),
        content_hash: "b".repeat(64),
    };
    for field in ["repo", "path", "commit", "content_hash", "class"] {
        let f = Fixture::new(MarketplaceSource::Clawhub);
        *f.sources.target.lock().unwrap() = InstallTarget::Github(reference.clone());
        let preview = f.preview().await;
        let mut changed = reference.clone();
        match field {
            "repo" => changed.repo = "owner/other".into(),
            "path" => changed.path = "skills/other".into(),
            "commit" => changed.commit = "c".repeat(40),
            "content_hash" => changed.content_hash = "d".repeat(64),
            _ => {}
        }
        *f.sources.target.lock().unwrap() = if field == "class" {
            InstallTarget::Archive("2.0.0".into())
        } else {
            InstallTarget::Github(changed)
        };
        assert_eq!(
            f.bind(&preview).await.unwrap_err().code,
            ErrorCode::CliCommandChanged,
            "{field}"
        );
        assert!(f.sources.staged_paths.lock().unwrap().is_empty());
        f.unchanged();
        *f.sources.target.lock().unwrap() = InstallTarget::Github(reference.clone());
        drop(f.bind(&preview).await.unwrap());
    }
    for target in [
        InstallTarget::Archive("3.0.0".into()),
        InstallTarget::Github(reference),
    ] {
        let f = Fixture::new(MarketplaceSource::Clawhub);
        let preview = f.preview().await;
        *f.sources.target.lock().unwrap() = target;
        assert_eq!(
            f.bind(&preview).await.unwrap_err().code,
            ErrorCode::CliCommandChanged
        );
        assert!(f.sources.staged_paths.lock().unwrap().is_empty());
    }
}

#[tokio::test]
async fn missing_marketplace_preview_cannot_resolve_a_new_target() {
    for source in [MarketplaceSource::Skillhub, MarketplaceSource::Clawhub] {
        let f = Fixture::new(source);
        let preview = f.preview().await;
        f.updates
            .registered(Some(&preview.id), None, Ok(()))
            .unwrap();
        let prepared = f
            .updates
            .prepare_start(&["sample".into()], &None, &None)
            .await
            .unwrap();
        assert_eq!(
            prepared.bind(&f.paths, &f.layout).unwrap_err().code,
            ErrorCode::CliCommandChanged
        );
        f.unchanged();
    }
}

impl Fixture {
    fn add_git(&self) {
        let dir = self.layout.canonical_dir.join("git-skill");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("SKILL.md"),
            "---\nname: git-skill\n---\nGit content\n",
        )
        .unwrap();
        fs::write(&self.layout.lock_path, serde_json::json!({"version":3,"skills":{"git-skill":{
            "source":"owner/repo", "sourceType":"github", "sourceUrl":"https://github.com/owner/repo.git",
            "skillPath":"skills/git-skill/SKILL.md", "skillFolderHash":"a".repeat(40), "installedAt":"now", "updatedAt":"now"
        }}}).to_string()).unwrap();
    }
}

#[tokio::test]
async fn git_confirmed_skip_is_not_reauthorized_when_runtime_recovers() {
    let f = Fixture::new(MarketplaceSource::Skillhub);
    f.add_git();
    let names = vec!["sample".into(), "git-skill".into()];
    f.git.available.store(false, Ordering::SeqCst);
    let preview = f
        .updates
        .preview(f.layout.clone(), names.clone())
        .await
        .unwrap();
    assert!(
        preview
            .entries
            .iter()
            .find(|row| row.name == "git-skill")
            .unwrap()
            .command
            .is_none()
    );
    f.git.available.store(true, Ordering::SeqCst);
    let prepared = f
        .updates
        .prepare_start(&names, &Some(preview.id.clone()), &None)
        .await
        .unwrap();
    let bound = prepared.bind(&f.paths, &f.layout).unwrap();
    let confirmed = bound.command_preview(&f.layout, None);
    assert_eq!(confirmed.id, preview.id);
    assert_eq!(bound.skill_names(), vec!["sample"]);
    assert!(!bound.needs_cli());
}

#[tokio::test]
async fn git_missing_cache_still_confirms_commands_and_rejects_changed_lock_source() {
    let f = Fixture::new(MarketplaceSource::Clawhub);
    f.add_git();
    let names = vec!["git-skill".into()];
    let preview = f
        .updates
        .preview(f.layout.clone(), names.clone())
        .await
        .unwrap();
    f.updates
        .registered(Some(&preview.id), None, Ok(()))
        .unwrap();
    let prepared = f
        .updates
        .prepare_start(&names, &Some(preview.id.clone()), &None)
        .await
        .unwrap();
    let bound = prepared.bind(&f.paths, &f.layout).unwrap();
    let runtime = f.git.cli_runtime().await.unwrap();
    bound
        .command_preview(&f.layout, Some(&runtime))
        .validate(&preview.id)
        .unwrap();
    let mut lock: serde_json::Value =
        serde_json::from_slice(&fs::read(&f.layout.lock_path).unwrap()).unwrap();
    lock["skills"]["git-skill"]["source"] = "owner/other".into();
    lock["skills"]["git-skill"]["sourceUrl"] = "https://github.com/owner/other.git".into();
    fs::write(&f.layout.lock_path, lock.to_string()).unwrap();
    let prepared = f
        .updates
        .prepare_start(&names, &Some(preview.id.clone()), &None)
        .await
        .unwrap();
    let bound = prepared.bind(&f.paths, &f.layout).unwrap();
    assert_eq!(
        bound
            .command_preview(&f.layout, Some(&runtime))
            .validate(&preview.id)
            .unwrap_err()
            .code,
        ErrorCode::CliCommandChanged
    );
    f.unchanged();
}

#[tokio::test]
async fn changed_installation_or_scope_rejects_confirmed_update() {
    for source in [MarketplaceSource::Skillhub, MarketplaceSource::Clawhub] {
        let f = Fixture::new(source);
        let preview = f.preview().await;
        let mut records = Records::read(&f.layout.lock_path).unwrap();
        records.skills.get_mut("sample").unwrap().version = "1.1.0".into();
        records.save(&f.layout.lock_path).unwrap();
        assert!(f.bind(&preview).await.is_err());
        f.unchanged();
        let prepared = f
            .updates
            .prepare_start(&["sample".into()], &Some(preview.id.clone()), &None)
            .await
            .unwrap();
        let project_root = f.paths.home().join("project");
        fs::create_dir_all(&project_root).unwrap();
        let registry = crate::projects::ProjectRegistry::new(f.paths.clone());
        let project = registry
            .add(project_root.to_str().unwrap())
            .unwrap()
            .project;
        let layout = ScopeLayout::project(&f.paths, project);
        assert_eq!(
            prepared.bind(&f.paths, &layout).unwrap_err().code,
            ErrorCode::CliCommandChanged
        );
        assert!(
            f.sources
                .staged_paths
                .lock()
                .unwrap()
                .iter()
                .all(|path| !path.exists())
        );
    }
}

#[tokio::test]
async fn native_stage_lives_with_preparation_then_execution_and_is_not_owned_by_cache() {
    let f = Fixture::new(MarketplaceSource::Clawhub);
    let preview = f.preview().await;
    let prepared = f
        .updates
        .prepare_start(&["sample".into()], &Some(preview.id.clone()), &None)
        .await
        .unwrap();
    let stage = f.sources.staged_paths.lock().unwrap()[0].clone();
    assert!(stage.is_dir());
    drop(prepared);
    assert!(!stage.exists());
    let bound = f.bind(&preview).await.unwrap();
    let stage = f.sources.staged_paths.lock().unwrap()[1].clone();
    assert!(stage.is_dir());
    let failed: Result<(), _> = f.updates.registered(
        Some(&preview.id),
        None,
        Err(AppError::cli_command_changed()),
    );
    assert!(failed.is_err());
    drop(bound);
    assert!(
        !stage.exists(),
        "native stage does not belong to preview cache"
    );
    drop(f.bind(&preview).await.unwrap());
    f.unchanged();
}

#[tokio::test]
async fn skillhub_change_preview_stages_once_and_pinned_start_publishes_without_cli() {
    let f = Fixture::new(MarketplaceSource::Skillhub);
    let base = f.preview().await;
    let changes = f
        .updates
        .preview_changes(f.layout.clone(), "sample", &base.id)
        .await
        .unwrap();
    assert_eq!(f.sources.stage_runs.load(Ordering::SeqCst), 1);
    assert!(
        changes
            .staging_command
            .as_deref()
            .unwrap()
            .contains("--dir")
    );
    assert_eq!(changes.evidence.kind, "skillhub");
    assert!(changes.evidence.label.contains("2.0.0"));
    assert_eq!(changes.stats.modified, 1);
    assert!(changes.command_preview.entries[0].command.is_none());
    assert!(
        changes.command_preview.entries[0]
            .reason
            .as_deref()
            .unwrap()
            .contains("暂存")
    );
    assert_ne!(
        changes.command_preview.id, base.id,
        "pre-staged execution has no CLI command"
    );

    let probes_before = f.sources.probes.load(Ordering::SeqCst);
    *f.sources.runtime.lock().unwrap() = Err(AppError::env_node_missing("runtime disappeared"));
    let prepared = f
        .updates
        .prepare_start(
            &["sample".into()],
            &Some(changes.command_preview.id.clone()),
            &Some(changes.id.clone()),
        )
        .await
        .unwrap();
    assert_eq!(f.sources.probes.load(Ordering::SeqCst), probes_before);
    assert_eq!(
        f.sources.releases.lock().unwrap().len(),
        0,
        "pre-staged content is not re-observed"
    );
    let bound = prepared.bind(&f.paths, &f.layout).unwrap();
    bound
        .command_preview(&f.layout, None)
        .validate(&changes.command_preview.id)
        .unwrap();
    let item = &bound.0.items[0];
    let plan = item.skillhub().unwrap();
    assert!(plan.prestaged);
    let outcome = crate::tasks::marketplace::publish_prestaged(&f.paths, plan);
    assert!(outcome.result.is_ok(), "{:?}", outcome.result);
    assert_eq!(
        fs::read_to_string(f.paths.canonical_skills_dir().join("sample/SKILL.md")).unwrap(),
        RELEASE
    );
    let record = Records::read(&f.paths.lock_path()).unwrap();
    assert_eq!(record.skills.get("sample").unwrap().version, "2.0.0");
    let fingerprint =
        crate::baseline::fingerprint_folder(&f.paths.canonical_skills_dir().join("sample"))
            .unwrap()
            .content_hash;
    assert_eq!(fingerprint, changes.target_fingerprint);
}

#[tokio::test]
async fn clawhub_change_preview_reuses_the_verified_stage_at_start() {
    let f = Fixture::new(MarketplaceSource::Clawhub);
    let base = f.preview().await;
    let changes = f
        .updates
        .preview_changes(f.layout.clone(), "sample", &base.id)
        .await
        .unwrap();
    assert_eq!(changes.evidence.kind, "clawhub");
    assert_eq!(f.sources.stage_runs.load(Ordering::SeqCst), 1);
    assert_eq!(changes.stats.modified, 1);
    assert_eq!(f.sources.staged_paths.lock().unwrap().len(), 1);
    let stage = f.sources.staged_paths.lock().unwrap()[0].clone();
    assert!(stage.is_dir());

    let prepared = f
        .updates
        .prepare_start(
            &["sample".into()],
            &Some(changes.command_preview.id.clone()),
            &Some(changes.id.clone()),
        )
        .await
        .unwrap();
    assert_eq!(
        f.sources.stage_runs.load(Ordering::SeqCst),
        1,
        "the start must consume the preview stage, not re-download"
    );
    let bound = prepared.bind(&f.paths, &f.layout).unwrap();
    bound
        .command_preview(&f.layout, None)
        .validate(&changes.command_preview.id)
        .unwrap();
    let item = &bound.0.items[0];
    let plan = item.clawhub().unwrap();
    assert!(plan.staged.is_some());
    assert_eq!(
        item.binding.as_ref().unwrap().target_fingerprint,
        changes.target_fingerprint
    );
    assert!(stage.is_dir());
}
