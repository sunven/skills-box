//! Explicit compatibility check against installed CLIs. All configurations use temporary homes.
use serde_json::{Value, json};
use skills_box_lib::{
    cli::{CliRuntime, CliRuntimeProvider},
    error::AppError,
    independent_mcp::{Change, Host, Layer, Request, RuntimeAction, Service},
    native_plugins::Context,
    paths::AppPaths,
    process::tokio_executor::TokioExecutor,
    projects::ProjectRegistry,
    scope::ScopeId,
    tasks::{InventoryConflictProvider, TaskManager, TaskManagerConfig},
};
use std::{fs, sync::Arc};

struct HttpFixture(std::process::Child);
impl Drop for HttpFixture {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct UnusedSkillRuntime;
#[async_trait::async_trait]
impl CliRuntimeProvider for UnusedSkillRuntime {
    async fn cli_runtime(&self) -> Result<CliRuntime, AppError> {
        panic!("MCP operations must not invoke the Skills CLI")
    }
}

async fn save(service: &Service, host: Host, context: &Context, change: Change) {
    let page = service.read(host, context.clone()).await.unwrap();
    let preview = service
        .prepare(Request {
            host,
            context: context.clone(),
            fingerprint: page.snapshot.fingerprint,
            changes: vec![change],
        })
        .await
        .unwrap();
    let outcome = service.execute(preview.token).await.unwrap();
    assert_eq!(outcome.status, "succeeded", "{}", outcome.message);
}

#[tokio::test]
#[ignore = "installed Codex and Claude CLIs, temporary configurations, local MCP processes"]
async fn native_mcp_configuration_and_explicit_runtime_actions() {
    assert!(
        std::env::var_os("CODEX_HOME").is_none(),
        "unset CODEX_HOME for this isolated test"
    );
    assert!(
        std::env::var_os("CLAUDE_CONFIG_DIR").is_none(),
        "unset CLAUDE_CONFIG_DIR for this isolated test"
    );
    let dir = tempfile::tempdir().unwrap();
    let paths = AppPaths::new(dir.path().join("home"), dir.path().join("app"));
    paths.ensure_dirs().unwrap();
    let project_root = dir.path().join("project");
    fs::create_dir_all(&project_root).unwrap();
    assert!(
        std::process::Command::new("git")
            .args(["init", "--quiet"])
            .arg(&project_root)
            .status()
            .unwrap()
            .success()
    );
    let projects = Arc::new(ProjectRegistry::new(paths.clone()));
    let project = projects
        .add(project_root.to_str().unwrap())
        .unwrap()
        .project;
    let tasks = TaskManager::with_projects(
        Arc::new(UnusedSkillRuntime),
        Arc::new(TokioExecutor),
        Arc::new(InventoryConflictProvider::new(paths.clone())),
        paths.clone(),
        projects.clone(),
        TaskManagerConfig::default(),
    );
    let service = Service::new(paths.clone(), projects.clone(), tasks.clone());
    fs::create_dir_all(paths.home().join(".codex")).unwrap();
    fs::write(paths.home().join(".codex/config.toml"),format!("# native test\nmcp_oauth_credentials_store='file'\n[projects.{}]\ntrust_level='trusted'\n",serde_json::to_string(&project.root.to_string_lossy()).unwrap())).unwrap();
    let python = std::process::Command::new("/usr/bin/which")
        .arg("python3")
        .output()
        .unwrap();
    let definition = json!({"command":String::from_utf8(python.stdout).unwrap().trim(),"args":[format!("{}/tests/fixtures/mcp-server.py",env!("CARGO_MANIFEST_DIR"))]});
    let mut http = HttpFixture(
        std::process::Command::new(definition["command"].as_str().unwrap())
            .args([definition["args"][0].as_str().unwrap(), "--http"])
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let mut http_url = String::new();
    use std::io::BufRead;
    std::io::BufReader::new(http.0.stdout.take().unwrap())
        .read_line(&mut http_url)
        .unwrap();
    let http_url = http_url.trim();
    for host in [Host::Codex, Host::Claude] {
        let global = Context::default();
        let shared = Context {
            scope: ScopeId::project(project.id),
            layer: Layer::Project,
        };
        let local = Context {
            scope: shared.scope.clone(),
            layer: Layer::Local,
        };
        save(
            &service,
            host,
            &global,
            Change::put("fixture", Layer::User, definition.clone(), false),
        )
        .await;
        let page = service.read(host, global.clone()).await.unwrap();
        assert!(page.cli_available, "{:?}", page.cli_error);
        let checked = service
            .runtime_action(
                host,
                global.clone(),
                "fixture".into(),
                page.snapshot.fingerprint,
                RuntimeAction::Check,
            )
            .await
            .unwrap();
        assert_eq!(checked.status, "connected", "{}", checked.message);
        let remote = if host == Host::Claude {
            json!({"type":"http","url":"http://127.0.0.1:1/mcp"})
        } else {
            json!({"url":"http://127.0.0.1:1/mcp"})
        };
        // Codex merges fields across layers, so an HTTP override requires an HTTP base.
        save(
            &service,
            host,
            &global,
            Change::put("fixture", Layer::User, remote.clone(), true),
        )
        .await;
        save(
            &service,
            host,
            &shared,
            Change::put("fixture", Layer::Project, remote.clone(), false),
        )
        .await;
        if host == Host::Claude {
            save(
                &service,
                host,
                &local,
                Change::put("fixture", Layer::Local, definition.clone(), false),
            )
            .await;
            save(
                &service,
                host,
                &local,
                Change {
                    name: "fixture".into(),
                    layer: Layer::Local,
                    definition: None,
                    replace: false,
                    enabled: Some(false),
                },
            )
            .await;
            assert_eq!(
                service
                    .read(host, local.clone())
                    .await
                    .unwrap()
                    .snapshot
                    .entries[0]
                    .enabled,
                Some(false)
            );
            save(
                &service,
                host,
                &local,
                Change {
                    name: "fixture".into(),
                    layer: Layer::Local,
                    definition: None,
                    replace: false,
                    enabled: Some(true),
                },
            )
            .await;
            save(
                &service,
                host,
                &local,
                Change::remove("fixture", Layer::Local),
            )
            .await;
        } else {
            save(
                &service,
                host,
                &shared,
                Change {
                    name: "fixture".into(),
                    layer: Layer::Project,
                    definition: None,
                    replace: false,
                    enabled: Some(false),
                },
            )
            .await;
            save(
                &service,
                host,
                &shared,
                Change {
                    name: "fixture".into(),
                    layer: Layer::Project,
                    definition: None,
                    replace: false,
                    enabled: Some(true),
                },
            )
            .await;
        }
        if host == Host::Claude {
            fs::create_dir_all(project.root.join(".claude")).unwrap();
            fs::write(
                paths.home().join(".claude/settings.json"),
                r#"{"enableAllProjectMcpServers":true}"#,
            )
            .unwrap();
        }
        let http_definition = if host == Host::Claude {
            json!({"type":"http","url":http_url})
        } else {
            json!({"url":http_url})
        };
        save(
            &service,
            host,
            &shared,
            Change::put("fixture", Layer::Project, http_definition, true),
        )
        .await;
        let page = service.read(host, shared.clone()).await.unwrap();
        let checked = service
            .runtime_action(
                host,
                shared.clone(),
                "fixture".into(),
                page.snapshot.fingerprint,
                RuntimeAction::Check,
            )
            .await
            .unwrap();
        assert_eq!(
            checked.status, "connected",
            "HTTP {host:?}: {}",
            checked.message
        );
        save(
            &service,
            host,
            &shared,
            Change::put("fixture", Layer::Project, remote, true),
        )
        .await;
        let page = service.read(host, shared.clone()).await.unwrap();
        let login = service
            .runtime_action(
                host,
                shared.clone(),
                "fixture".into(),
                page.snapshot.fingerprint,
                RuntimeAction::Login,
            )
            .await
            .unwrap();
        assert_eq!(login.status, "failed", "local endpoint refuses OAuth");
        let page = service.read(host, shared.clone()).await.unwrap();
        let logout = service
            .runtime_action(
                host,
                shared.clone(),
                "fixture".into(),
                page.snapshot.fingerprint,
                RuntimeAction::Logout,
            )
            .await
            .unwrap();
        assert_eq!(logout.status, "completed", "{}", logout.message);
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}/mcp", listener.local_addr().unwrap());
        let remote = if host == Host::Claude {
            json!({"type":"http","url":url})
        } else {
            json!({"url":url})
        };
        save(
            &service,
            host,
            &shared,
            Change::put("fixture", Layer::Project, remote, true),
        )
        .await;
        let page = service.read(host, shared.clone()).await.unwrap();
        let clone = service.clone();
        let target = shared.clone();
        let login = tokio::spawn(async move {
            clone
                .runtime_action(
                    host,
                    target,
                    "fixture".into(),
                    page.snapshot.fingerprint,
                    RuntimeAction::Login,
                )
                .await
        });
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let connection = loop {
            if let Ok((stream, _)) = listener.accept() {
                break stream;
            }
            if login.is_finished() {
                let result = login.await.unwrap().unwrap();
                panic!(
                    "{host:?} login ended early {} {}",
                    result.status, result.message
                );
            }
            assert!(
                std::time::Instant::now() < deadline,
                "{host:?} native login did not reach the selected project endpoint"
            );
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        };
        service.cancel_action(host, &shared).unwrap();
        let result = tokio::time::timeout(std::time::Duration::from_secs(5), login)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert_eq!(result.status, "cancelled", "{}", result.message);
        assert!(tasks.active_mutation().is_none());
        drop(connection);
        save(
            &service,
            host,
            &shared,
            Change::remove("fixture", Layer::Project),
        )
        .await;
        let page = service.read(host, shared.clone()).await.unwrap();
        assert!(
            page.snapshot
                .entries
                .iter()
                .any(|e| e.layer == Layer::User && e.effective == Some(true))
        );
        save(
            &service,
            host,
            &global,
            Change::put("fixture", Layer::User, definition.clone(), true),
        )
        .await;
        let page = service.read(host, shared.clone()).await.unwrap();
        let checked = service
            .runtime_action(
                host,
                shared.clone(),
                "fixture".into(),
                page.snapshot.fingerprint,
                RuntimeAction::Check,
            )
            .await
            .unwrap();
        assert_eq!(checked.status, "connected", "{}", checked.message);
        save(
            &service,
            host,
            &global,
            Change::remove("fixture", Layer::User),
        )
        .await;
        assert!(
            service
                .read(host, global)
                .await
                .unwrap()
                .snapshot
                .entries
                .is_empty()
        );
    }
    // A registered nested project inherits the repository's native-only source.
    let nested_root = project.root.join("nested");
    fs::create_dir_all(&nested_root).unwrap();
    let nested = projects.add(nested_root.to_str().unwrap()).unwrap().project;
    let parent_context = Context {
        scope: project.scope(),
        layer: Layer::Project,
    };
    let nested_context = Context {
        scope: nested.scope(),
        layer: Layer::Project,
    };
    save(
        &service,
        Host::Codex,
        &parent_context,
        Change::put("ancestor", Layer::Project, definition.clone(), false),
    )
    .await;
    let page = service
        .read(Host::Codex, nested_context.clone())
        .await
        .unwrap();
    assert!(
        page.snapshot
            .entries
            .iter()
            .any(|e| e.name == "ancestor" && e.read_only_reason.is_some()),
        "{:?}",
        page.snapshot
    );
    let checked = service
        .runtime_action(
            Host::Codex,
            nested_context.clone(),
            "ancestor".into(),
            page.snapshot.fingerprint.clone(),
            RuntimeAction::Check,
        )
        .await
        .unwrap();
    assert_eq!(checked.status, "connected", "{}", checked.message);
    let preview = service
        .prepare(Request {
            host: Host::Codex,
            context: nested_context.clone(),
            fingerprint: page.snapshot.fingerprint.clone(),
            changes: vec![Change::put(
                "new",
                Layer::Project,
                definition.clone(),
                false,
            )],
        })
        .await
        .unwrap();
    let mut changed = definition.clone();
    changed["env"] = json!({"FIXTURE_REVISION":"two"});
    save(
        &service,
        Host::Codex,
        &parent_context,
        Change::put("ancestor", Layer::Project, changed, true),
    )
    .await;
    assert!(
        service
            .execute(preview.token)
            .await
            .err()
            .unwrap()
            .contains("变化")
    );
    assert!(
        service
            .runtime_action(
                Host::Codex,
                nested_context.clone(),
                "ancestor".into(),
                page.snapshot.fingerprint,
                RuntimeAction::Check
            )
            .await
            .err()
            .unwrap()
            .contains("变化")
    );
    save(
        &service,
        Host::Codex,
        &nested_context,
        Change::put("ancestor", Layer::Project, definition, false),
    )
    .await;
    let page = service
        .read(Host::Codex, nested_context.clone())
        .await
        .unwrap();
    let preview = service
        .prepare(Request {
            host: Host::Codex,
            context: nested_context,
            fingerprint: page.snapshot.fingerprint,
            changes: vec![Change::remove("ancestor", Layer::Project)],
        })
        .await
        .unwrap();
    assert!(
        preview
            .consequences
            .iter()
            .any(|c| c.contains(project.root.to_str().unwrap()) && c.contains("仍有"))
    );

    let user: Value =
        serde_json::from_slice(&fs::read(paths.home().join(".claude.json")).unwrap()).unwrap();
    assert!(user["mcpServers"].as_object().unwrap().is_empty());
}
