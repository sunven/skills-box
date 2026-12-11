use super::*;
use crate::update::github::{GitHubFetchError, GitHubTreeClient, RemoteTree, RemoteTreeEntry};
use crate::update::{SystemClock, UpdateService};
use std::path::Path;

fn write_skill(path: &Path, contents: &str) {
    fs::create_dir_all(path).unwrap();
    fs::write(path.join("SKILL.md"), contents).unwrap();
}

fn copy_request(scope: &ScopeId, names: &[&str], agents: &[&str]) -> BatchRequest {
    BatchRequest {
        skill_ids: names.iter().map(|name| scope.skill_id(name)).collect(),
        ..Fixture::request(BatchAction::CopyToGlobal, &[], agents)
    }
}

fn register(fixture: &Fixture, root: &Path) -> ScopeId {
    fixture
        .manager
        .inner
        .projects
        .add(root.to_str().unwrap())
        .unwrap()
        .project
        .scope()
}

struct UpstreamReview;

#[async_trait::async_trait]
impl GitHubTreeClient for UpstreamReview {
    async fn fetch_tree(
        &self,
        source: &str,
        reference: Option<&str>,
    ) -> Result<RemoteTree, GitHubFetchError> {
        assert_eq!(source, "acme/skills");
        assert_eq!(reference, Some("main"));
        Ok(RemoteTree::new(
            "a".repeat(40),
            false,
            BTreeMap::from([
                (
                    "skills/review".into(),
                    RemoteTreeEntry::new("tree", "b".repeat(40), None),
                ),
                (
                    "skills/review/SKILL.md".into(),
                    RemoteTreeEntry::new("blob", "c".repeat(40), None),
                ),
            ]),
        ))
    }
}

#[tokio::test]
async fn managed_copies_keep_local_content_and_check_updates_in_global() {
    let fixture = Fixture::new();
    let root = fixture.project_root();
    let review = root.join(".agents/skills/review");
    write_skill(&review, "# Review\n");
    fs::create_dir(review.join("references")).unwrap();
    fs::write(
        review.join("references/checklist.md"),
        "Project checklist\n",
    )
    .unwrap();
    write_skill(&root.join(".agents/skills/legacy"), "# Legacy\n");
    let records = serde_json::json!({"version":1,"skills":{
        "review":{"source":"acme/skills","sourceType":"github","ref":"main","skillPath":"skills/review/SKILL.md","computedHash":"old"},
        "legacy":{"source":"acme/skills","sourceType":"github","computedHash":"old"}
    }}).to_string();
    fs::write(root.join("skills-lock.json"), &records).unwrap();
    let scope = register(&fixture, &root);
    let preview = fixture
        .manager
        .preview_batch(
            scope.clone(),
            copy_request(&scope, &["review", "legacy"], &["claude-code"]),
            HashMap::new(),
        )
        .await
        .unwrap();
    assert!(
        preview.targets.iter().all(|target| target.eligible),
        "{:?}",
        preview.targets
    );
    assert!(
        preview.targets[2]
            .reason
            .as_deref()
            .unwrap()
            .contains("缺少")
    );
    assert_eq!(
        statuses(&fixture.execute_preview(&preview).await),
        [BatchStatus::Success; 4]
    );

    let lock = crate::lock::LockFile::read(&fixture.paths.lock_path()).unwrap();
    let entry = lock.get("review").unwrap();
    assert_eq!(
        entry.skill_folder_hash,
        "0e3243d641b2e7005ab3e4ae39ecb713556a1770"
    );
    assert_eq!(entry.reference.as_deref(), Some("main"));
    assert_eq!(entry.skill_path.as_deref(), Some("skills/review/SKILL.md"));
    assert!(
        BaselineStore::new(&fixture.paths)
            .load("review")
            .unwrap()
            .verified
    );
    assert_eq!(
        fs::read_to_string(root.join("skills-lock.json")).unwrap(),
        records
    );
    fs::remove_dir_all(review).unwrap();
    assert_eq!(
        fs::read_to_string(
            fixture
                .paths
                .home()
                .join(".claude/skills/review/references/checklist.md")
        )
        .unwrap(),
        "Project checklist\n",
    );

    let updater = UpdateService::with_dependencies(
        fixture.paths.clone(),
        Arc::new(UpstreamReview),
        Arc::new(SystemClock),
        Default::default(),
    );
    let report = updater
        .check(Some(vec!["review".into(), "legacy".into()]))
        .await
        .unwrap();
    let states: BTreeMap<_, _> = report
        .skills
        .into_iter()
        .map(|result| (result.name, result.state))
        .collect();
    assert_eq!(states["review"], UpdateState::Update);
    assert_eq!(states["legacy"], UpdateState::Unknown);
}

