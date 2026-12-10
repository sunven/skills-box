use super::super::{Configuration, Host, Layer, RuntimeAction, Snapshot};
use super::external::{External, HostRuntime};
use crate::tr;
use crate::paths::AppPaths;
use sha2::{Digest, Sha256};
use std::{fs, sync::atomic::AtomicBool};

pub(super) fn observe(
    config: &Configuration,
    snapshot: &mut Snapshot,
    revision: &mut Sha256,
    paths: &AppPaths,
    external: &dyn External,
) -> Result<(), String> {
    let mut settings = vec![
        external
            .config_root(Host::Claude, paths)?
            .join("settings.json"),
    ];
    if let Some(root) = &config.project_root {
        settings.extend([
            root.join(".claude/settings.json"),
            root.join(".claude/settings.local.json"),
        ]);
    }
    for path in settings {
        revision.update(path.as_os_str().as_encoded_bytes());
        match fs::read(path) {
            Ok(bytes) => {
                revision.update([1]);
                revision.update(bytes);
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => revision.update([0]),
            Err(_) => return Err(tr!("mcp.claude.approval_check_failed").into()),
        }
    }
    snapshot
        .warnings
        .push(tr!("mcp.claude.effective_note").into());

    Ok(())
}

pub(super) fn run(
    rt: &dyn HostRuntime,
    snapshot: &Snapshot,
    name: &str,
    action: RuntimeAction,
    cancel: &AtomicBool,
) -> Result<(String, String), String> {
    let expected = snapshot
        .entries
        .iter()
        .rev()
        .find(|e| e.name == name)
        .ok_or(tr!("mcp.claude.config_missing"))?;
    let (_, output) = rt.run_mcp(
        &["mcp".into(), "get".into(), "--".into(), name.to_owned()],
        cancel,
    )?;
    let actual = output
        .lines()
        .find_map(|line| line.trim().strip_prefix("Scope:"))
        .unwrap_or("")
        .trim();
    let expected_label = match expected.layer {
        Layer::User => "User",
        Layer::Project => "Project",
        Layer::Local => "Local",
    };
    if !actual.starts_with(expected_label) {
        return Err(tr!("mcp.claude.other_layer").into());
    }
    if matches!(action, RuntimeAction::Check) {
        return Ok(status(&output));
    }
    let verb = match action {
        RuntimeAction::Check => "get",
        RuntimeAction::Login => "login",
        RuntimeAction::Logout => "logout",
    };
    let args = vec!["mcp".into(), verb.into(), "--".into(), name.to_owned()];
    let (success, _) = rt.run_mcp(&args, cancel)?;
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

fn status(output: &str) -> (String, String) {
    let status = output
        .lines()
        .find_map(|line| line.trim().strip_prefix("Status:"))
        .unwrap_or("")
        .trim()
        .to_lowercase();
    let (state, label) = if status.contains("pending approval") {
        ("approval_required", tr!("mcp.claude.status_approval_required"))
    } else if status.contains("disabled") {
        ("disabled", tr!("mcp.claude.status_project_disabled"))
    } else if status.contains("needs authentication") || status.contains("authentication required")
    {
        ("authenticationRequired", tr!("mcp.claude.status_login_required"))
    } else if status.contains("connected") && !status.contains("disconnected") {
        ("connected", tr!("mcp.status.connected"))
    } else if status.contains("failed") {
        ("failed", tr!("mcp.status.failed"))
    } else {
        ("unknown", tr!("mcp.claude.status_unknown"))
    };
    (state.into(), label.into())
}
