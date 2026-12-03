use serde_json::json;
use skills_box_lib::independent_mcp::{Change, Configuration, Host, Layer};
use std::fs;

#[test]
fn project_override_can_be_removed_to_restore_the_global_configuration() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("project");
    fs::create_dir_all(&root).unwrap();
    let user = dir.path().join(".claude.json");
    fs::write(&user, r#"{"mcpServers":{"docs":{"type":"http","url":"https://global.invalid/mcp"}},"oauthAccount":{"name":"keep"}}"#).unwrap();
    let config = Configuration::new(Host::Claude, user, Some(root));
    let plan = config
        .prepare(vec![Change::put(
            "docs",
            Layer::Project,
            json!({"type":"http","url":"https://project.invalid/mcp"}),
            false,
        )])
        .unwrap();
    config.apply(&plan, &dir.path().join("backups")).unwrap();
    let project = config.read().unwrap();
    assert_eq!(
        project
            .entries
            .iter()
            .find(|e| e.effective == Some(true))
            .unwrap()
            .definition["url"],
        "https://project.invalid/mcp"
    );
    let plan = config
        .prepare(vec![Change::remove("docs", Layer::Project)])
        .unwrap();
    config.apply(&plan, &dir.path().join("backups")).unwrap();
    let restored = config.read().unwrap();
    assert_eq!(restored.entries.len(), 1);
    assert_eq!(
        restored.entries[0].definition["url"],
        "https://global.invalid/mcp"
    );
}

#[test]
fn codex_edit_preserves_unrelated_configuration_and_rejects_a_stale_plan() {
    let dir = tempfile::tempdir().unwrap();
    let user = dir.path().join("config.toml");
    fs::write(&user, "# my settings\nmodel = 'example'\n[mcp_servers.docs]\nurl = 'https://old.invalid/mcp'\nstartup_timeout_sec = 60\n").unwrap();
    let config = Configuration::new(Host::Codex, user.clone(), None);
    let mut definition = config.read().unwrap().entries[0].definition.clone();
    definition["url"] = json!("https://new.invalid/mcp");
    let plan = config
        .prepare(vec![Change::put("docs", Layer::User, definition, true)])
        .unwrap();
    config.apply(&plan, &dir.path().join("backups")).unwrap();
    assert_eq!(
        config.read().unwrap().entries[0].definition["startup_timeout_sec"],
        60
    );
    assert!(fs::read_to_string(&user).unwrap().contains("# my settings"));
    assert!(
        fs::read_to_string(&user)
            .unwrap()
            .contains("model = 'example'")
    );
    assert!(
        config
            .apply(&plan, &dir.path().join("backups"))
            .unwrap_err()
            .contains("外部修改")
    );
}

#[test]
fn claude_project_toggle_preserves_the_inherited_definition_and_credentials() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("project");
    fs::create_dir_all(&root).unwrap();
    let user = dir.path().join(".claude.json");
    fs::write(
        &user,
        r#"{"mcpServers":{"docs":{"command":"server","args":[]}},"oauthAccount":{"name":"keep"}}"#,
    )
    .unwrap();
    let config = Configuration::new(Host::Claude, user.clone(), Some(root));
    let change = Change {
        name: "docs".into(),
        layer: Layer::Local,
        definition: None,
        replace: false,
        enabled: Some(false),
    };
    let plan = config.prepare(vec![change]).unwrap();
    config.apply(&plan, &dir.path().join("backups")).unwrap();
    assert_eq!(config.read().unwrap().entries[0].enabled, Some(false));
    let after: serde_json::Value = serde_json::from_slice(&fs::read(user).unwrap()).unwrap();
    assert_eq!(after["oauthAccount"]["name"], "keep");
    assert_eq!(after["mcpServers"]["docs"]["command"], "server");
}

