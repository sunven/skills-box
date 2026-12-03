use super::*;

#[tokio::test]
async fn codex_observation_tracks_native_sources_and_distinguishes_unavailable_from_malformed() {
    let f = Fixture::new();
    f.write(&f.user(Host::Codex), OLD);
    f.native(json!({"docs":{"url":"https://old.invalid/mcp","unused":null}}));
    let original = f
        .service
        .read(Host::Codex, Context::default())
        .await
        .unwrap();
    assert!(original.cli_available);
    assert_eq!(original.snapshot.entries[0].effective, Some(true));
    assert!(
        original.snapshot.entries[0]
            .effective_definition
            .as_ref()
            .unwrap()
            .get("unused")
            .is_none()
    );
    let mut native = f.env.io.native.lock().unwrap().clone().unwrap();
    native["layers"].as_array_mut().unwrap().insert(
        0,
        json!({
            "name":{"type":"user","file":f.user(Host::Codex),"profile":"work"},
            "config":{"mcp_servers":{"docs":{"url":"https://profile.invalid/mcp"}}}
        }),
    );
    native["config"]["mcp_servers"]["docs"]["url"] = json!("https://profile.invalid/mcp");
    *f.env.io.native.lock().unwrap() = Ok(native.clone());
    let profile = f
        .service
        .read(Host::Codex, Context::default())
        .await
        .unwrap();
    assert_eq!(profile.snapshot.entries.len(), 2);
    assert_eq!(profile.snapshot.entries[0].effective, Some(false));
    assert!(profile.snapshot.entries[1].read_only_reason.is_some());
    assert_eq!(profile.snapshot.entries[1].effective, Some(true));
    assert_ne!(profile.snapshot.fingerprint, original.snapshot.fingerprint);
    native["layers"][0]["disabledReason"] = json!("untrusted");
    *f.env.io.native.lock().unwrap() = Ok(native);
    let disabled = f
        .service
        .read(Host::Codex, Context::default())
        .await
        .unwrap();
    assert!(
        disabled
            .snapshot
            .warnings
            .iter()
            .any(|w| w.contains("untrusted"))
    );
    assert_eq!(disabled.snapshot.entries[0].effective, Some(true));

    *f.env.io.native.lock().unwrap() = Err("RPC failed".into());
    let rpc = f
        .service
        .read(Host::Codex, Context::default())
        .await
        .unwrap();
    assert!(rpc.cli_available);
    assert!(rpc.cli_error.is_none());
    assert_eq!(rpc.snapshot.entries[0].effective, None);
    f.env.available.store(false, Ordering::SeqCst);
    let missing = f
        .service
        .read(Host::Codex, Context::default())
        .await
        .unwrap();
    assert!(!missing.cli_available);
    assert_eq!(missing.cli_error.as_deref(), Some("CLI unavailable"));
    assert_eq!(missing.snapshot.fingerprint, rpc.snapshot.fingerprint);
    f.env.available.store(true, Ordering::SeqCst);
    *f.env.io.native.lock().unwrap() = Ok(json!({"config":{}}));
    let malformed = f
        .service
        .read(Host::Codex, Context::default())
        .await
        .unwrap();
    assert_eq!(malformed.snapshot.entries[0].effective, None);
    assert!(
        malformed
            .snapshot
            .warnings
            .iter()
            .any(|w| w.contains("未返回配置层"))
    );
    assert_ne!(malformed.snapshot.fingerprint, rpc.snapshot.fingerprint);
    assert!(f.calls("mcp_status").is_empty());
    assert!(f.calls("run_mcp").is_empty());
}