#[tokio::test]
async fn previews_same_name_and_project_source_conflicts_without_overwriting() {
    let fixture = Fixture::new();
    let root = fixture.project_root();
    for name in ["alpha", "beta", "stale", "linked", "agent-only", "external"] {
        write_skill(
            &root.join(".agents/skills").join(name),
            &format!("# {name}\n"),
        );
    }
    fs::write(root.join(".agents/skills/beta/extra.md"), "An extra file").unwrap();
    fs::write(root.join("README.md"), "Project content").unwrap();
    std::os::unix::fs::symlink(
        "../../../README.md",
        root.join(".agents/skills/external/outside"),
    )
    .unwrap();
    std::os::unix::fs::symlink(
        root.join(".agents/skills/linked"),
        fixture.paths.canonical_skills_dir().join("linked"),
    )
    .unwrap();
    write_skill(
        &fixture.paths.home().join(".claude/skills/agent-only"),
        "# agent-only\n",
    );
    write_skill(&root.join(".claude/skills/copies"), "# one\n");
    write_skill(&root.join(".workbuddy/skills/copies"), "# two\n");
    let mut lock: serde_json::Value =
        serde_json::from_slice(&fs::read(fixture.paths.lock_path()).unwrap()).unwrap();
    lock["skills"]["stale"] = lock["skills"]["gamma"].clone();
    fs::write(fixture.paths.lock_path(), lock.to_string()).unwrap();
    let scope = register(&fixture, &root);
    let names = [
        "alpha",
        "beta",
        "stale",
        "linked",
        "agent-only",
        "external",
        "copies",
    ];
    let preview = fixture
        .manager
        .preview_batch(
            scope.clone(),
            copy_request(&scope, &names, &["claude-code"]),
            HashMap::new(),
        )
        .await
        .unwrap();
    assert!(!preview.targets[0].eligible);
    assert!(
        preview.targets[0]
            .reason
            .as_deref()
            .unwrap()
            .contains("复用")
    );
    assert!(preview.targets[1].eligible);
    for (name, reason) in [
        ("beta", "冲突"),
        ("stale", "安装记录"),
        ("linked", "同名符号链接"),
        ("agent-only", "同名 Agent"),
        ("external", "有效相对链接"),
        ("copies", "副本内容不同"),
    ] {
        let row = preview
            .targets
            .iter()
            .find(|row| row.name == name && row.agent_id.is_none())
            .unwrap();
        assert!(!row.eligible);
        assert!(row.reason.as_deref().unwrap().contains(reason), "{row:?}");
    }
    let result = fixture.execute_preview(&preview).await;
    assert_eq!(
        statuses(&result)
            .iter()
            .filter(|status| **status == BatchStatus::Success)
            .count(),
        1
    );
    assert!(
        fixture
            .paths
            .home()
            .join(".claude/skills/alpha")
            .is_symlink()
    );
    assert!(
        !fixture
            .paths
            .canonical_skills_dir()
            .join("beta/extra.md")
            .exists()
    );
}

#[tokio::test]
async fn retry_attaches_after_a_failed_mount_without_copying_again() {
    use std::os::unix::fs::PermissionsExt;

    let fixture = Fixture::new();
    let agent = fixture.paths.home().join(".claude/skills");
    let readonly = fs::Permissions::from_mode(0o555);
    let writable = fs::metadata(&agent).unwrap().permissions();
    fs::set_permissions(&agent, readonly.clone()).unwrap();
    let probe = agent.join("probe");
    let can_bypass_mode = fs::write(&probe, "").is_ok();
    fs::set_permissions(&agent, writable.clone()).unwrap();
    if can_bypass_mode {
        fs::remove_file(probe).unwrap();
        return;
    }
    let root = fixture.project_root();
    write_skill(&root.join(".agents/skills/review"), "# Review\n");
    fs::write(
        root.join("skills-lock.json"),
        serde_json::json!({"version":1,"skills":{"review":{
            "source":"acme/skills","sourceType":"github","skillPath":"review/SKILL.md","computedHash":"old"
        }}}).to_string(),
    ).unwrap();
    let scope = register(&fixture, &root);
    let mut request = copy_request(&scope, &["review"], &["claude-code"]);
    let preview = fixture
        .manager
        .preview_batch(scope.clone(), request.clone(), HashMap::new())
        .await
        .unwrap();
    let (tx, mut rx) = mpsc::unbounded_channel();
    let agent_path = agent.clone();
    let events: EventSink = Arc::new(move |event| {
        if matches!(event.phase, TaskPhase::Verifying) && event.completed == Some(1) {
            fs::set_permissions(&agent_path, readonly.clone()).unwrap();
        }
        let _ = tx.send(event);
    });
    fixture
        .manager
        .start_batch(scope.clone(), Fixture::confirmation(&preview), events)
        .await
        .unwrap();
    let result = finished(&mut rx).await;
    fs::set_permissions(&agent, writable).unwrap();
    assert_eq!(
        statuses(&result),
        [BatchStatus::Success, BatchStatus::Failed]
    );
    let lock = fs::read(fixture.paths.lock_path()).unwrap();
    assert!(
        fixture
            .paths
            .canonical_skills_dir()
            .join("review/SKILL.md")
            .exists()
    );

    request.target_keys = Some(vec![preview.targets[1].key.clone()]);
    let retry = fixture
        .manager
        .preview_batch(scope, request, HashMap::new())
        .await
        .unwrap();
    assert_eq!(retry.targets.len(), 1);
    assert_eq!(retry.targets[0].operation.as_deref(), Some("attach"));
    assert_eq!(
        statuses(&fixture.execute_preview(&retry).await),
        [BatchStatus::Success]
    );
    assert!(agent.join("review").is_symlink());
    assert_eq!(fs::read(fixture.paths.lock_path()).unwrap(), lock);
}
