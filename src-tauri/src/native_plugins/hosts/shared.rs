use super::super::{
    inventory::{hash, identity, local_path, optional_json, valid_name},
    model::*,
    transport::Runtime,
};
use crate::tr;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};
pub(super) fn text(v: &Value, k: &str) -> Option<String> {
    v[k].as_str().map(str::to_string)
}
pub(super) fn array(v: &Value) -> Result<&Vec<Value>, String> {
    v.as_array().ok_or(tr!("native.shared.manifest_incompatible").into())
}
pub(super) fn obj(v: &Value) -> Result<&serde_json::Map<String, Value>, String> {
    v.as_object().ok_or(tr!("native.shared.config_incompatible").into())
}
pub(super) fn apply_inventory_error(
    inventory_error: Option<&String>,
    capabilities: &mut [Capability],
    warnings: &mut Vec<String>,
) {
    if let Some(error) = inventory_error {
        warnings.push(tr!("native.manifest_read_failed", error = error));
        for capability in capabilities {
            if capability.action != Action::AddMarket {
                capability.blocked_reason = Some(tr!("native.manifest_incomplete").into());
            }
        }
    }
}
pub(super) fn sparse_paths(value: &Value) -> Vec<String> {
    value
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}
pub(super) fn install_blocked_reason(
    market_row: Option<&Market>,
    local: Option<&PathBuf>,
    source_missing: bool,
    restriction: Option<String>,
) -> Option<String> {
    if market_row.is_none() {
        Some(tr!("native.market_unavailable").into())
    } else if market_row.is_some_and(|m| m.catalog_error.is_some()) {
        Some(tr!("native.market_dir_incomplete").into())
    } else if local.is_some_and(|root| root.join("package.json").exists()) {
        Some(tr!("native.node_manifest_unverified").into())
    } else if source_missing && restriction.is_none() {
        Some(tr!("native.plugin_path_unknown").into())
    } else {
        restriction
    }
}
pub(super) fn source_summary(source: &Value) -> Value {
    if let Some(source) = source.as_str() {
        return json!(super::super::transport::redact_urls(source));
    }
    let mut summary = serde_json::Map::new();
    for key in ["source", "path", "url", "repo", "ref"] {
        if let Some(v) = source[key].as_str() {
            summary.insert(key.into(), json!(super::super::transport::redact_urls(v)));
        }
    }
    Value::Object(summary)
}
pub(super) fn installation_labels(p: &Plugin) -> Vec<String> {
    p.installations
        .iter()
        .map(|i| {
            format!(
                "{} · {}{}",
                p.id,
                i.scope,
                i.project_path
                    .as_ref()
                    .map(|r| format!(" · {r}"))
                    .unwrap_or_default()
            )
        })
        .collect()
}
pub(super) type Catalogs = BTreeMap<String, (Value, Option<PathBuf>)>;
pub(super) fn read_catalog(
    root: Option<String>,
    name: &str,
    manifests: &[&str],
    catalogs: &mut Catalogs,
    evidence: &mut Vec<Value>,
) -> Result<(), String> {
    let root = PathBuf::from(root.ok_or(tr!("native.shared.no_local_dir"))?);
    if !root.is_absolute() {
        return Err(tr!("native.shared.market_dir_not_absolute").into());
    }
    let paths = if root.is_file() {
        vec![root.clone()]
    } else {
        manifests.iter().map(|p| root.join(p)).collect()
    };
    let mut catalog = None;
    let mut read_error = None;
    for path in paths {
        match optional_json(&path) {
            Ok(doc) => {
                evidence.push(json!({"path":path,"content":doc}));
                if doc["name"] == name {
                    catalog = Some(doc);
                    break;
                }
            }
            Err(error) => {
                read_error.get_or_insert(error);
            }
        }
    }
    let doc = catalog.ok_or_else(|| {
        read_error.unwrap_or_else(|| tr!("native.shared.local_dir_missing").into())
    })?;
    let content_root = if root.is_file() {
        root.parent()
            .and_then(Path::parent)
            .ok_or(tr!("native.shared.json_missing_root"))?
    } else {
        &root
    };
    for entry in array(&doc["plugins"])? {
        let plugin_name = entry["name"]
            .as_str()
            .filter(|s| valid_name(s))
            .ok_or(tr!("native.shared.plugin_dir_identity_incompatible"))?;
        let id = format!("{plugin_name}@{name}");
        if catalogs.contains_key(&id) {
            return Err(tr!("native.shared.duplicate_plugin_identity").into());
        }
        let local = entry["source"]
            .as_str()
            .or_else(|| {
                (entry["source"]["source"] == "local")
                    .then(|| entry["source"]["path"].as_str())
                    .flatten()
            })
            .and_then(|source| local_path(content_root, source).ok())
            .filter(|p| p.is_dir());
        catalogs.insert(id, (entry.clone(), local));
    }
    Ok::<(), String>(())
}
pub(super) fn finish(
    rt: &Runtime,
    context: ResolvedContext,
    capabilities: Vec<Capability>,
    markets: Vec<Market>,
    plugins: Vec<Plugin>,
    warnings: Vec<String>,
    version: String,
    evidence: Vec<Value>,
) -> Snapshot {
    let executable = fs::canonicalize(&rt.executable).unwrap_or(rt.executable.clone());
    let executable_digest = fs::metadata(&executable)
        .map(|m| {
            json!([
                m.len(),
                m.modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_nanos().to_string())
            ])
        })
        .unwrap_or(Value::Null);
    let root = fs::canonicalize(&rt.root)
        .unwrap_or(rt.root.clone())
        .to_string_lossy()
        .into_owned();
    let fingerprint = hash(&json!([
        root,
        executable,
        executable_digest,
        version,
        evidence
    ]));
    Snapshot {
        host: rt.host,
        context,
        config_root: root,
        executable: executable.to_string_lossy().into_owned(),
        version,
        source_kinds: vec![],
        capabilities,
        markets,
        plugins,
        warnings,
        fingerprint,
    }
}

