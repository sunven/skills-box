use super::super::{
    Change, Configuration, Entry, Layer, Plan, RuntimeAction, Snapshot, without_nulls,
};
use super::external::HostRuntime;
use crate::tr;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

pub(super) fn observe(
    snapshot: &mut Snapshot,
    revision: &mut Sha256,
    runtime: Option<&dyn HostRuntime>,
) -> Result<(), String> {
    let native =
        runtime.map(|rt| rt.rpc("config/read", json!({"cwd":rt.cwd(),"includeLayers":true})));
    if let Some(Ok(native)) = native {
        // Bind previews and runtime results to inherited layers and trust state too.
        revision.update(serde_json::to_vec(&native).map_err(|e| e.to_string())?);
        reconcile(snapshot, &native);
    } else {
        revision.update(b"native-config-unavailable");
        snapshot
            .warnings
            .push(tr!("mcp.codex.unverified_config").into());
        for entry in &mut snapshot.entries {
            entry.effective = None;
        }
    }

    Ok(())
}

/// Native layers are ordered by precedence. Keep editable file identities and
/// expose other loaded sources without guessing which local file owns them.
fn reconcile(snapshot: &mut Snapshot, native: &Value) {
    use crate::native_plugins::transport::same_path;
    let Some(layers) = native["layers"].as_array() else {
        for entry in &mut snapshot.entries {
            entry.effective = None;
        }
        snapshot
            .warnings
            .push(tr!("mcp.codex.no_layer").into());
        return;
    };
    for entry in &mut snapshot.entries {
        entry.effective = Some(false);
    }
    let mut seen = std::collections::HashSet::new();
    for source in layers {
        let origin = &source["name"];
        let path = origin["file"].as_str().map(PathBuf::from).or_else(|| {
            origin["dotCodexFolder"]
                .as_str()
                .map(|p| PathBuf::from(p).join("config.toml"))
        });
        let Some(servers) = source["config"]["mcp_servers"].as_object() else {
            continue;
        };
        let skipped = source["disabledReason"].as_str();
        for (name, definition) in servers {
            let editable = path.as_ref().and_then(|path| {
                snapshot.entries.iter().position(|e| {
                    e.name == *name
                        && same_path(Path::new(&e.path), path)
                        && origin["profile"].is_null()
                })
            });
            let index = editable.unwrap_or_else(|| {
                snapshot.entries.push(Entry {
                    source_id: origin.to_string(),
                    name: name.clone(),
                    layer: if origin["type"] == "project" {
                        Layer::Project
                    } else {
                        Layer::User
                    },
                    path: path
                        .as_ref()
                        .map(|p| p.to_string_lossy().into_owned())
                        .unwrap_or_else(|| origin.to_string()),
                    definition: definition.clone(),
                    enabled: None,
                    effective: None,
                    effective_definition: None,
                    read_only_reason: Some(
                        tr!("mcp.codex.inherited_entry").into(),
                    ),
                });
                snapshot.entries.len() - 1
            });
            let effective = skipped.is_none()
                && seen.insert(name.clone())
                && native["config"]["mcp_servers"].get(name).is_some();
            let entry = &mut snapshot.entries[index];
            entry.effective = Some(effective);
            if effective {
                let value = without_nulls(&native["config"]["mcp_servers"][name]);
                entry.enabled = value["enabled"].as_bool().or(Some(true));
                entry.effective_definition = Some(value);
            }
            if let Some(reason) = skipped {
                snapshot
                    .warnings
                    .push(tr!("mcp.codex.source_unloaded", name = &name, reason = &reason));
            }
        }
    }
}

pub(super) fn validate_changes(observed: &Snapshot, changes: &[Change]) -> Result<(), String> {
    for change in changes {
        if let Some(next) = change
            .definition
            .as_ref()
            .filter(|_| change.layer == Layer::Project)
        {
            let incompatible = observed.entries.iter().any(|entry| {
                entry.name == change.name
                    && (entry.layer == Layer::User || entry.read_only_reason.is_some())
                    && ((entry.definition.get("command").is_some() && next.get("url").is_some())
                        || (entry.definition.get("url").is_some() && next.get("command").is_some()))
            });
            if incompatible {
                return Err(tr!("mcp.codex.field_merge_project").into());
            }
        }
    }

    Ok(())
}

pub(super) fn apply(
    config: &Configuration,
    plan: &Plan,
    backup: &Path,
    discover: impl FnOnce() -> Result<Box<dyn HostRuntime>, String>,
) -> Result<Snapshot, String> {
    let mut edits = Vec::new();
    let official = plan.changes.iter().all(|change| {
        if change.layer != Layer::User {
            return false;
        }
        let key = format!(
            "mcp_servers.{}",
            serde_json::to_string(&change.name).unwrap()
        );
        let old = plan
            .before
            .entries
            .iter()
            .find(|e| e.layer == change.layer && e.name == change.name)
            .map(|e| &e.definition)
            .unwrap_or(&Value::Null);
        let Some(next) = plan
            .after
            .entries
            .iter()
            .find(|e| e.layer == change.layer && e.name == change.name)
        else {
            return false;
        };
        collect_edits(&key, old, &next.definition, &mut edits)
    });
    if official
        && !edits.is_empty()
        && let Ok(rt) = discover()
    {
        let native = rt.rpc("config/read", json!({"cwd":rt.cwd(),"includeLayers":true}))?;
        let version = native["layers"]
            .as_array()
            .and_then(|layers| {
                layers.iter().find(|layer| {
                    layer["name"]["type"] == "user"
                        && layer["name"]["profile"].is_null()
                        && layer["name"]["file"].as_str().is_some_and(|p| {
                            crate::native_plugins::transport::same_path(
                                std::path::Path::new(p),
                                &config.user_file,
                            )
                        })
                })
            })
            .and_then(|layer| layer["version"].as_str())
            .ok_or(tr!("mcp.codex.user_version_missing"))?;
        return config.apply_with(plan, backup, |path, _| {
            rt.rpc(
                "config/batchWrite",
                json!({"edits":edits,"filePath":path,"expectedVersion":version}),
            )
            .map(|_| ())
        });
    }
    config.apply(plan, backup)
}