#[tokio::test]
async fn codex_project_toggle_uses_file_readback_then_observes_native_inheritance() {
    let f = Fixture::new();
    f.write(
        &f.user(Host::Codex),
        "[mcp_servers.docs]\ncommand='server'\nargs=['--safe']\n",
    );
    f.native(json!({"docs":{"command":"server","args":["--safe"]}}));
    let preview = f
        .preview(
            Host::Codex,
            &f.project,
            vec![Change {
                name: "docs".into(),
                layer: Layer::Project,
                definition: None,
                replace: false,
                enabled: Some(false),
            }],
        )
        .await;
    let calls = f.calls("config/read").len();
    let outcome = f.service.execute(preview.token).await.unwrap();
    assert_eq!(outcome.status, "succeeded");
    assert_eq!(
        f.calls("config/read").len(),
        calls + 1,
        "only revalidation observes the host"
    );
    assert!(f.calls("config/batchWrite").is_empty());
    let saved = outcome.snapshot.unwrap();
    let project = saved
        .entries
        .iter()
        .find(|e| e.layer == Layer::Project)
        .unwrap();
    assert_eq!(project.definition, json!({"enabled":false}));
    assert!(project.effective_definition.is_none());
    *f.env.io.native.lock().unwrap() = Ok(json!({
        "config":{"mcp_servers":{"docs":{"command":"server","args":["--safe"],"enabled":false}}},
        "layers":[
            {"name":{"type":"project","dotCodexFolder":f.project_root.join(".codex")},"config":{"mcp_servers":{"docs":{"enabled":false}}}},
            {"name":{"type":"user","file":f.user(Host::Codex)},"config":{"mcp_servers":{"docs":{"command":"server","args":["--safe"]}}}}
        ]
    }));
    let observed = f
        .service
        .read(Host::Codex, f.project.clone())
        .await
        .unwrap();
    let project = observed
        .snapshot
        .entries
        .iter()
        .find(|e| e.layer == Layer::Project)
        .unwrap();
    assert_eq!(project.effective, Some(true));
    assert_eq!(project.enabled, Some(false));
    assert_eq!(
        project.effective_definition.as_ref().unwrap()["command"],
        "server"
    );
    assert_ne!(saved.fingerprint, observed.snapshot.fingerprint);
    assert!(
        f.env
            .discovered
            .lock()
            .unwrap()
            .iter()
            .all(|(_, cwd)| cwd.as_ref() == Some(&f.project_root))
    );
}

#[tokio::test]
async fn native_only_transport_conflict_precedes_invalid_change_and_stale_fingerprint() {
    let f = Fixture::new();
    *f.env.io.native.lock().unwrap() = Ok(
        json!({"config":{"mcp_servers":{"docs":{"command":"server"}}},"layers":[
            {"name":{"type":"project","dotCodexFolder":f.paths.home().join("ancestor/.codex")},"config":{"mcp_servers":{"docs":{"command":"server"}}}}
        ]}),
    );
    let result = f
        .service
        .prepare(Request {
            host: Host::Codex,
            context: f.project.clone(),
            fingerprint: "stale".into(),
            changes: vec![Change::put(
                "docs",
                Layer::Project,
                json!({"url":"https://new.invalid/mcp","args":false}),
                false,
            )],
        })
        .await;
    assert!(error(result).contains("调整原来源"));
    assert!(!f.project_root.join(".codex/config.toml").exists());
    for host in [Host::Codex, Host::Claude] {
        assert!(
            error(
                f.service
                    .prepare(Request {
                        host,
                        context: Context::default(),
                        fingerprint: "stale".into(),
                        changes: vec![]
                    })
                    .await
            )
            .contains("至少一项")
        );
    }
}

