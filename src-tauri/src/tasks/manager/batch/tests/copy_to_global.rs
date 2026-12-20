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
        let mut entries = BTreeMap::new();
        for name in ["review", "matching"] {
            entries.insert(
                format!("skills/{name}"),
                RemoteTreeEntry::new("tree", "88ed730aae229535863243eae4e5310928ad4ca8", None),
            );
            entries.insert(
                format!("skills/{name}/SKILL.md"),
                RemoteTreeEntry::new("blob", "3002e3245833c90af5e283ce90e2c1cf0dcc1d4d", None),
            );
            entries.insert(
                format!("skills/{name}/references"),
                RemoteTreeEntry::new("tree", "741d5ee84046f9f8d2451cbc2bb83a3d36ec029a", None),
            );
        }
        Ok(RemoteTree::new("a".repeat(40), false, entries))
    }
}

#[tokio::test]
async fn managed_copies_keep_local_content_and_check_updates_in_global() {
    let fixture = Fixture::new();
    let root = fixture.project_root();
    let review = root.join(".agents/skills/review");
    for (name, metadata) in [
        ("review", "{\"local\":true}\n"),
        ("matching", "{\"local\":false}\n"),
    ] {
        let skill = root.join(".agents/skills").join(name);
        write_skill(&skill, "# Review\n");
        fs::create_dir(skill.join("references")).unwrap();
        fs::write(skill.join("references/checklist.md"), "Project checklist\n").unwrap();
        fs::write(skill.join("references/metadata.json"), metadata).unwrap();
    }
    write_skill(&root.join(".agents/skills/legacy"), "# Legacy\n");
    let records = serde_json::json!({"version":1,"skills":{
        "review":{"source":"acme/skills","sourceType":"github","ref":"main","skillPath":"skills/review/SKILL.md","computedHash":"old"},
        "matching":{"source":"acme/skills","sourceType":"github","ref":"main","skillPath":"skills/matching/SKILL.md","computedHash":"old"},
        "legacy":{"source":"acme/skills","sourceType":"github","computedHash":"old"}
    }}).to_string();
    fs::write(root.join("skills-lock.json"), &records).unwrap();
    let scope = register(&fixture, &root);
    let preview = fixture
        .manager
        .preview_batch(
            scope.clone(),
            copy_request(&scope, &["review", "legacy", "matching"], &["claude-code"]),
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
        [BatchStatus::Success; 6]
    );

    let lock = crate::lock::LockFile::read(&fixture.paths.lock_path()).unwrap();
    let entry = lock.get("review").unwrap();
    assert_eq!(
        entry.skill_folder_hash,
        "e28f33460be29d51d414ce11615644f1d26712ff"
    );
    let installed = entry.installed_at.as_deref().unwrap();
    assert_eq!(installed.as_bytes().get(10), Some(&b'T'));
    assert!(installed.ends_with('Z'));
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
        .check(Some(vec![
            "review".into(),
            "matching".into(),
            "legacy".into(),
        ]))
        .await
        .unwrap();
    let states: BTreeMap<_, _> = report
        .skills
        .into_iter()
        .map(|result| (result.name, result.state))
        .collect();
    assert_eq!(states["review"], UpdateState::Update);
    assert_eq!(states["matching"], UpdateState::Current);
    assert_eq!(states["legacy"], UpdateState::Unknown);
}