#[test]
fn native_import_rejects_invalid_transports_and_duplicate_targets_before_writing() {
    use skills_box_lib::independent_mcp::parse_import;
    assert!(
        parse_import(
            Host::Codex,
            "[mcp_servers.bad]\ncommand=''\nurl='http://localhost/mcp'\n"
        )
        .is_err()
    );
    let dir = tempfile::tempdir().unwrap();
    let config = Configuration::new(Host::Claude, dir.path().join("user.json"), None);
    let definition = json!({"type":"http","url":"https://example.invalid/mcp"});
    assert!(
        config
            .prepare(vec![
                Change::put("same", Layer::User, definition.clone(), false),
                Change::put("same", Layer::User, definition, true)
            ])
            .is_err()
    );
    assert!(config.read().unwrap().entries.is_empty());
}

#[test]
fn codex_project_toggle_preserves_inherited_fields_and_tracks_native_layer_sources() {
    let dir = tempfile::tempdir().unwrap();
    let user = dir.path().join("config.toml");
    let root = dir.path().join("project");
    fs::create_dir_all(&root).unwrap();
    fs::write(
        &user,
        "[mcp_servers.docs]\ncommand='server'\nargs=['--safe']\n",
    )
    .unwrap();
    let config = Configuration::new(Host::Codex, user.clone(), Some(root.clone()));
    let plan = config
        .prepare(vec![Change {
            name: "docs".into(),
            layer: Layer::Project,
            definition: None,
            replace: false,
            enabled: Some(false),
        }])
        .unwrap();
    config.apply(&plan, &dir.path().join("backups")).unwrap();
    let mut snapshot = config.read().unwrap();
    config.reconcile_native(&mut snapshot, &json!({"config":{"mcp_servers":{"docs":{"command":"server","args":["--safe"],"enabled":false}}},"layers":[
        {"name":{"type":"project","dotCodexFolder":root.join(".codex")},"config":{"mcp_servers":{"docs":{"enabled":false}}}},
        {"name":{"type":"user","file":user},"config":{"mcp_servers":{"docs":{"command":"server","args":["--safe"]}}}}
    ]}));
    let entry = snapshot
        .entries
        .iter()
        .find(|e| e.layer == Layer::Project)
        .unwrap();
    assert_eq!(entry.effective, Some(true));
    assert_eq!(
        entry.effective_definition.as_ref().unwrap()["command"],
        "server"
    );
    assert_eq!(entry.enabled, Some(false));
}

#[test]
fn codex_rejects_cross_transport_project_overrides_that_native_merging_cannot_load() {
    let dir = tempfile::tempdir().unwrap();
    let user = dir.path().join("config.toml");
    let root = dir.path().join("project");
    fs::create_dir_all(&root).unwrap();
    fs::write(&user, "[mcp_servers.docs]\ncommand='server'\n").unwrap();
    let config = Configuration::new(Host::Codex, user, Some(root.clone()));
    let error = config
        .prepare(vec![Change::put(
            "docs",
            Layer::Project,
            json!({"url":"https://example.invalid/mcp"}),
            false,
        )])
        .err()
        .expect("native cannot merge command and url");
    assert!(error.contains("传输"));
    assert!(!root.join(".codex/config.toml").exists());
}

#[test]
fn previews_redact_native_credentials_and_websocket_url_secrets() {
    let value = json!({
        "url":"wss://user:password@example.invalid/mcp?api_key=hidden#secret",
        "env":{"API_KEY":"hidden"},
        "headers":{"Authorization":"hidden"},
        "args":["--password=hidden"],
        "oauth":{"client_secret":"hidden"},
        "api_key":"hidden",
        "startup_timeout_sec":30,
    });
    let redacted = skills_box_lib::independent_mcp::redact(&value);
    assert_eq!(redacted["url"], "wss://example.invalid/mcp");
    assert_eq!(redacted["startup_timeout_sec"], 30);
    assert!(!redacted.to_string().contains("hidden"));
}
