use super::*;

#[tokio::test]
async fn runtime_discovery_file_fingerprint_and_target_errors_precede_writing_records() {
    let f = Fixture::new();
    f.write(&f.user(Host::Codex), "[");
    f.env.available.store(false, Ordering::SeqCst);
    let action = || {
        f.service.runtime_action(
            Host::Codex,
            Context::default(),
            "missing".into(),
            "stale".into(),
            RuntimeAction::Check,
        )
    };
    assert_eq!(error(action().await), "CLI unavailable");
    f.env.available.store(true, Ordering::SeqCst);
    assert!(error(action().await).contains("TOML 无法解析"));
    f.write(&f.user(Host::Codex), OLD);
    assert!(error(action().await).contains("配置已变化"));
    let page = f
        .service
        .read(Host::Codex, Context::default())
        .await
        .unwrap();
    assert!(
        error(
            f.service
                .runtime_action(
                    Host::Codex,
                    Context::default(),
                    "missing".into(),
                    page.snapshot.fingerprint,
                    RuntimeAction::Check
                )
                .await
        )
        .contains("配置已不存在")
    );
    assert!(!f.record_path(Host::Codex).exists());
    assert!(f.tasks.active_mutation().is_none());
    assert!(f.calls("mcp_status").is_empty());
}

#[tokio::test]
async fn codex_checks_parse_native_status_without_running_authorization_commands() {
    let f = Fixture::new();
    f.write(&f.user(Host::Codex), OLD);
    for (status, label) in [
        ("connected", "已连接"),
        ("authenticationRequired", "需要授权"),
        ("failed", "连接失败"),
        ("disabled", "已禁用"),
        ("cancelled", "已取消"),
        ("starting", "正在连接"),
        ("notStarted", "尚未启动"),
        ("future", "连接状态未知"),
    ] {
        *f.env.io.status.lock().unwrap() = Ok(
            json!({"data":[{"name":"other"},{"name":"docs","runtimeStatus":status,"authStatus":"authorized","tools":{"tool":{}}}]}),
        );
        let result = f
            .action(Host::Codex, &Context::default(), RuntimeAction::Check)
            .await
            .unwrap();
        assert_eq!(result.status, status);
        assert_eq!(
            result.message,
            format!("{label}，认证状态 authorized，工具数 1。")
        );
        assert_eq!(result.checked_at, 1_000_000);
        assert_eq!(f.record(Host::Codex)["phase"], "finished");
    }
    *f.env.io.status.lock().unwrap() = Ok(json!({"data":[{"name":"docs"}]}));
    let unknown = f
        .action(Host::Codex, &Context::default(), RuntimeAction::Check)
        .await
        .unwrap();
    assert_eq!(unknown.status, "unknown");
    assert!(unknown.message.contains("认证状态 未知，工具数 0"));
    *f.env.io.status.lock().unwrap() = Ok(json!({"data":[]}));
    let missing = f
        .action(Host::Codex, &Context::default(), RuntimeAction::Check)
        .await
        .unwrap();
    assert_eq!(missing.status, "failed");
    assert!(missing.message.contains("未返回该 MCP"));
    assert!(f.calls("run_mcp").is_empty());
}

#[tokio::test]
async fn claude_checks_scope_before_status_or_authorization_for_every_layer() {
    for layer in [Layer::User, Layer::Project, Layer::Local] {
        let f = Fixture::new();
        f.write(
            &f.user(Host::Claude),
            r#"{"mcpServers":{"docs":{"command":"user-server"}}}"#,
        );
        if layer != Layer::User {
            f.write(
                &f.project_root.join(".mcp.json"),
                r#"{"mcpServers":{"docs":{"command":"project-server"}}}"#,
            );
        }
        if layer == Layer::Local {
            f.write(&f.user(Host::Claude), serde_json::to_vec(&json!({
                "mcpServers":{"docs":{"command":"user-server"}},
                "projects":{f.project_root.to_string_lossy().to_string():{"mcpServers":{"docs":{"command":"local-server"}}}}
            })).unwrap());
        }
        let context = if layer == Layer::User {
            Context::default()
        } else {
            Context {
                layer,
                ..f.project.clone()
            }
        };
        let expected = match layer {
            Layer::User => "User",
            Layer::Project => "Project",
            Layer::Local => "Local",
        };
        for action in [
            RuntimeAction::Check,
            RuntimeAction::Login,
            RuntimeAction::Logout,
        ] {
            *f.env.io.command.lock().unwrap() = Box::new(|_, args, _| {
                assert_eq!(args, &["mcp", "get", "--", "docs"]);
                Ok((true, "Scope: Other\nStatus: Connected".into()))
            });
            let result = f.action(Host::Claude, &context, action).await.unwrap();
            assert_eq!(result.status, "failed");
            assert!(result.message.contains("其他配置层"));
        }
        for (status, expected_status) in [
            ("Pending approval", "approval_required"),
            ("Disabled", "disabled"),
            ("Needs authentication", "authenticationRequired"),
            ("Authentication required", "authenticationRequired"),
            ("Connected", "connected"),
            ("Disconnected", "unknown"),
            ("Failed", "failed"),
            ("future", "unknown"),
        ] {
            *f.env.io.command.lock().unwrap() = Box::new(move |_, args, _| {
                assert_eq!(args, &["mcp", "get", "--", "docs"]);
                // Existing behavior uses Scope/Status even when the get exit code is nonzero.
                Ok((false, format!("Scope: {expected} config\nStatus: {status}")))
            });
            assert_eq!(
                f.action(Host::Claude, &context, RuntimeAction::Check)
                    .await
                    .unwrap()
                    .status,
                expected_status
            );
        }
        for (action, verb) in [
            (RuntimeAction::Login, "login"),
            (RuntimeAction::Logout, "logout"),
        ] {
            *f.env.io.command.lock().unwrap() = Box::new(move |_, args, _| {
                if args[1] == "get" {
                    return Ok((true, format!("Scope: {expected}")));
                }
                assert_eq!(args, &["mcp", verb, "--", "docs"]);
                Ok((true, String::new()))
            });
            assert_eq!(
                f.action(Host::Claude, &context, action)
                    .await
                    .unwrap()
                    .status,
                "completed"
            );
        }
        assert!(f.calls("mcp_status").is_empty());
        assert!(f.calls("config/read").is_empty());
    }
}