#[tokio::test]
async fn records_a_global_content_hash_for_git_skills_with_unicode_paths() {
    let fixture = Fixture::new();
    let root = fixture.project_root();
    let source = root.join(".agents/skills/review");
    write_skill(&source, "# Review\n");
    fs::create_dir(source.join("references")).unwrap();
    fs::write(source.join("references/清单.md"), "你好\n").unwrap();
    fs::write(source.join("references/é.md"), "é\n").unwrap();
    fs::write(
        root.join("skills-lock.json"),
        serde_json::json!({"version":1,"skills":{"review":{
            "source":"https://gitlab.com/acme/skills.git","sourceType":"gitlab",
            "skillPath":"review/SKILL.md","computedHash":"old"
        }}})
        .to_string(),
    )
    .unwrap();
    let scope = register(&fixture, &root);
    let preview = fixture
        .manager
        .preview_batch(
            scope.clone(),
            copy_request(&scope, &["review"], &[]),
            HashMap::new(),
        )
        .await
        .unwrap();
    assert_eq!(
        statuses(&fixture.execute_preview(&preview).await),
        [BatchStatus::Success]
    );
    let lock = crate::lock::LockFile::read(&fixture.paths.lock_path()).unwrap();
    assert_eq!(
        lock.get("review").unwrap().skill_folder_hash,
        "62ed1f1d6917bdde261652d7da5824d33d6568bfcb293ab2f615c7b753cfc0a9",
    );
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
    crate::fsutil::test_symlink(
        "../../../README.md",
        root.join(".agents/skills/external/outside"),
    )
    .unwrap();
    crate::fsutil::test_symlink(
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
    write_skill(&root.join(".agents/skills/agent-alias"), "# Project copy\n");
    write_skill(
        &fixture.paths.home().join(".claude/skills/agent-alias"),
        "# Existing agent copy\n",
    );
    fs::write(
        root.join("skills-lock.json"),
        serde_json::json!({"version":1,"skills":{"Agent Alias":{
            "source":"acme/skills","sourceType":"github","skillPath":"agent-alias/SKILL.md","computedHash":"old"
        }}}).to_string(),
    ).unwrap();
    let nonportable = root.join(".claude/skills/nonportable");
    write_skill(&nonportable, "# Link\n");
    crate::fsutil::test_symlink(
        "../../../.claude/skills/nonportable/SKILL.md",
        nonportable.join("link.md"),
    )
    .unwrap();
    let peer_dependent = root.join(".agents/skills/peer-dependent");
    write_skill(&peer_dependent, "# Link\n");
    fs::create_dir(root.join(".agents/skills/helper")).unwrap();
    crate::fsutil::test_symlink(
        "../helper/../peer-dependent/SKILL.md",
        peer_dependent.join("link.md"),
    )
    .unwrap();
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
        "Agent Alias",
        "nonportable",
        "peer-dependent",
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
        ("Agent Alias", "同名 Agent"),
        ("nonportable", "有效相对链接"),
        ("peer-dependent", "有效相对链接"),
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
async fn copies_into_an_independent_symlinked_global_store() {
    let fixture = Fixture::new();
    let root = fixture.project_root();
    write_skill(&root.join(".agents/skills/review"), "# Review\n");
    let canonical = fixture.paths.canonical_skills_dir();
    let shared = fixture.paths.home().join("global-skills");
    fs::rename(&canonical, &shared).unwrap();
    crate::fsutil::test_symlink(&shared, canonical).unwrap();
    let scope = register(&fixture, &root);
    let preview = fixture
        .manager
        .preview_batch(
            scope.clone(),
            copy_request(&scope, &["review"], &[]),
            HashMap::new(),
        )
        .await
        .unwrap();
    assert_eq!(
        statuses(&fixture.execute_preview(&preview).await),
        [BatchStatus::Success]
    );
    assert_eq!(
        fs::read_to_string(shared.join("review/SKILL.md")).unwrap(),
        "# Review\n"
    );
}

#[tokio::test]
async fn replacing_the_source_project_stops_the_global_batch() {
    let fixture = Fixture::new();
    let root = fixture.project_root();
    let names = ["review", "later", "last"];
    for name in names {
        write_skill(&root.join(".agents/skills").join(name), "# Project skill\n");
    }
    let scope = register(&fixture, &root);
    let preview = fixture
        .manager
        .preview_batch(
            scope.clone(),
            copy_request(&scope, &names, &[]),
            HashMap::new(),
        )
        .await
        .unwrap();
    let (tx, mut rx) = mpsc::unbounded_channel();
    let project = root.clone();
    let events: EventSink = Arc::new(move |event| {
        if matches!(event.phase, TaskPhase::Verifying) && event.completed == Some(1) {
            fs::rename(&project, project.with_extension("original")).unwrap();
            fs::create_dir(&project).unwrap();
        }
        let _ = tx.send(event);
    });
    fixture
        .manager
        .start_batch(scope, Fixture::confirmation(&preview), events)
        .await
        .unwrap();
    let result = finished(&mut rx).await;
    assert_eq!(
        statuses(&result),
        [
            BatchStatus::Success,
            BatchStatus::Failed,
            BatchStatus::NotExecuted
        ]
    );
    assert_eq!(
        result.batch.unwrap().rows[1].error.as_ref().unwrap().code,
        ErrorCode::ProjectRootUnavailable
    );
}

#[cfg(unix)]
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
