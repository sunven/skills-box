use super::*;
use crate::cli::preview::CliCommandRequest;
use crate::marketplace::{
    Coordinate,
    records::{Installation, Records},
};
use crate::scope::ScopeId;

struct Fixture {
    _tmp: tempfile::TempDir,
    paths: AppPaths,
    manager: TaskManager,
}
impl Fixture {
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let paths = AppPaths::new(tmp.path().join("home"), tmp.path().join("data"));
        paths.ensure_dirs().unwrap();
        for name in ["git-skill", "market-skill"] {
            let dir = paths.canonical_skills_dir().join(name);
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("SKILL.md"), format!("---\nname: {name}\n---\n")).unwrap();
            BaselineStore::new(&paths)
                .record_from_dir(name, &dir, true)
                .unwrap();
        }
        write_pre_lock(&paths, &["git-skill"]);
        let mut record = Installation::fixture(
            "market-skill",
            Coordinate::from_canonical("@publisher/market-skill").unwrap(),
            "1.0.0",
        );
        record.content_hash = "baseline".into();
        let mut records = Records::default();
        records.skills.insert(record.name.clone(), record);
        records.save(&paths.lock_path()).unwrap();
        // A private dummy executable plus scripted executor never probes user programs.
        fs::create_dir_all(paths.home().join(".local/bin")).unwrap();
        fs::write(paths.home().join(".local/bin/skillhub"), "dummy").unwrap();
        let executor =
            ScriptedExecutor::new().expect_any(ScriptedResponse::ok("skillhub 2025.1.0"));
        let manager = TaskManager::new(
            Arc::new(FakeRuntime::ok()),
            Arc::new(executor),
            Arc::new(FakeConflicts::default()),
            paths.clone(),
            TaskManagerConfig::default(),
        );
        Self {
            _tmp: tmp,
            paths,
            manager,
        }
    }
}

#[tokio::test]
async fn unavailable_marketplace_cli_only_skips_its_rows_and_keeps_the_confirmed_skip() {
    let f = Fixture::new();
    let names = vec!["git-skill".into(), "market-skill".into()];
    let preview = f
        .manager
        .preview_cli_commands(
            ScopeId::Global,
            CliCommandRequest::Update {
                skills: names.clone(),
            },
        )
        .await
        .unwrap();
    assert!(preview.marketplace_cli_required);
    assert!(
        preview
            .entries
            .iter()
            .find(|e| e.name == "git-skill")
            .unwrap()
            .command
            .is_some()
    );
    assert!(
        preview
            .entries
            .iter()
            .find(|e| e.name == "market-skill")
            .unwrap()
            .command
            .is_none()
    );
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    f.manager
        .start_update_with_preview(
            ScopeId::Global,
            names,
            Some(preview.id),
            Arc::new(move |event| {
                let _ = tx.send(event);
            }),
        )
        .await
        .unwrap();
    let result = loop {
        let event = rx.recv().await.unwrap();
        if event.phase.is_final() {
            break event.result.unwrap();
        }
    };
    let skipped = result
        .skills
        .iter()
        .find(|row| row.name == "market-skill")
        .unwrap();
    assert_eq!(skipped.status, TaskSkillStatus::Skipped);
    assert_eq!(
        skipped.error.as_ref().unwrap().code,
        ErrorCode::MarketplaceCliUnavailable
    );
    assert_eq!(
        Records::read(&f.paths.lock_path()).unwrap().skills["market-skill"].version,
        "1.0.0"
    );
}