#[tokio::test]
async fn claude_settings_presence_and_bytes_are_part_of_confirmation() {
    let f = Fixture::new();
    f.write(
        &f.user(Host::Claude),
        r#"{"mcpServers":{"docs":{"command":"server"}}}"#,
    );
    let paths = [
        f.paths.home().join(".claude/settings.json"),
        f.project_root.join(".claude/settings.json"),
        f.project_root.join(".claude/settings.local.json"),
    ];
    for path in paths {
        let before = f
            .service
            .read(Host::Claude, f.project.clone())
            .await
            .unwrap();
        f.write(&path, b"{}");
        let added = f
            .service
            .read(Host::Claude, f.project.clone())
            .await
            .unwrap();
        assert_ne!(before.snapshot.fingerprint, added.snapshot.fingerprint);
        f.write(&path, b"{}\n");
        let changed = f
            .service
            .read(Host::Claude, f.project.clone())
            .await
            .unwrap();
        assert_ne!(added.snapshot.fingerprint, changed.snapshot.fingerprint);
        fs::remove_file(&path).unwrap();
        let removed = f
            .service
            .read(Host::Claude, f.project.clone())
            .await
            .unwrap();
        assert_eq!(before.snapshot.fingerprint, removed.snapshot.fingerprint);
    }
    assert!(f.calls("config/read").is_empty());
    assert!(f.calls("run_mcp").is_empty());
    let settings = f.project_root.join(".claude/settings.json");
    fs::create_dir_all(settings).unwrap();
    assert!(error(f.service.read(Host::Claude, f.project.clone()).await).contains("批准设置"));
}