pub(super) fn run(
    rt: &dyn HostRuntime,
    name: &str,
    action: RuntimeAction,
    cancel: &AtomicBool,
) -> Result<(String, String), String> {
    if matches!(action, RuntimeAction::Check) {
        let value = rt.mcp_status(name, cancel)?;
        let row = value["data"]
            .as_array()
            .and_then(|rows| rows.iter().find(|r| r["name"] == name))
            .ok_or(tr!("mcp.codex.status_missing"))?;
        let status = row["runtimeStatus"].as_str().unwrap_or("unknown");
        let label = match status {
            "connected" => tr!("mcp.status.connected"),
            "authenticationRequired" => tr!("mcp.codex.status_auth_required"),
            "failed" => tr!("mcp.status.failed"),
            "disabled" => tr!("mcp.codex.status_disabled"),
            "cancelled" => tr!("mcp.codex.status_cancelled"),
            "starting" => tr!("mcp.codex.status_starting"),
            "notStarted" => tr!("mcp.codex.status_not_started"),
            _ => tr!("mcp.codex.status_unknown"),
        };
        return Ok((
            status.into(),
            tr!(
                "mcp.codex.summary",
                label = &label,
                auth = row["authStatus"].as_str().unwrap_or(&tr!("management.unknown_value")),
                tools = row["tools"].as_object().map_or(0, |o| o.len())
            ),
        ));
    }
    let verb = match action {
        RuntimeAction::Check => "get",
        RuntimeAction::Login => "login",
        RuntimeAction::Logout => "logout",
    };
    let mut args: Vec<String> = vec![];
    // The standalone Codex MCP CLI reads global config even when cwd is a
    // project. A private, short-lived native profile supplies the effective
    // definition while retaining the host's original credential store.
    let native = rt.rpc("config/read", json!({"cwd":rt.cwd(),"includeLayers":true}))?;
    let definition = &native["config"]["mcp_servers"][name];
    if !definition.is_object() {
        return Err(tr!("mcp.codex.not_loaded").into());
    }
    if definition.get("url").is_none() {
        return Err(tr!("mcp.codex.stdio_no_oauth").into());
    }
    let mut profile = json!({"mcp_servers":{name.to_owned():definition}});
    for key in [
        "mcp_oauth_credentials_store",
        "mcp_oauth_callback_port",
        "mcp_oauth_callback_url",
        "mcp_enterprise_managed_auth",
        "auth_keyring_backend",
    ] {
        if let Some(value) = native["config"].get(key).filter(|v| !v.is_null()) {
            profile[key] = value.clone();
        }
    }
    let bytes = toml_edit::ser::to_string(&without_nulls(&profile))
        .map_err(|_| tr!("mcp.codex.auth_context_failed"))?;
    fs::create_dir_all(rt.root()).map_err(|e| e.to_string())?;
    // The profile must live in CODEX_HOME for `-p <name>` to find it, so an
    // abort between creation and drop leaves it behind. Only this function
    // creates these files and writes are serialized, so none can be live here.
    if let Ok(entries) = fs::read_dir(rt.root()) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.starts_with("skills-box-mcp-") && name.ends_with(".config.toml") {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
    let mut file = tempfile::Builder::new()
        .prefix("skills-box-mcp-")
        .suffix(".config.toml")
        .tempfile_in(rt.root())
        .map_err(|e| e.to_string())?;
    use std::io::Write;
    file.write_all(bytes.as_bytes())
        .map_err(|e| e.to_string())?;
    let filename = file
        .path()
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or(tr!("mcp.codex.temp_context_invalid"))?;
    args.extend([
        "-p".into(),
        filename.trim_end_matches(".config.toml").into(),
    ]);
    let profile_file = file;

    args.extend(["mcp".into(), verb.into(), "--".into(), name.to_owned()]);
    let (success, _) = rt.run_mcp(&args, cancel)?;
    drop(profile_file);
    Ok((
        if success { "completed" } else { "failed" }.into(),
        if success {
            tr!("mcp.auth.completed")
        } else {
            tr!("mcp.auth.incomplete")
        }
        .into(),
    ))
}

// Leaf edits preserve comments on unchanged fields. Native deletion gaps use
// the local document editor, which has the same version/backup/readback contract.
fn collect_edits(key: &str, before: &Value, after: &Value, edits: &mut Vec<Value>) -> bool {
    if before == after {
        return true;
    }
    if let (Some(old), Some(new)) = (before.as_object(), after.as_object()) {
        if old.keys().any(|key| !new.contains_key(key)) {
            return false;
        }
        return new.iter().all(|(field, value)| {
            collect_edits(
                &format!("{key}.{}", serde_json::to_string(field).unwrap()),
                old.get(field).unwrap_or(&Value::Null),
                value,
                edits,
            )
        });
    }
    edits.push(json!({"keyPath":key,"value":after,"mergeStrategy":"replace"}));
    true
}