pub(super) fn check_context(request: &Request, snapshot: &Snapshot) -> Result<(), String> {
    if snapshot.host != request.host || snapshot.context.target != request.context {
        return Err(tr!("native.shared.host_identity_mismatch").into());
    }
    if let Some(c) = snapshot
        .capabilities
        .iter()
        .find(|c| c.action == request.action)
    {
        if let Some(reason) = &c.blocked_reason {
            return Err(reason.clone());
        }
    } else {
        return Err(tr!("native.shared.host_action_unsupported").into());
    }
    Ok(())
}
pub(super) fn check_target(
    request: &Request,
    snapshot: &Snapshot,
    sync_requires_owner: bool,
) -> Result<(), String> {
    let action = request.action;
    if matches!(action, Action::RemoveMarket | Action::SyncMarket) {
        if !valid_name(&request.target) {
            return Err(tr!("native.shared.invalid_market_identity").into());
        }
        let market = snapshot
            .markets
            .iter()
            .find(|m| m.name == request.target)
            .ok_or(tr!("native.shared.market_missing"))?;
        if action == Action::RemoveMarket || sync_requires_owner {
            if let Some(reason) = &market.read_only_reason {
                return Err(reason.clone());
            }
        }
        if action == Action::RemoveMarket {
            if let Some(reason) = &market.remove_blocked_reason {
                return Err(reason.clone());
            }
        } else {
            if let Some(reason) = &market.sync_blocked_reason {
                return Err(reason.clone());
            }
            if market.catalog_error.is_some() {
                return Err(tr!("native.shared.sync_dir_incomplete").into());
            }
            for p in snapshot.plugins.iter().filter(|p| {
                p.marketplace == market.name
                    && (p.installation_state != "absent" || !p.installations.is_empty())
            }) {
                if p.install_blocked_reason.is_some() || p.read_only_reason.is_some() {
                    return Err(tr!("native.shared.sync_requires_review").into());
                }
            }
        }
    } else {
        identity(&request.target)?;
        let plugin = snapshot
            .plugins
            .iter()
            .find(|p| p.id == request.target)
            .ok_or(tr!("native.shared.plugin_missing"))?;
        if let Some(reason) = &plugin.read_only_reason {
            return Err(reason.clone());
        }
        if matches!(action, Action::Install | Action::Reinstall | Action::Update) {
            if let Some(reason) = &plugin.install_blocked_reason {
                return Err(reason.clone());
            }
        }
        if action == Action::Uninstall
            && plugin
                .installations
                .iter()
                .any(|i| !snapshot.context.matches_installation(i))
        {
            return Err(tr!("native.shared.affects_shared_project").into());
        }
        if action == Action::Install
            && (plugin.installed_in_target || plugin.installation_state == "unconfirmed")
        {
            return Err(tr!("native.shared.target_has_install").into());
        }
        if action != Action::Install && plugin.installation_state == "absent" {
            return Err(tr!("native.shared.no_project_install").into());
        }
        if matches!(
            action,
            Action::Uninstall | Action::Update | Action::Reinstall
        ) && !plugin.installed_in_target
        {
            return Err(tr!("native.shared.other_layer_install").into());
        }
    }
    Ok(())
}
pub(super) fn validate_source(
    r: &Request,
    directories_only: bool,
    supports_url: bool,
) -> Result<(), String> {
    let source = r.source.trim();
    if source.is_empty() || source.starts_with('-') || source.chars().any(char::is_control) {
        return Err(tr!("native.shared.source_required").into());
    }
    if !matches!(r.source_kind.as_str(), "local" | "git" | "url") {
        return Err(tr!("native.shared.source_kind_invalid").into());
    }
    if r.source_kind == "local" {
        let path = Path::new(source);
        if !path.is_absolute() || !path.exists() || (directories_only && !path.is_dir()) {
            return Err(tr!("native.shared.local_source_invalid").into());
        }
    } else if source.starts_with("https://") || source.starts_with("http://") {
        let url = reqwest::Url::parse(source).map_err(|_| tr!("native.shared.source_url_invalid"))?;
        if !url.username().is_empty() || url.password().is_some() || url.query().is_some() {
            return Err(tr!("native.shared.source_has_credentials").into());
        }
    } else if r.source_kind != "git"
        || (!source.starts_with("git@")
            && !source.starts_with("ssh://")
            && !(source.split('/').count() == 2 && source.split('/').all(valid_name)))
    {
        return Err(tr!("native.shared.git_source_required").into());
    }
    if source.starts_with("ssh://") {
        let url = reqwest::Url::parse(source).map_err(|_| tr!("native.shared.ssh_url_invalid"))?;
        if url.password().is_some() || url.query().is_some() {
            return Err(tr!("native.shared.ssh_credentials").into());
        }
    }
    if r.source_kind == "url" && !supports_url {
        return Err(tr!("native.shared.json_url_unsupported").into());
    }
    if r.source_kind != "git" && (!r.reference.is_empty() || !r.sparse_paths.is_empty()) {
        return Err(tr!("native.shared.git_only_options").into());
    }
    if !r.reference.is_empty()
        && (r.reference.starts_with('-')
            || r.reference
                .chars()
                .any(|c| c.is_whitespace() || c.is_control())
            || source.contains('#'))
    {
        return Err(tr!("native.shared.branch_invalid").into());
    }
    for p in &r.sparse_paths {
        if p.is_empty()
            || p.starts_with('-')
            || Path::new(p).is_absolute()
            || p.chars().any(char::is_control)
            || Path::new(p)
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir))
        {
            return Err(tr!("native.shared.sparse_relative").into());
        }
    }
    Ok(())
}
/// Guards every host shares: sources that run commands or install
/// dependencies are never installable from the app.
pub(super) fn restricted_source(entry: &Value) -> Option<String> {
    if entry["source"]["source"] == "command"
        || !entry["source"]["headersHelper"].is_null()
        || !entry["headersHelper"].is_null()
    {
        return Some(tr!("native.shared.source_requires_command").into());
    }
    if entry
        .get("dependencies")
        .is_some_and(|d| d.as_array().is_none_or(|a| !a.is_empty()))
    {
        return Some(tr!("native.shared.dependency_unverified").into());
    }
    None
}