#[tokio::test]
async fn claude_override_selects_its_user_file_and_local_toggles_preserve_credentials() {
    let f = Fixture::new();
    let override_root = f.paths.home().join("custom-claude");
    f.env.roots.lock().unwrap()[1] = Ok(override_root.clone());
    f.env.claude_override.store(true, Ordering::SeqCst);
    let user = override_root.join(".claude.json");
    f.write(&user, r#"{"mcpServers":{"docs":{"command":"server"}},"oauthAccount":{"name":"keep"},"futureField":42}"#);
    let local = Context {
        layer: Layer::Local,
        ..f.project.clone()
    };
    let preview = f
        .preview(
            Host::Claude,
            &local,
            vec![Change {
                name: "docs".into(),
                layer: Layer::Local,
                definition: None,
                replace: false,
                enabled: Some(false),
            }],
        )
        .await;
    assert_eq!(preview.paths, vec![user.to_string_lossy()]);
    assert!(
        preview
            .consequences
            .iter()
            .any(|s| s.contains("按项目服务名"))
    );
    let outcome = f.service.execute(preview.token).await.unwrap();
    assert_eq!(outcome.status, "succeeded", "{}", outcome.message);
    assert_eq!(outcome.snapshot.unwrap().entries[0].enabled, Some(false));
    let saved: Value = serde_json::from_slice(&fs::read(&user).unwrap()).unwrap();
    assert_eq!(saved["oauthAccount"]["name"], "keep");
    assert_eq!(saved["futureField"], 42);
    assert_eq!(saved["mcpServers"]["docs"]["command"], "server");
    assert!(!f.user(Host::Claude).exists());
}

#[tokio::test]
async fn preview_redacts_secrets_and_explains_inherited_sources_and_removal() {
    let f = Fixture::new();
    f.write(&f.user(Host::Claude), r#"{"mcpServers":{"docs":{"command":"secret-command","args":["hidden"],"env":{"TOKEN":"hidden"}}}}"#);
    let preview = f.preview(Host::Claude, &f.project, vec![Change::put("docs", Layer::Project, json!({"type":"http","url":"https://user:hidden@example.invalid/mcp?token=hidden","headers":{"Authorization":"hidden"}}), false)]).await;
    let json = serde_json::to_string(&preview.changes).unwrap();
    assert!(!json.contains("hidden"));
    assert!(
        preview
            .consequences
            .iter()
            .any(|s| s.contains("已有同名来源"))
    );
    assert_eq!(
        f.service.execute(preview.token).await.unwrap().status,
        "succeeded"
    );
    let removed = f
        .preview(
            Host::Claude,
            &f.project,
            vec![Change::remove("docs", Layer::Project)],
        )
        .await;
    assert!(
        removed
            .consequences
            .iter()
            .any(|s| s.contains("同名来源仍有"))
    );
    let outcome = f.service.execute(removed.token).await.unwrap();
    assert_eq!(outcome.status, "succeeded");
    assert_eq!(
        outcome.snapshot.unwrap().entries[0].definition["command"],
        "secret-command"
    );
}

#[tokio::test]
async fn official_write_selects_unprofiled_user_version_and_backs_up_before_rpc() {
    let f = Fixture::new();
    f.write(&f.user(Host::Codex), OLD);
    f.native(json!({"docs":{"url":"https://old.invalid/mcp"}}));
    let mut native = f.env.io.native.lock().unwrap().clone().unwrap();
    native["layers"].as_array_mut().unwrap().insert(0,json!({"name":{"type":"user","file":f.user(Host::Codex),"profile":"work"},"version":"wrong"}));
    *f.env.io.native.lock().unwrap() = Ok(native);
    let backup_root = f.paths.app_data().join("mcp-backups");
    let user = f.user(Host::Codex);
    *f.env.io.batch.lock().unwrap() = Box::new(move |params| {
        assert_eq!(params["filePath"], json!(user));
        assert_eq!(params["expectedVersion"], "v1");
        assert_eq!(
            params["edits"],
            json!([{"keyPath":"mcp_servers.\"docs\".\"url\"","value":"https://new.invalid/mcp","mergeStrategy":"replace"}])
        );
        let token = fs::read_dir(&backup_root)
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let backup = fs::read_dir(token).unwrap().next().unwrap().unwrap().path();
        assert_eq!(fs::read(backup.join("0.backup")).unwrap(), OLD.as_bytes());
        fs::write(&user, NEW).unwrap();
        Ok(json!({}))
    });
    let outcome = f
        .save(Host::Codex, &Context::default(), vec![update()])
        .await;
    assert_eq!(outcome.status, "succeeded");
    assert_eq!(f.calls("config/batchWrite").len(), 1);
    assert_eq!(
        f.calls("config/read").len(),
        4,
        "read, preview, revalidate, fresh official read"
    );
    assert_eq!(f.env.discovered.lock().unwrap().len(), 4);
    assert_eq!(f.record(Host::Codex)["phase"], "finished");
}

#[tokio::test]
async fn official_discovery_failure_falls_back_to_file_without_reusing_observation_runtime() {
    let f = Fixture::new();
    f.write(&f.user(Host::Codex), OLD);
    let preview = f
        .preview(Host::Codex, &Context::default(), vec![update()])
        .await;
    *f.env.discoveries.lock().unwrap() = VecDeque::from([Ok(()), Err("disappeared".into())]);
    let outcome = f.service.execute(preview.token).await.unwrap();
    assert_eq!(outcome.status, "succeeded");
    assert!(
        fs::read_to_string(f.user(Host::Codex))
            .unwrap()
            .contains("# keep this comment")
    );
    assert!(f.calls("config/batchWrite").is_empty());
    assert!(f.env.discoveries.lock().unwrap().is_empty());
}

#[tokio::test]
async fn official_rpc_version_and_readback_failures_never_retry_a_file_write() {
    for mode in ["read", "version", "batch", "readback", "saved_then_error"] {
        let f = Fixture::new();
        f.write(&f.user(Host::Codex), OLD);
        let preview = f
            .preview(Host::Codex, &Context::default(), vec![update()])
            .await;
        let native = f.env.io.native.lock().unwrap().clone();
        if mode == "read" || mode == "version" {
            let response = if mode == "read" {
                Err("official read failed".into())
            } else {
                Ok(json!({"layers":[]}))
            };
            *f.env.io.reads.lock().unwrap() = VecDeque::from([native, response]);
        }
        let user = f.user(Host::Codex);
        *f.env.io.batch.lock().unwrap() = Box::new(move |_| {
            if mode == "saved_then_error" {
                fs::write(&user, NEW).unwrap();
            }
            if mode == "readback" {
                Ok(json!({}))
            } else {
                Err("official write failed".into())
            }
        });
        let outcome = f.service.execute(preview.token).await.unwrap();
        assert_eq!(outcome.status, "unconfirmed", "{mode}");
        let expected = if mode == "saved_then_error" { NEW } else { OLD };
        assert_eq!(
            fs::read_to_string(f.user(Host::Codex)).unwrap(),
            expected,
            "{mode}"
        );
        assert_eq!(
            outcome.items[0]["status"],
            if mode == "saved_then_error" {
                "已完成并核对"
            } else {
                "未完成，请重新读取后重试"
            }
        );
        assert_eq!(f.record(Host::Codex)["phase"], "finished");
    }
}

#[tokio::test]
async fn deletion_field_removal_and_noop_use_file_writer_and_preserve_credentials() {
    for mode in ["delete", "field", "noop"] {
        let f = Fixture::new();
        f.write(&f.user(Host::Codex), OLD);
        let credentials = f.paths.home().join(".codex/.credentials.json");
        f.write(&credentials, b"independent credentials");
        let change = match mode {
            "delete" => Change::remove("docs", Layer::User),
            "field" => {
                f.write(
                    &f.user(Host::Codex),
                    format!("{OLD}startup_timeout_sec = 60\n"),
                );
                update()
            }
            _ => Change::put(
                "docs",
                Layer::User,
                json!({"url":"https://old.invalid/mcp"}),
                true,
            ),
        };
        let outcome = f.save(Host::Codex, &Context::default(), vec![change]).await;
        assert_eq!(outcome.status, "succeeded", "{mode}: {}", outcome.message);
        assert_eq!(fs::read(&credentials).unwrap(), b"independent credentials");
        assert!(f.calls("config/batchWrite").is_empty());
        assert!(f.calls("run_mcp").is_empty());
        assert_eq!(
            f.env.discovered.lock().unwrap().len(),
            3,
            "no official discovery for {mode}"
        );
    }
}

#[tokio::test]
async fn revalidation_binds_unrelated_file_bytes_native_metadata_and_claude_settings() {
    for mode in ["file", "native", "settings"] {
        let f = Fixture::new();
        let host = if mode == "settings" {
            Host::Claude
        } else {
            Host::Codex
        };
        let definition = if host == Host::Codex {
            OLD
        } else {
            r#"{"mcpServers":{"docs":{"type":"http","url":"https://old.invalid/mcp"}}}"#
        };
        f.write(&f.user(host), definition);
        let change = if host == Host::Codex {
            update()
        } else {
            Change::put(
                "docs",
                Layer::User,
                json!({"type":"http","url":"https://new.invalid/mcp"}),
                true,
            )
        };
        let preview = f.preview(host, &Context::default(), vec![change]).await;
        match mode {
            "file" => f.write(&f.user(host), format!("{OLD}# external comment\n")),
            "native" => {
                f.env.io.native.lock().unwrap().as_mut().unwrap()["metadata"] =
                    json!({"trust":"changed"});
            }
            _ => f.write(&f.paths.home().join(".claude/settings.json"), b"{}"),
        }
        assert!(error(f.service.execute(preview.token.clone()).await).contains("配置已变化"));
        assert!(error(f.service.execute(preview.token).await).contains("预览已失效"));
        assert!(!f.record_path(host).exists());
        assert!(!f.paths.app_data().join("mcp-backups").exists());
    }
}

#[test]
fn same_host_interface_revalidates_file_drift_between_observation_and_actual_write() {
    let f = Fixture::new();
    f.env.available.store(false, Ordering::SeqCst);
    f.write(&f.user(Host::Codex), OLD);
    let context = ResolvedContext::default();
    let target = f.hosts.target(Host::Codex, &context).unwrap();
    let observed = target.read().unwrap();
    let (plan, _) = target
        .prepare(vec![update()], &observed.snapshot.fingerprint)
        .unwrap();
    let ready = target.revalidate(&plan).unwrap();
    f.write(&f.user(Host::Codex), format!("{OLD}# raced\n"));
    let outcome = ready.execute(&f.paths.app_data().join("backups"));
    assert_eq!(outcome.status, "unconfirmed");
    assert!(outcome.message.contains("外部修改"));
    assert!(
        fs::read_to_string(f.user(Host::Codex))
            .unwrap()
            .contains("# raced")
    );
}