#[tokio::test]
async fn codex_authorization_profiles_use_effective_definition_and_existing_credentials_then_drop()
{
    let f = Fixture::new();
    f.write(&f.user(Host::Codex), OLD);
    let credentials = f.paths.home().join(".codex/.credentials.json");
    f.write(&credentials, b"keep credentials");
    f.native(json!({"docs":{"url":"https://effective.invalid/mcp","http_headers":{"Authorization":"private"},"unused":null}}));
    {
        let mut native = f.env.io.native.lock().unwrap();
        let config = &mut native.as_mut().unwrap()["config"];
        config["mcp_oauth_credentials_store"] = json!("file");
        config["mcp_oauth_callback_port"] = json!(12345);
        config["mcp_oauth_callback_url"] = json!("http://localhost/callback");
        config["mcp_enterprise_managed_auth"] = json!(true);
        config["auth_keyring_backend"] = json!("file");
        config["unrelated"] = json!("must not copy");
    }
    let seen = Arc::new(Mutex::new(vec![]));
    for (action, verb, failure) in [
        (RuntimeAction::Login, "login", false),
        (RuntimeAction::Logout, "logout", true),
    ] {
        let paths = seen.clone();
        *f.env.io.command.lock().unwrap() = Box::new(move |root, args, _| {
            assert_eq!(args[0], "-p");
            assert_eq!(&args[2..], &["mcp", verb, "--", "docs"]);
            let path = root.join(format!("{}.config.toml", args[1]));
            let profile: Value =
                toml_edit::de::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
            assert_eq!(
                profile["mcp_servers"]["docs"]["url"],
                "https://effective.invalid/mcp"
            );
            assert_eq!(
                profile["mcp_servers"]["docs"]["http_headers"]["Authorization"],
                "private"
            );
            assert!(profile["mcp_servers"]["docs"].get("unused").is_none());
            assert_eq!(profile["mcp_oauth_credentials_store"], "file");
            assert_eq!(profile["mcp_oauth_callback_port"], 12345);
            assert_eq!(
                profile["mcp_oauth_callback_url"],
                "http://localhost/callback"
            );
            assert_eq!(profile["mcp_enterprise_managed_auth"], true);
            assert_eq!(profile["auth_keyring_backend"], "file");
            assert!(profile.get("unrelated").is_none());
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o077, 0);
            }
            paths.lock().unwrap().push(path);
            if failure {
                Err("authorization transport failed".into())
            } else {
                Ok((true, String::new()))
            }
        });
        let result = f.action(Host::Codex, &f.project, action).await.unwrap();
        assert_eq!(result.status, if failure { "failed" } else { "completed" });
        assert!(seen.lock().unwrap().iter().all(|p| !p.exists()));
        assert_eq!(fs::read(&credentials).unwrap(), b"keep credentials");
    }
    assert_eq!(
        f.calls("config/read").len(),
        6,
        "each action rereads effective native config"
    );
}

#[tokio::test]
async fn codex_unloaded_and_stdio_authorization_fail_after_record_without_running_cli() {
    let f = Fixture::new();
    f.write(&f.user(Host::Codex), OLD);
    for (servers, message) in [
        (json!({}), "未被宿主加载"),
        (json!({"docs":{"command":"server"}}), "不支持 OAuth"),
    ] {
        f.native(servers);
        let result = f
            .action(Host::Codex, &Context::default(), RuntimeAction::Login)
            .await
            .unwrap();
        assert_eq!(result.status, "failed");
        assert!(result.message.contains(message));
        assert_eq!(f.record(Host::Codex)["phase"], "finished");
    }
    assert!(f.calls("run_mcp").is_empty());
}

#[tokio::test]
async fn runtime_final_record_failure_is_an_error_and_clears_active_action() {
    let f = Fixture::new();
    f.write(
        &f.user(Host::Claude),
        r#"{"mcpServers":{"docs":{"command":"server"}}}"#,
    );
    let record = f.record_path(Host::Claude);
    *f.env.io.command.lock().unwrap() = Box::new(move |_, _, _| {
        fs::remove_file(&record).unwrap();
        fs::create_dir(&record).unwrap();
        Ok((true, "Scope: User\nStatus: Connected".into()))
    });
    assert!(
        f.action(Host::Claude, &Context::default(), RuntimeAction::Check)
            .await
            .is_err()
    );
    assert!(f.tasks.active_mutation().is_none());
    assert!(f.service.cancel_action(Host::Codex, &f.project).is_ok());
}
