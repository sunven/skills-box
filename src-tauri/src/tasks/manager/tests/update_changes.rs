use super::*;
use crate::cli::preview::CliCommandRequest;
use crate::scope::ScopeId;
use crate::update::archive::{ArchiveClient, SourceArchive};
use crate::update::github::GitHubFetchError;
use std::io::Write;
use std::sync::Mutex;
use tokio::sync::Notify;

const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";
const LOCAL_SKILL: &str = "---\nname: alpha\n---\nlocal\n";
const TARGET_SKILL: &str = "---\nname: alpha\n---\ntarget\n";

struct FakeArchive {
    raw: Vec<u8>,
    commits: Mutex<Vec<(String, Option<String>)>>,
    commit_pause: Mutex<Option<Arc<(Notify, Notify)>>>,
}

#[async_trait::async_trait]
impl ArchiveClient for FakeArchive {
    fn cache_namespace(&self, _source: &str) -> &'static str {
        "fake-update-changes"
    }
    async fn latest_commit(
        &self,
        source: &str,
        reference: Option<&str>,
    ) -> Result<String, GitHubFetchError> {
        self.commits
            .lock()
            .unwrap()
            .push((source.to_string(), reference.map(str::to_string)));
        let pause = self.commit_pause.lock().unwrap().take();
        if let Some(pause) = pause {
            pause.0.notify_one();
            pause.1.notified().await;
        }
        Ok(COMMIT.to_string())
    }
    async fn download_archive(
        &self,
        _source: &str,
        commit: &str,
    ) -> Result<Vec<u8>, GitHubFetchError> {
        assert_eq!(commit, COMMIT);
        Ok(self.raw.clone())
    }
}