/// Installable sources must be `./`-relative and stay inside the plugin
/// folder.
pub(super) fn unverified_path_reason(path: Option<&str>) -> Option<String> {
    if path.is_none_or(|p| {
        !p.starts_with("./")
            || Path::new(p)
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir))
    }) {
        return Some(tr!("native.shared.contract_unverified").into());
    }
    None
}

pub(super) fn consequences(r: &Request, snapshot: &Snapshot) -> (Vec<String>, Vec<String>) {
    let mut lines = vec![tr!("native.shared.consequence_target", label = snapshot.context.label())];
    let market_name = identity(&r.target)
        .map(|(_, market)| market)
        .unwrap_or(&r.target);
    if let Some(market) = snapshot.markets.iter().find(|m| m.name == market_name) {
        lines.push(tr!("native.shared.market_source_line", name = &market.name, source = &market.source));
    }
    let affected = snapshot
        .markets
        .iter()
        .find(|m| m.name == r.target)
        .map(|m| m.affected_plugins.clone())
        .unwrap_or_else(|| {
            snapshot
                .plugins
                .iter()
                .find(|p| p.id == r.target)
                .map(installation_labels)
                .unwrap_or_default()
        });
    if matches!(
        r.action,
        Action::SyncMarket | Action::Update | Action::Reinstall
    ) {
        lines.push(tr!("native.shared.shared_content_note").into());
    }
    if r.action == Action::SyncMarket {
        lines.push(tr!("native.shared.sync_note").into());
    }
    (lines, affected)
}
pub(super) fn preserves_installations(r: &Request, before: &Snapshot, after: &Snapshot) -> bool {
    let foreign = |snapshot: &Snapshot| {
        let mut rows = Vec::new();
        for p in &snapshot.plugins {
            for i in &p.installations {
                if !snapshot.context.matches_installation(i) {
                    let content_change = (matches!(r.action, Action::Update | Action::Reinstall)
                        && p.id == r.target)
                        || r.action == Action::SyncMarket && p.marketplace == r.target;
                    rows.push((
                        p.id.clone(),
                        i.scope.clone(),
                        i.project_path.clone(),
                        if content_change {
                            None
                        } else {
                            i.version.clone()
                        },
                        if content_change { None } else { i.path.clone() },
                    ));
                }
            }
        }
        rows.sort();
        rows
    };
    foreign(before) == foreign(after)
}
