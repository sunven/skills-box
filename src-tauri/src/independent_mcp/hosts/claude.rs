use super::super::{Configuration, Host, Layer, RuntimeAction, Snapshot};
use super::external::{External, HostRuntime};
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
            Err(_) => return Err("无法核对 Claude 项目批准设置，请检查文件权限。".into()),
        }
    }
    snapshot
        .warnings
        .push("生效关系按可读取的用户和项目定义展示，组织策略及项目批准状态需在宿主核对。".into());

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
        .ok_or("MCP 配置已不存在。")?;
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
        return Err("Claude 当前选择了其他配置层，项目可能尚未批准。请在宿主核对项目信任与 MCP 批准后重试。".into());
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
            "宿主授权操作已完成。"
        } else {
            "授权未完成，宿主可能需要交互、项目批准或不同的授权方式。请在宿主核对后重试。"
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
        ("approval_required", "需要在 Claude Code 批准项目 MCP")
    } else if status.contains("disabled") {
        ("disabled", "此项目已禁用")
    } else if status.contains("needs authentication") || status.contains("authentication required")
    {
        ("authenticationRequired", "需要登录授权")
    } else if status.contains("connected") && !status.contains("disconnected") {
        ("connected", "已连接")
    } else if status.contains("failed") {
        ("failed", "连接失败")
    } else {
        ("unknown", "宿主未返回可识别的连接状态")
    };
    (state.into(), label.into())
}