fn tar_gz(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut builder = tar::Builder::new(Vec::new());
    for (path, content) in entries {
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

fn target_tar() -> Vec<u8> {
    tar_gz(&[
        ("skills/alpha/SKILL.md", TARGET_SKILL.as_bytes()),
        ("skills/alpha/scripts/new.sh", b"#!/bin/sh\necho new\n"),
        ("skills/other/SKILL.md", b"---\nname: other\n---\n"),
    ])
}

struct Fixture {
    _tmp: tempfile::TempDir,
    paths: AppPaths,
    canonical: PathBuf,
    archive: Arc<FakeArchive>,
    executor: Arc<InstallExecutor>,
    manager: TaskManager,
}

impl Fixture {
    fn enable_auto_update(&self) -> crate::skill_auto_update::Authorization {
        let service = Arc::new(crate::skill_auto_update::Service::new(self.paths.clone()));
        service.set_enabled(&ScopeId::Global, "alpha", true).unwrap();
        let selected = service.matched_policies(&ScopeId::Global).unwrap();
        crate::skill_auto_update::Authorization {
            service,
            identity: crate::skill_auto_update::identity_of(&selected[0].policy),
        }
    }
}

fn fixture(post: impl FnOnce(PathBuf, PathBuf) + Send + 'static) -> Fixture {
    let tmp = tempfile::tempdir().unwrap();
    let paths = AppPaths::new(tmp.path().join("home"), tmp.path().join("data"));
    paths.ensure_dirs().unwrap();
    let canonical = paths.canonical_skills_dir().join("alpha");
    fs::create_dir_all(&canonical).unwrap();
    fs::write(canonical.join("SKILL.md"), LOCAL_SKILL).unwrap();
    let qoder = paths.home().join(".qoder/skills");
    fs::create_dir_all(&qoder).unwrap();
    crate::fsutil::test_symlink(&canonical, qoder.join("alpha")).unwrap();
    fs::write(
        paths.lock_path(),
        serde_json::json!({
            "version": 3,
            "skills": {
                "alpha": {
                    "source": "acme/skills",
                    "sourceType": "github",
                    "sourceUrl": "https://github.com/acme/skills.git",
                    "ref": "main",
                    "skillPath": "skills/alpha/SKILL.md",
                    "skillFolderHash": "0".repeat(40),
                    "installedAt": "2026-01-01T00:00:00.000Z",
                    "updatedAt": "2026-01-01T00:00:00.000Z"
                }
            }
        })
        .to_string(),
    )
    .unwrap();
    BaselineStore::new(&paths)
        .record_from_dir("alpha", &canonical, true)
        .unwrap();
    let stdout = serde_json::json!([{
        "name": "alpha",
        "status": "installed",
        "source": "acme/skills",
        "ref": COMMIT,
        "hash": "1".repeat(64),
        "path": canonical.to_string_lossy(),
        "scope": "global",
        "agents": ["Qoder"],
        "mode": "symlink",
        "security": null
    }])
    .to_string();
    let canonical_for_cli = canonical.clone();
    let lock_for_cli = paths.lock_path();
    let executor = Arc::new(InstallExecutor::new(InstallResponse::success(
        &stdout,
        move || post(canonical_for_cli.clone(), lock_for_cli.clone()),
    )));
    let archive = Arc::new(FakeArchive {
        raw: target_tar(),
        commits: Mutex::new(Vec::new()),
        commit_pause: Mutex::new(None),
    });
    let manager = TaskManager::with_projects_and_archive(
        Arc::new(FakeRuntime::ok()),
        executor.clone(),
        Arc::new(FakeConflicts::default()),
        paths.clone(),
        Arc::new(ProjectRegistry::new(paths.clone())),
        TaskManagerConfig {
            preview_timeout: Duration::from_secs(60),
            install_timeout: Duration::from_secs(5),
        },
        archive.clone(),
    );
    Fixture {
        _tmp: tmp,
        paths,
        canonical,
        archive,
        executor,
        manager,
    }
}

fn write_target(canonical: &Path) {
    fs::write(canonical.join("SKILL.md"), TARGET_SKILL).unwrap();
    fs::create_dir_all(canonical.join("scripts")).unwrap();
    fs::write(canonical.join("scripts/new.sh"), b"#!/bin/sh\necho new\n").unwrap();
}

fn set_commit_ref(lock_path: &Path, reference: &str) {
    let raw = fs::read_to_string(lock_path).unwrap();
    let mut value: serde_json::Value = serde_json::from_str(&raw).unwrap();
    value["skills"]["alpha"]["ref"] = serde_json::Value::String(reference.into());
    fs::write(lock_path, value.to_string()).unwrap();
}

async fn base_preview(fixture: &Fixture) -> crate::cli::preview::CliCommandPreview {
    fixture
        .manager
        .preview_cli_commands(
            ScopeId::Global,
            CliCommandRequest::Update {
                skills: vec!["alpha".into()],
            },
        )
        .await
        .unwrap()
}

#[tokio::test]
async fn change_preview_pins_the_commit_and_restores_the_tracking_ref() {
    let fixture = fixture(|canonical, lock| {
        write_target(&canonical);
        set_commit_ref(&lock, COMMIT);
    });
    let base = base_preview(&fixture).await;
    let changes = fixture
        .manager
        .preview_update_changes(ScopeId::Global, "alpha".into(), base.id.clone())
        .await
        .unwrap();
    assert_eq!(changes.evidence.kind, "git");
    assert!(changes.evidence.label.contains(&COMMIT[..12]));
    assert_eq!(changes.stats.modified, 1);
    assert_eq!(changes.stats.added, 1);
    assert_eq!(changes.files.len(), 2);
    let pinned = changes
        .command_preview
        .entries
        .first()
        .and_then(|entry| entry.command.as_deref())
        .expect("pinned command");
    assert!(pinned.contains(&format!("acme/skills#{COMMIT}")));
    let commits = fixture.archive.commits.lock().unwrap().clone();
    assert_eq!(commits, vec![("acme/skills".into(), Some("main".into()))]);

    let (sink, mut receiver) = sink();
    fixture
        .manager
        .start_update_with_preview(
            ScopeId::Global,
            vec!["alpha".into()],
            changes.command_preview.id.clone(),
            sink,
        )
        .await
        .unwrap();
    let event = final_event(&mut receiver).await;
    assert_eq!(event.phase, TaskPhase::Completed, "{event:?}");
    let result = event.result.unwrap();
    assert_eq!(result.skills[0].status, TaskSkillStatus::Updated);

    let calls = fixture.executor.calls();
    assert_eq!(calls.len(), 1);
    assert!(
        calls[0]
            .args
            .iter()
            .any(|arg| arg == &format!("acme/skills#{COMMIT}")),
        "{:?}",
        calls[0].args
    );
    let lock = crate::lock::LockFile::read(&fixture.paths.lock_path()).unwrap();
    assert_eq!(
        lock.get("alpha").unwrap().reference.as_deref(),
        Some("main")
    );
    assert_eq!(
        fs::read_to_string(fixture.canonical.join("SKILL.md")).unwrap(),
        TARGET_SKILL
    );
    assert!(
        fixture.canonical.join("scripts/new.sh").exists(),
        "target files were installed"
    );
    let fingerprint = crate::baseline::fingerprint_folder(&fixture.canonical)
        .unwrap()
        .content_hash;
    assert_eq!(fingerprint, changes.target_fingerprint);

    // Consumed confirmations cannot be replayed.
    let (sink, _receiver) = super::sink();
    let replay = fixture
        .manager
        .start_update_with_preview(
            ScopeId::Global,
            vec!["alpha".into()],
            changes.command_preview.id,
            sink,
        )
        .await;
    assert!(replay.is_err());
}

#[tokio::test]
async fn local_changes_after_the_preview_block_the_pinned_start() {
    let fixture = fixture(|canonical, lock| {
        write_target(&canonical);
        set_commit_ref(&lock, COMMIT);
    });
    let base = base_preview(&fixture).await;
    let changes = fixture
        .manager
        .preview_update_changes(ScopeId::Global, "alpha".into(), base.id.clone())
        .await
        .unwrap();
    fs::write(fixture.canonical.join("SKILL.md"), "edited after preview").unwrap();
    let (sink, _receiver) = sink();
    let error = fixture
        .manager
        .start_update_with_preview(
            ScopeId::Global,
            vec!["alpha".into()],
            changes.command_preview.id,
            sink,
        )
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::CliCommandChanged);
    assert!(fixture.executor.calls().is_empty());
}

#[tokio::test]
async fn local_changes_during_backup_block_git_updates() {
    for with_change_preview in [false, true] {
        let fixture = fixture(|_, _| panic!("the installer must not run"));
        let base = base_preview(&fixture).await;
        let preview_id = if with_change_preview {
            fixture
                .manager
                .preview_update_changes(ScopeId::Global, "alpha".into(), base.id)
                .await
                .unwrap()
                .command_preview
                .id
        } else {
            base.id
        };
        let (sink, mut receiver) = sink();
        let skill_file = fixture.canonical.join("SKILL.md");
        let edit_during_backup = Arc::new(move |event: TaskEvent| {
            if event.phase == TaskPhase::Backup {
                fs::write(&skill_file, "edit during backup\n").unwrap();
            }
            sink(event);
        });
        fixture
            .manager
            .start_update_with_preview(
                ScopeId::Global,
                vec!["alpha".into()],
                preview_id,
                edit_during_backup,
            )
            .await
            .unwrap();
        let result = final_event(&mut receiver).await.result.unwrap();
        assert_eq!(result.skills[0].status, TaskSkillStatus::Failed);
        assert_eq!(
            result.skills[0].error.as_ref().unwrap().code,
            ErrorCode::CliCommandChanged
        );
        assert_eq!(
            fs::read_to_string(fixture.canonical.join("SKILL.md")).unwrap(),
            "edit during backup\n"
        );
        assert!(fixture.executor.calls().is_empty());
    }
}

#[tokio::test]
async fn written_content_that_differs_from_the_preview_is_not_reported_as_success() {
    let fixture = fixture(|canonical, lock| {
        fs::write(canonical.join("SKILL.md"), "unexpected upstream content").unwrap();
        set_commit_ref(&lock, COMMIT);
    });
    let base = base_preview(&fixture).await;
    let changes = fixture
        .manager
        .preview_update_changes(ScopeId::Global, "alpha".into(), base.id.clone())
        .await
        .unwrap();
    let (sink, mut receiver) = sink();
    fixture
        .manager
        .start_update_with_preview(
            ScopeId::Global,
            vec!["alpha".into()],
            changes.command_preview.id.clone(),
            sink,
        )
        .await
        .unwrap();
    let event = final_event(&mut receiver).await;
    assert_eq!(event.phase, TaskPhase::Completed);
    let result = event.result.unwrap();
    assert_eq!(result.skills[0].status, TaskSkillStatus::Failed);
    assert_eq!(
        result.skills[0].error.as_ref().unwrap().code,
        ErrorCode::VerifyFailed
    );
    // ADR-0047 (Q3): tracking ref is restored after a CLI write even though
    // target verification failed, so later checks do not stick on the commit.
    let lock = crate::lock::LockFile::read(&fixture.paths.lock_path()).unwrap();
    assert_eq!(
        lock.get("alpha").unwrap().reference.as_deref(),
        Some("main")
    );
}

#[test]
fn archive_skill_folder_resolution_matches_update_checks() {
    let raw = target_tar();
    let archive = SourceArchive::from_tar_gz(&raw, Default::default()).unwrap();
    assert!(archive.contains_file("skills/alpha/SKILL.md"));
    assert!(archive.contains_folder("skills/alpha"));
    assert!(!archive.contains_folder("skills/missing"));
}

#[tokio::test]
async fn strict_auto_update_runs_a_clean_pinned_target() {
    let fixture = fixture(|canonical, lock| {
        write_target(&canonical);
        set_commit_ref(&lock, COMMIT);
    });
    let base = base_preview(&fixture).await;
    let changes = fixture
        .manager
        .preview_update_changes(ScopeId::Global, "alpha".into(), base.id)
        .await
        .unwrap();
    let (sink, mut receiver) = sink();
    let started = fixture
        .manager
        .start_auto_update_skill(
            ScopeId::Global,
            "alpha".into(),
            changes.command_preview.id.clone(),
            fixture.enable_auto_update(),
            sink,
        )
        .await;

    assert!(matches!(started, crate::tasks::manager::AutoUpdateStart::Started(_)), "expected task start");
    let event = final_event(&mut receiver).await;
    assert_eq!(event.phase, TaskPhase::Completed, "{event:?}");
    assert_eq!(
        event.result.unwrap().skills[0].status,
        TaskSkillStatus::Updated
    );
    assert_eq!(fixture.executor.calls().len(), 1);
}

#[tokio::test]
async fn strict_auto_update_rejects_local_modification_before_writing() {
    let fixture = fixture(|canonical, lock| {
        write_target(&canonical);
        set_commit_ref(&lock, COMMIT);
    });
    let base = base_preview(&fixture).await;
    fs::write(fixture.canonical.join("SKILL.md"), "edited locally\n").unwrap();
    let changes = fixture
        .manager
        .preview_update_changes(ScopeId::Global, "alpha".into(), base.id)
        .await
        .unwrap();
    let (sink, mut receiver) = sink();
    let started = fixture
        .manager
        .start_auto_update_skill(
            ScopeId::Global,
            "alpha".into(),
            changes.command_preview.id.clone(),
            fixture.enable_auto_update(),
            sink,
        )
        .await;

    assert!(matches!(started, crate::tasks::manager::AutoUpdateStart::Started(_)), "expected task start");
    let event = final_event(&mut receiver).await;
    assert_eq!(event.phase, TaskPhase::Failed, "{event:?}");
    assert_eq!(
        event.error.unwrap().code,
        ErrorCode::AutoUpdateIneligible
    );
    assert!(fixture.executor.calls().is_empty());
}

#[tokio::test]
async fn strict_auto_update_rejects_copy_attachments_before_writing() {
    let fixture = fixture(|canonical, lock| {
        write_target(&canonical);
        set_commit_ref(&lock, COMMIT);
    });
    let claude = fixture.paths.home().join(".claude/skills/alpha");
    fs::create_dir_all(&claude).unwrap();
    fs::write(claude.join("SKILL.md"), LOCAL_SKILL).unwrap();
    let base = base_preview(&fixture).await;
    let changes = fixture
        .manager
        .preview_update_changes(ScopeId::Global, "alpha".into(), base.id)
        .await
        .unwrap();
    let (sink, mut receiver) = sink();
    let started = fixture
        .manager
        .start_auto_update_skill(
            ScopeId::Global,
            "alpha".into(),
            changes.command_preview.id.clone(),
            fixture.enable_auto_update(),
            sink,
        )
        .await;

    assert!(matches!(started, crate::tasks::manager::AutoUpdateStart::Started(_)), "expected task start");
    let event = final_event(&mut receiver).await;
    assert_eq!(event.phase, TaskPhase::Failed, "{event:?}");
    assert_eq!(
        event.error.unwrap().code,
        ErrorCode::AutoUpdateIneligible
    );
    assert!(fixture.executor.calls().is_empty());
}

#[tokio::test]
async fn auto_update_runner_executes_a_clean_policy_and_records_the_summary() {
    let fixture = fixture(|canonical, lock| {
        write_target(&canonical);
        set_commit_ref(&lock, COMMIT);
    });
    let policies = Arc::new(crate::skill_auto_update::Service::new(
        fixture.paths.clone(),
    ));
    policies
        .set_enabled(&ScopeId::Global, "alpha", true)
        .unwrap();
    let read_model = Arc::new(crate::read_model::ReadModel::new(
        fixture.paths.clone(),
    ));
    let run = crate::skill_auto_update_runner::run(
        fixture.manager.clone(),
        read_model,
        Arc::clone(&policies),
        ScopeId::Global,
        vec!["alpha".into()],
    )
    .await
    .unwrap()
    .expect("run should start");
    assert_eq!(run.summary.outcome, "ok");
    assert_eq!(run.summary.entries.len(), 1);
    assert_eq!(run.summary.entries[0].state, "updated");
    assert_eq!(fixture.executor.calls().len(), 1);
    let state = policies.state(&ScopeId::Global).unwrap();
    assert_eq!(
        state.last_run.as_ref().unwrap().entries[0].state,
        "updated"
    );
}

#[tokio::test]
async fn auto_update_runner_skips_when_disabled_during_the_preview() {
    let fixture = fixture(|_, _| panic!("the installer must not run"));
    let policies = fixture.enable_auto_update().service;
    let pause = Arc::new((Notify::new(), Notify::new()));
    *fixture.archive.commit_pause.lock().unwrap() = Some(Arc::clone(&pause));
    let run = tokio::spawn(crate::skill_auto_update_runner::run(
        fixture.manager.clone(),
        Arc::new(crate::read_model::ReadModel::new(fixture.paths.clone())),
        Arc::clone(&policies),
        ScopeId::Global,
        vec!["alpha".into()],
    ));
    tokio::time::timeout(Duration::from_secs(5), pause.0.notified())
        .await
        .unwrap();
    policies.set_enabled(&ScopeId::Global, "alpha", false).unwrap();
    pause.1.notify_one();
    let result = run.await.unwrap().unwrap().unwrap();
    assert_eq!(result.summary.entries[0].state, "skipped");
    assert_eq!(
        result.summary.entries[0].reason.as_deref(),
        Some("policy_disabled")
    );
    assert!(fixture.executor.calls().is_empty());
    assert_eq!(
        fs::read_to_string(fixture.canonical.join("SKILL.md")).unwrap(),
        LOCAL_SKILL
    );
}

#[tokio::test]
async fn auto_update_runner_skips_local_modification_without_writing() {
    let fixture = fixture(|canonical, lock| {
        write_target(&canonical);
        set_commit_ref(&lock, COMMIT);
    });
    let policies = Arc::new(crate::skill_auto_update::Service::new(
        fixture.paths.clone(),
    ));
    policies
        .set_enabled(&ScopeId::Global, "alpha", true)
        .unwrap();
    fs::write(fixture.canonical.join("SKILL.md"), "edited locally\n").unwrap();
    let read_model = Arc::new(crate::read_model::ReadModel::new(
        fixture.paths.clone(),
    ));
    let run = crate::skill_auto_update_runner::run(
        fixture.manager.clone(),
        read_model,
        Arc::clone(&policies),
        ScopeId::Global,
        vec!["alpha".into()],
    )
    .await
    .unwrap()
    .expect("run should start");
    assert_eq!(run.summary.outcome, "ok");
    assert_eq!(run.summary.entries[0].state, "skipped");
    assert_eq!(
        run.summary.entries[0].reason.as_deref(),
        Some("local_modified")
    );
    assert!(fixture.executor.calls().is_empty());
}
