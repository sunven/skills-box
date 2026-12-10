use super::super::{
    contracts::Contract,
    inventory::{hash, identity, optional_json, valid_name},
    model::*,
    transport::{self, Output, Runtime, same_path},
};
use super::{Evidence, Observation, shared::*};
use crate::tr;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};
pub(super) struct NativeEvidence {
    pub(super) user_version: Option<String>,
}
fn user_origin(origin: &Value, path: &Path) -> bool {
    origin["name"]["type"] == "user"
        && origin["name"]["profile"].is_null()
        && origin["name"]["file"]
            .as_str()
            .is_some_and(|p| same_path(Path::new(p), path))
}
fn owned_value(
    value: &Value,
    key: &str,
    origins: &serde_json::Map<String, Value>,
    path: &Path,
) -> bool {
    if let Some(origin) = origins.get(key) {
        return user_origin(origin, path);
    }
    match value {
        Value::Array(items) => {
            !items.is_empty()
                && items
                    .iter()
                    .enumerate()
                    .all(|(i, v)| owned_value(v, &format!("{key}.{i}"), origins, path))
        }
        Value::Object(fields) => {
            !fields.is_empty()
                && fields
                    .iter()
                    .all(|(k, v)| owned_value(v, &format!("{key}.{k}"), origins, path))
        }
        _ => false,
    }
}
pub(super) fn owns(config: &Value, user: &Value, section: &str, key: &str, path: &Path) -> bool {
    let prefix = format!("{section}.{key}.");
    let Some(fields) = user[section][key].as_object() else {
        return false;
    };
    let Some(origins) = config["origins"].as_object() else {
        return false;
    };
    !fields.is_empty()
        && fields.iter().all(|(field, value)| {
            config["config"][section][key][field] == *value
                && owned_value(value, &format!("{prefix}{field}"), origins, path)
        })
        && origins
            .iter()
            .filter(|(k, _)| k.starts_with(&prefix))
            .all(|(_, o)| user_origin(o, path))
}
pub(super) fn observe(
    rt: &Runtime,
    mut capabilities: Vec<Capability>,
    projects: &[PathBuf],
    context: ResolvedContext,
) -> Result<Observation, String> {
    let version = rt.version()?;
    let raw_markets = rt.json(&["plugin", "marketplace", "list", "--json"])?;
    let listed = rt.json(&["plugin", "list", "--json"]);
    let inventory_error = listed.as_ref().err().cloned();
    let raw_plugins = listed.unwrap_or_else(|_| json!({"installed":[]}));
    let mut warnings = vec![];
    if let Some(error) = &inventory_error {
        warnings.push(tr!("native.manifest_read_failed", error = error));
        for capability in &mut capabilities {
            if capability.action != Action::AddMarket {
                capability.blocked_reason =
                    Some(tr!("native.manifest_incomplete").into());
            }
        }
    }
    let mut evidence = vec![raw_markets.clone(), raw_plugins.clone()];
    let (config, user, user_version, records) = {
        let config = rt.rpc("config/read", json!({"includeLayers":true,"cwd":rt.cwd}))?;
        let layers = array(&config["layers"])?;
        let layer = layers
            .iter()
            .find(|l| user_origin(l, &rt.root.join("config.toml")));
        let user = layer.map(|v| v["config"].clone()).unwrap_or(json!({}));
        let user_version = layer.and_then(|v| text(v, "version"));
        // Include native configuration versions, not unrelated computed session defaults.
        evidence.push(json!({"layers":config["layers"],"origins":config["origins"]}));
        let records = array(&raw_plugins["installed"])?.clone();
        (config, user, user_version, records)
    };
    let market_rows = array(&raw_markets["marketplaces"])?;
    let mut markets = vec![];
    let mut catalogs = BTreeMap::new();
    for row in market_rows {
        let name = row["name"]
            .as_str()
            .filter(|s| valid_name(s))
            .ok_or(tr!("native.market_identity_invalid"))?
            .to_string();
        if markets.iter().any(|m: &Market| m.name == name) {
            return Err(tr!("native.market_identity_duplicate").into());
        }
        let (source_kind, source, root, owned, reference, sparse) = {
            let s = &row["marketplaceSource"];
            let kind = text(s, "sourceType").unwrap_or_default();
            let location = text(s, "source").unwrap_or_default();
            let cfg = &config["config"]["marketplaces"][&name];
            let matches = cfg["source_type"] == kind
                && cfg["source"].as_str().is_some_and(|p| {
                    if kind == "local" {
                        same_path(Path::new(p), Path::new(&location))
                    } else {
                        p == location
                    }
                });
            (
                kind,
                location,
                text(row, "root"),
                matches
                    && owns(
                        &config,
                        &user,
                        "marketplaces",
                        &name,
                        &rt.root.join("config.toml"),
                    ),
                text(cfg, "ref"),
                cfg["sparse_paths"].clone(),
            )
        };
        let mut affected = vec![];
        for r in &records {
            let id = r["pluginId"].as_str().ok_or(tr!("native.plugin_identity_missing"))?;
            if identity(id)?.1 == name {
                affected.push(id.to_string());
            }
        }
        let mut project_uncertain = false;
        {
            if let Some(entries) = config["config"]["plugins"].as_object() {
                for id in entries.keys() {
                    if identity(id)?.1 == name && !affected.contains(id) {
                        affected.push(id.clone());
                    }
                }
            }
            let mut roots = projects.to_vec();
            if let Some(p) = config["config"]["projects"].as_object() {
                roots.extend(p.keys().map(PathBuf::from));
            }
            for p in roots {
                let path = p.join(".codex/config.toml");
                match fs::read(&path) {
                    Ok(bytes) => {
                        evidence.push(json!({"path":path,"digest":hash(&bytes)}));
                        project_uncertain = true;
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
                    Err(_) => project_uncertain = true,
                }
            }
        }
        affected.sort();
        affected.dedup();
        let mut market = Market {
            name: name.clone(),
            source_kind: source_kind.clone(),
            source: transport::redact_urls(&source),
            root: root.clone(),
            reference,
            sparse_paths: sparse
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default(),
            read_only_reason: (!owned)
                .then(|| tr!("native.source_not_user_exclusive").into()),
            remove_blocked_reason: if project_uncertain {
                Some(tr!("native.codex.remove_market_unverifiable").into())
            } else {
                None
            },
            sync_blocked_reason: (source_kind != "git")
                .then(|| tr!("native.codex.sync_git_only").into()),
            catalog_error: None,
            affected_plugins: affected,
            declarations: vec![],
            declared_in_target: owned,
        };
        market.catalog_error = read_catalog(
            root,
            &name,
            &[
                ".agents/plugins/marketplace.json",
                ".agents/plugins/api_marketplace.json",
                ".claude-plugin/marketplace.json",
            ],
            &mut catalogs,
            &mut evidence,
        )
        .err();
        markets.push(market);
    }
    let mut ids: BTreeMap<String, ()> = catalogs.keys().map(|id| (id.clone(), ())).collect();
    for r in &records {
        let id = r["pluginId"].as_str().ok_or(tr!("native.native_plugin_identity_missing"))?;
        identity(id)?;
        ids.insert(id.into(), ());
    }
    {
        if let Some(entries) = config["config"]["plugins"].as_object() {
            for id in entries.keys() {
                identity(id)?;
                ids.insert(id.clone(), ());
            }
        }
    }
    let mut plugins = vec![];
    for id in ids.keys() {
        let (name, market) = identity(id)?;
        let market_row = markets.iter().find(|m| m.name == market);
        let relevant: Vec<_> = records.iter().filter(|r| r["pluginId"] == *id).collect();
        let installed = relevant.first();
        let unconfirmed = installed.is_none()
            && (inventory_error.is_some() || !config["config"]["plugins"][id].is_null());
        let (entry, local) = catalogs.get(id).cloned().unwrap_or_default();
        let source_missing = local.is_none();
        let version = installed.and_then(|r| text(r, "version"));
        let user_enabled = user["plugins"][id]["enabled"].as_bool();
        let effective_enabled = installed.and_then(|r| r["enabled"].as_bool());
        let local_root = installed
            .and_then(|r| {
                text(r, "readFromFolder")
                    .or_else(|| text(r, "installedPath"))
                    .or_else(|| text(r, "installPath"))
            })
            .map(PathBuf::from)
            .or_else(|| {
                {
                    version
                        .as_ref()
                        .map(|v| {
                            rt.root
                                .join("plugins/cache")
                                .join(market)
                                .join(name)
                                .join(v)
                        })
                        .filter(|p| p.is_dir())
                }
            })
            .or_else(|| local.clone())
            .map(|p| p.to_string_lossy().into_owned());
        let read_only = if !config["config"]["plugins"][id].is_null()
            && !owns(&config, &user, "plugins", id, &rt.root.join("config.toml"))
        {
            Some(tr!("native.codex.plugin_source_not_user").into())
        } else {
            market_row.and_then(|m| m.read_only_reason.clone())
        };
        let install_blocked = if market_row.is_none() {
            Some(tr!("native.market_unavailable").into())
        } else if market_row.is_some_and(|m| m.catalog_error.is_some()) {
            Some(tr!("native.market_dir_incomplete").into())
        } else if local
            .as_ref()
            .is_some_and(|root| root.join("package.json").exists())
        {
            Some(tr!("native.node_manifest_unverified").into())
        } else if source_missing && install_restriction(&entry).is_none() {
            Some(tr!("native.plugin_path_unknown").into())
        } else {
            install_restriction(&entry)
        };
        let installations = relevant
            .iter()
            .map(|r| Installation {
                scope: "user".into(),
                version: text(r, "version"),
                path: text(r, "installPath").or_else(|| text(r, "installedPath")),
                project_path: text(r, "projectPath"),
            })
            .collect();
        plugins.push(Plugin {
            id: id.clone(),
            name: name.into(),
            marketplace: market.into(),
            description: text(&entry, "description"),
            version,
            installation_state: if installed.is_some() {
                "installed"
            } else if unconfirmed {
                "unconfirmed"
            } else {
                "absent"
            }
            .into(),
            installations,
            user_enabled,
            selected_enabled: user_enabled,
            installed_in_target: installed.is_some(),
            enabled_source: user_enabled.map(|_| tr!("native.scope.user").into()),
            enabled_overridden: false,
            action_blocks: BTreeMap::new(),
            effective_enabled,
            // Expose source identity, never command bodies, headers or credentials.
            source: source_summary(&entry["source"]),
            local_root,
            read_only_reason: read_only,
            install_blocked_reason: install_blocked,
        });
    }
    let mut snapshot = finish(
        rt,
        context,
        capabilities,
        markets,
        plugins,
        warnings,
        version,
        evidence,
    );
    project(&mut snapshot, &config);
    snapshot.fingerprint = hash(&(
        snapshot.fingerprint.clone(),
        &snapshot.context,
        Vec::<Value>::new(),
    ));
    Ok(Observation {
        snapshot,
        evidence: Evidence::Codex(NativeEvidence { user_version }),
    })
}
fn project(snapshot: &mut Snapshot, config: &Value) {
    let context = snapshot.context.clone();
    let layers = config["layers"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    for market in &mut snapshot.markets {
        market.declarations = layers
            .iter()
            .filter(|l| !l["config"]["marketplaces"][&market.name].is_null())
            .map(codex_layer_label)
            .collect();
        if !context.target.scope.is_global() {
            market.declared_in_target = layers.iter().any(|l| {
                codex_selected(l, &context) && !l["config"]["marketplaces"][&market.name].is_null()
            });
        }
    }
    if !context.target.scope.is_global() {
        for c in &mut snapshot.capabilities {
            c.blocked_reason = Some(if matches!(c.action,Action::Enable|Action::Disable|Action::AddMarket|Action::RemoveMarket) {
            tr!("native.codex.write_user_only")
        } else { tr!("native.codex.project_action_unverified") }.into());
        }
        let project_layer = layers.iter().find(|l| codex_selected(l, &context));
        for l in layers.iter().filter(|l| l["disabledReason"].is_string()) {
            snapshot.warnings.push(tr!(
                "native.codex.layer_disabled",
                layer = codex_layer_label(l),
                reason = l["disabledReason"].as_str().unwrap()
            ));
        }
        for p in &mut snapshot.plugins {
            p.installed_in_target = false;
            p.selected_enabled =
                project_layer.and_then(|l| l["config"]["plugins"][&p.id]["enabled"].as_bool());
            p.effective_enabled = config["config"]["plugins"][&p.id]["enabled"].as_bool();
            let origin = &config["origins"][format!("plugins.{}.enabled", p.id)];
            p.enabled_source = origin["name"]
                .is_object()
                .then(|| codex_layer_label(origin));
            p.enabled_overridden = p.selected_enabled.is_some()
                && origin["name"].is_object()
                && !codex_selected(origin, &context);
        }
        snapshot.warnings.push(
            tr!("native.codex.project_config_note").into(),
        );
    }
}
fn codex_selected(layer: &Value, context: &ResolvedContext) -> bool {
    layer["name"]["type"] == "project"
        && layer["name"]["dotCodexFolder"]
            .as_str()
            .zip(context.project_root.as_deref())
            .is_some_and(|(a, b)| same_path(Path::new(a), &Path::new(b).join(".codex")))
}
fn codex_layer_label(layer: &Value) -> String {
    match layer["name"]["type"].as_str() {
        Some("user") => tr!("native.scope.user").into(),
        Some("project") => tr!(
            "native.codex.project_layer_label",
            path = layer["name"]["dotCodexFolder"]
                .as_str()
                .unwrap_or(&tr!("native.codex.path_unknown"))
        ),
        Some(kind) => tr!("native.codex.host_config_layer", kind = kind),
        None => tr!("native.scope.source_unknown").into(),
    }
}
pub(super) fn install_restriction(entry: &Value) -> Option<String> {
    if let Some(reason) = restricted_source(entry) {
        return Some(reason);
    }
    if !entry["policy"].is_null()
        && !matches!(
            entry["policy"]["installation"].as_str(),
            Some("AVAILABLE" | "INSTALLED_BY_DEFAULT")
        )
    {
        return Some(tr!("native.codex.install_policy_blocked").into());
    }
    let path = entry["source"].as_str().or_else(|| {
        (entry["source"]["source"] == "local")
            .then(|| entry["source"]["path"].as_str())
            .flatten()
    });
    unverified_path_reason(path)
}

pub(super) fn check(
    r: &Request,
    snapshot: &Snapshot,
    evidence: &NativeEvidence,
) -> Result<(), String> {
    check_context(r, snapshot)?;
    if r.action == Action::AddMarket {
        validate_source(r, true, false)?;
        if !snapshot.source_kinds.contains(&r.source_kind) {
            return Err(tr!("native.market_source_unsupported").into());
        }
        return Ok(());
    }
    check_target(r, snapshot, true)?;
    if matches!(r.action, Action::Enable | Action::Disable) && evidence.user_version.is_none() {
        return Err(tr!("native.codex.missing_user_version").into());
    }
    if !ACTIONS.contains(&r.action) {
        return Err(tr!("native.action_unsupported").into());
    }
    Ok(())
}
pub(super) fn arguments(r: &Request) -> Vec<String> {
    if matches!(r.action, Action::Enable | Action::Disable) {
        return vec![
            "config/value/write".into(),
            format!(
                "plugins.{}.enabled",
                serde_json::to_string(&r.target).unwrap()
            ),
            (r.action == Action::Enable).to_string(),
        ];
    }
    let mut args = vec!["plugin".into()];
    if r.action == Action::AddMarket {
        args.extend(["marketplace".into(), "add".into()]);
        let source = r.source.trim().to_string();
        args.push(source);
        if !r.reference.is_empty() {
            args.extend(["--ref".into(), r.reference.clone()]);
        }
        args.push("--json".into());
        for path in &r.sparse_paths {
            args.extend(["--sparse".into(), path.clone()]);
        }
        return args;
    }
    if matches!(r.action, Action::RemoveMarket | Action::SyncMarket) {
        args.extend([
            "marketplace".into(),
            if r.action == Action::RemoveMarket {
                "remove"
            } else {
                "upgrade"
            }
            .into(),
            r.target.clone(),
        ]);
    } else {
        let command = match r.action {
            Action::Install | Action::Reinstall => "add",
            Action::Uninstall => "remove",
            _ => unreachable!("validated host action"),
        };
        args.extend([command.into(), r.target.clone()]);
    }
    args.push("--json".into());
    args
}
pub(super) fn confirmation_fingerprint(
    request: &Request,
    snapshot: &Snapshot,
) -> Result<String, String> {
    if request.action != Action::AddMarket || request.source_kind != "local" {
        return Ok(snapshot.fingerprint.clone());
    }
    let root = std::fs::canonicalize(request.source.trim()).map_err(|e| e.to_string())?;
    let path = if root.is_file() {
        root.clone()
    } else if root.join(".agents/plugins/marketplace.json").exists() {
        root.join(".agents/plugins/marketplace.json")
    } else {
        root.join(".claude-plugin/marketplace.json")
    };
    let doc = optional_json(&path)?;
    Ok(hash(&json!([snapshot.fingerprint, root, doc])))
}
pub(super) fn consequences(r: &Request, snapshot: &Snapshot) -> (Vec<String>, Vec<String>) {
    let (mut lines, affected) = super::shared::consequences(r, snapshot);
    match r.action {
        Action::Reinstall=>lines.push(tr!("native.codex.reinstall_note").into()),
        Action::RemoveMarket=>lines.push(tr!("native.codex.remove_market_note").into()),
        Action::Uninstall=>lines.push(tr!("native.uninstall_note").into()),
        Action::AddMarket|Action::Install=>lines.push(tr!("native.install_note").into()),
        _=>(),
    }
    (lines, affected)
}
pub(super) fn execute(
    rt: &Runtime,
    r: &Request,
    evidence: &NativeEvidence,
) -> Result<Output, String> {
    let args = arguments(r);
    if matches!(r.action, Action::Enable | Action::Disable) {
        let v=rt.rpc("config/value/write",json!({"keyPath":args[1],"value":r.action==Action::Enable,"mergeStrategy":"replace","filePath":rt.root.join("config.toml"),"expectedVersion":evidence.user_version}))?;
        Ok(Output {
            success: v["status"] == "ok" || v["status"] == "okOverridden",
            diagnostic: transport::diagnostic(&v.to_string()),
            value: Some(v),
        })
    } else {
        rt.run(&args, true)
    }
}
pub(super) fn response_matches(r: &Request, out: &Output) -> bool {
    let Some(v) = &out.value else { return false };
    if !out.success {
        return false;
    }
    {
        match r.action {
            Action::AddMarket => {
                v["marketplaceName"].as_str().is_some_and(valid_name)
                    && v["installedRoot"].is_string()
                    && v["alreadyAdded"].is_boolean()
            }
            Action::SyncMarket => {
                v["selectedMarketplaces"] == json!([r.target])
                    && v["upgradedRoots"].as_array().is_some_and(|a| a.len() == 1)
                    && v["errors"] == json!([])
            }
            Action::RemoveMarket => {
                v["marketplaceName"] == r.target && v.get("installedRoot").is_some()
            }
            Action::Enable | Action::Disable => {
                matches!(v["status"].as_str(), Some("ok" | "okOverridden"))
                    && v["version"].is_string()
                    && v["filePath"].is_string()
            }
            Action::Install | Action::Reinstall => {
                v["pluginId"] == r.target && v["installedPath"].is_string()
            }
            Action::Uninstall => v["pluginId"] == r.target,
            _ => false,
        }
    }
}
pub(super) fn postcondition(
    r: &Request,
    before: &Snapshot,
    after: &Snapshot,
    out: &Output,
) -> bool {
    if before.context != after.context || !preserves_installations(r, before, after) {
        return false;
    }
    let next = after;
    let plugin = next.plugins.iter().find(|p| p.id == r.target);
    let value = out.value.as_ref().unwrap_or(&Value::Null);
    match r.action {
        Action::AddMarket => {
            let name = value["marketplaceName"].as_str();
            next.markets
                .iter()
                .any(|m| Some(m.name.as_str()) == name && m.declared_in_target)
        }
        Action::RemoveMarket => !next
            .markets
            .iter()
            .any(|m| m.name == r.target && m.declared_in_target),
        Action::SyncMarket => {
            next.markets
                .iter()
                .any(|m| m.name == r.target && m.catalog_error.is_none())
                && before
                    .plugins
                    .iter()
                    .filter(|p| {
                        p.marketplace == r.target
                            && (p.installation_state != "absent"
                                || !p.installations.is_empty()
                                || p.user_enabled.is_some())
                    })
                    .all(|p| {
                        next.plugins.iter().find(|n| n.id == p.id).is_some_and(|n| {
                            n.user_enabled == p.user_enabled
                                && n.selected_enabled == p.selected_enabled
                        })
                    })
        }
        Action::Install | Action::Reinstall => plugin.is_some_and(|p| {
            p.installed_in_target
                && p.selected_enabled == Some(true)
                && p.local_root.as_ref().is_some_and(|p| Path::new(p).is_dir())
        }),
        Action::Enable => plugin.is_some_and(|p| p.selected_enabled == Some(true)),
        Action::Disable => plugin.is_some_and(|p| p.selected_enabled == Some(false)),
        Action::Uninstall => {
            plugin.is_none_or(|p| !p.installed_in_target && p.selected_enabled.is_none())
        }
        Action::Update => plugin.is_some_and(|p| {
            p.installed_in_target
                && p.version.as_deref() == value["newVersion"].as_str()
                && before
                    .plugins
                    .iter()
                    .find(|b| b.id == p.id)
                    .is_some_and(|b| b.selected_enabled == p.selected_enabled)
        }),
    }
}
const ACTIONS: &[Action] = &[
    Action::AddMarket,
    Action::SyncMarket,
    Action::RemoveMarket,
    Action::Install,
    Action::Enable,
    Action::Disable,
    Action::Uninstall,
    Action::Reinstall,
];
pub(super) fn defaults() -> Contract {
    Contract {
        capabilities: ACTIONS
            .iter()
            .copied()
            .map(|action| Capability {
                action,
                blocked_reason: None,
            })
            .collect(),
        sources: vec!["local".into(), "git".into()],
    }
}
pub(super) fn probe_sequence() -> Vec<Action> {
    let mut sequence = vec![
        Action::AddMarket,
        Action::Install,
        Action::Disable,
        Action::Reinstall,
        Action::Enable,
        Action::Uninstall,
        Action::RemoveMarket,
    ];
    // Reinstall enables again, so verify disabling once more before enable.
    sequence.insert(4, Action::Disable);
    sequence
}

pub(super) fn validate_context(context: &ResolvedContext) -> Result<(), String> {
    if context.target.layer == Layer::Local {
        Err(tr!("native.codex.no_local_layer").into())
    } else {
        Ok(())
    }
}
