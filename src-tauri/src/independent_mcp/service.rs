use super::*;
use crate::{
    native_plugins::{Context, ResolvedContext, transport::Runtime},
    paths::AppPaths,
    projects::ProjectRegistry,
    tasks::TaskManager,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

#[derive(Clone)]
pub struct Service(Arc<Inner>);
struct Inner {
    paths: AppPaths,
    projects: Arc<ProjectRegistry>,
    tasks: TaskManager,
    previews: Mutex<HashMap<String, Prepared>>,
    active_action: Mutex<Option<(Host, Context, Arc<AtomicBool>)>>,
}
struct Prepared {
    host: Host,
    context: ResolvedContext,
    config: Configuration,
    plan: Plan,
    created: u64,
    observed_fingerprint: String,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    pub host: Host,
    pub context: ResolvedContext,
    pub snapshot: Snapshot,
    pub cli_available: bool,
    pub cli_error: Option<String>,
    pub operation: Option<Value>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Request {
    pub host: Host,
    pub context: Context,
    pub fingerprint: String,
    pub changes: Vec<Change>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub token: String,
    pub context: ResolvedContext,
    pub changes: Vec<Value>,
    pub paths: Vec<String>,
    pub consequences: Vec<String>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    pub status: String,
    pub message: String,
    pub snapshot: Option<Snapshot>,
    pub items: Vec<Value>,
    pub backup_directory: String,
}
#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeAction {
    Check,
    Login,
    Logout,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeResult {
    pub name: String,
    pub status: String,
    pub message: String,
    pub checked_at: u64,
    pub fingerprint: String,
}

impl Service {
    pub fn new(paths: AppPaths, projects: Arc<ProjectRegistry>, tasks: TaskManager) -> Self {
        Self(Arc::new(Inner {
            paths,
            projects,
            tasks,
            previews: Mutex::new(HashMap::new()),
            active_action: Mutex::new(None),
        }))
    }
    fn resolve(&self, context: &Context) -> Result<ResolvedContext, String> {
        if context.scope.is_global() {
            if context.layer != Layer::User {
                return Err("全局只能选择用户配置层。".into());
            }
            return Ok(ResolvedContext::default());
        }
        let entry = self
            .0
            .projects
            .lookup_available(context.scope.project_id().ok_or("无效项目。")?)
            .map_err(|e| e.message)?;
        Ok(ResolvedContext {
            target: context.clone(),
            project_root: Some(entry.project.root.to_string_lossy().into()),
            project_name: Some(entry.project.display_name),
            revision: Some(entry.project.check_revision),
        })
    }
    fn config(&self, host: Host, context: &ResolvedContext) -> Result<Configuration, String> {
        let root = config_root(host, &self.0.paths)?;
        let user_file = if host == Host::Codex {
            root.join("config.toml")
        } else if std::env::var_os("CLAUDE_CONFIG_DIR")
            .filter(|s| !s.is_empty())
            .is_some()
        {
            root.join(".claude.json")
        } else {
            self.0.paths.home().join(".claude.json")
        };
        Ok(Configuration::new(
            host,
            user_file,
            context.project_root.as_ref().map(PathBuf::from),
        ))
    }
    fn runtime(&self, host: Host, context: &ResolvedContext) -> Result<Runtime, String> {
        let mut runtime = Runtime::discover(host, &self.0.paths)?;
        if let Some(root) = &context.project_root {
            runtime.cwd = root.into();
        }
        Ok(runtime)
    }
    fn snapshot(
        &self,
        config: &Configuration,
        runtime: Option<&Runtime>,
    ) -> Result<Snapshot, String> {
        let mut snapshot = config.read()?;
        let mut revision = Sha256::new();
        revision.update(snapshot.fingerprint.as_bytes());
        if config.host == Host::Codex {
            let native =
                runtime.map(|rt| rt.rpc("config/read", json!({"cwd":rt.cwd,"includeLayers":true})));
            if let Some(Ok(native)) = native {
                // Bind previews and runtime results to inherited layers and trust state too.
                revision.update(serde_json::to_vec(&native).map_err(|e| e.to_string())?);
                config.reconcile_native(&mut snapshot, &native);
            } else {
                revision.update(b"native-config-unavailable");
                snapshot
                    .warnings
                    .push("无法核对原生生效配置，请在宿主检查配置语法或版本。".into());
                for entry in &mut snapshot.entries {
                    entry.effective = None;
                }
            }
        } else {
            let mut settings =
                vec![config_root(Host::Claude, &self.0.paths)?.join("settings.json")];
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
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                        revision.update([0])
                    }
                    Err(_) => return Err("无法核对 Claude 项目批准设置，请检查文件权限。".into()),
                }
            }
            snapshot.warnings.push(
                "生效关系按可读取的用户和项目定义展示，组织策略及项目批准状态需在宿主核对。".into(),
            );
        }
        snapshot.fingerprint = format!("{:x}", revision.finalize());
        Ok(snapshot)
    }
    fn record_path(&self, host: Host) -> PathBuf {
        self.0
            .paths
            .runtime_dir()
            .join(format!("mcp-{}.json", host.command()))
    }
    fn record(
        &self,
        host: Host,
        context: &ResolvedContext,
        phase: &str,
        message: &str,
    ) -> Result<(), String> {
        crate::fsutil::write_atomic_private(
            &self.record_path(host),
            &serde_json::to_vec(&json!({"context":context,"phase":phase,"message":message,"taskId":self.0.tasks.active_mutation().map(|m|m.task_id)}))
                .map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())
    }
    pub async fn read(&self, host: Host, target: Context) -> Result<Page, String> {
        let service = self.clone();
        tokio::task::spawn_blocking(move || {
            let context = service.resolve(&target)?;
            let config = service.config(host, &context)?;
            let runtime = service.runtime(host, &context);
            let snapshot = service.snapshot(&config, runtime.as_ref().ok())?;
            let mut operation: Option<Value> = fs::read(service.record_path(host))
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok());
            if let Some(record) = operation.as_mut() {
                record["inCurrentContext"] =
                    json!(record["context"] == serde_json::to_value(&context).unwrap_or_default());
                record["canCancel"] = json!(service.0.active_action.lock().ok().is_some_and(|a| {
                    a.as_ref()
                        .is_some_and(|(h, c, _)| *h == host && c == &target)
                }));
            }
            if let Some(record) = operation.as_mut() {
                if record["phase"] == "writing"
                    && !service
                        .0
                        .tasks
                        .active_mutation()
                        .is_some_and(|m| record["taskId"].as_str() == Some(&m.task_id))
                {
                    record["phase"] = json!("interrupted");
                    record["message"] = json!("上次 MCP 操作中断，请核对当前配置和备份。");
                }
            }
            Ok(Page {
                host,
                context,
                snapshot,
                cli_available: runtime.is_ok(),
                cli_error: runtime.err(),
                operation,
            })
        })
        .await
        .map_err(|e| e.to_string())?
    }
    pub async fn prepare(&self, request: Request) -> Result<Preview, String> {
        let service = self.clone();
        tokio::task::spawn_blocking(move || {
            let context = service.resolve(&request.context)?;
            let config = service.config(request.host, &context)?;
            if !context.target.scope.is_global()
                && request.changes.iter().any(|change| change.layer == Layer::User) {
                return Err("修改全局定义请切换到全局管理。".into());
            }
            let runtime = service.runtime(request.host, &context);
            let observed = service.snapshot(&config, runtime.as_ref().ok())?;
            if request.host == Host::Codex {
                for change in &request.changes {
                    if let Some(next) = change.definition.as_ref().filter(|_| change.layer == Layer::Project) {
                        let incompatible = observed.entries.iter().any(|entry| {
                            entry.name == change.name
                                && (entry.layer == Layer::User || entry.read_only_reason.is_some())
                                && ((entry.definition.get("command").is_some() && next.get("url").is_some())
                                    || (entry.definition.get("url").is_some() && next.get("command").is_some()))
                        });
                        if incompatible {
                            return Err("Codex 按字段合并配置，项目覆盖不能切换继承项的传输方式。请使用新的服务名或调整原来源。".into());
                        }
                    }
                }
            }
            let plan = config.prepare(request.changes)?;
            if request.fingerprint != observed.fingerprint {
                return Err("配置已变化，请重新读取后再预览。".into());
            }
            let token = uuid::Uuid::new_v4().to_string();
            let changes = plan.changes.iter().map(|change| {
                let old = plan.before.entries.iter()
                    .find(|entry| entry.name == change.name && entry.layer == change.layer)
                    .map(|entry| &entry.definition).unwrap_or(&Value::Null);
                let next = plan.after.entries.iter()
                    .find(|entry| entry.name == change.name && entry.layer == change.layer)
                    .map(|entry| &entry.definition).unwrap_or(&Value::Null);
                json!({
                    "name": change.name,
                    "layer": change.layer,
                    "before": redact(old),
                    "after": redact(next),
                    "enabled": change.enabled,
                })
            }).collect();
            let mut consequences = vec!["写入前备份并检查外部变化，完成后核对原生配置。删除配置保留独立登录凭据。".into()];
            for change in &plan.changes {
                let inherited: Vec<_> = observed.entries.iter()
                    .filter(|entry| entry.name == change.name && (entry.layer != change.layer || entry.read_only_reason.is_some()))
                    .map(|entry| format!("{} · {}", entry.layer.label(), entry.path))
                    .collect();
                if change.definition.is_some() && !inherited.is_empty() {
                    consequences.push(format!(
                        "{} 将写入{}。已有同名来源 {}，项目配置可能覆盖或合并这些定义，生效结果按宿主层级核对。",
                        change.name, change.layer.label(), inherited.join("、")
                    ));
                }
                if change.definition.is_none() && change.enabled.is_none() {
                    let remaining: Vec<_> = plan.after.entries.iter()
                        .chain(observed.entries.iter().filter(|entry| entry.read_only_reason.is_some()))
                        .filter(|entry| entry.name == change.name)
                        .map(|entry| format!("{} · {}", entry.layer.label(), entry.path))
                        .collect();
                    let description = if remaining.is_empty() {
                        "为空".into()
                    } else {
                        format!("仍有 {}，以宿主的层级和信任规则决定生效来源", remaining.join("、"))
                    };
                    consequences.push(format!(
                        "移除 {} 的{}配置后，同名来源{}。",
                        change.name, change.layer.label(), description
                    ));
                }
                if request.host == Host::Claude && change.enabled.is_some() {
                    consequences.push(format!(
                        "{} 的启停按项目服务名保存，作用于此项目的有效同名服务。", change.name
                    ));
                }
            }
            let preview = Preview {
                token: token.clone(),
                context: context.clone(),
                changes,
                paths: plan.writes.iter().map(|(path, _, _)| path.to_string_lossy().into()).collect(),
                consequences,
            };
            let mut previews = service.0.previews.lock().map_err(|_| "预览状态不可用。")?;
            previews.retain(|_, prepared| crate::time::now_ms().saturating_sub(prepared.created) < 600_000);
            if previews.len() >= 16 { previews.clear(); }
            previews.insert(token, Prepared {
                host: request.host,
                context,
                config,
                plan,
                created: crate::time::now_ms(),
                observed_fingerprint: observed.fingerprint,
            });
            Ok(preview)
        })
        .await
        .map_err(|error| error.to_string())?
    }
    pub async fn execute(&self, token: String) -> Result<Outcome, String> {
        let prepared = self
            .0
            .previews
            .lock()
            .map_err(|_| "预览状态不可用。")?
            .remove(&token)
            .ok_or("预览已失效，请重新确认。")?;
        if crate::time::now_ms().saturating_sub(prepared.created) > 600_000 {
            return Err("预览已过期。".into());
        }
        let guard = self
            .0
            .tasks
            .begin_mcp(
                prepared.context.target.scope.clone(),
                format!("{} MCP 配置", prepared.host.command()),
            )
            .map_err(|e| e.message)?;
        let service = self.clone();
        tokio::task::spawn_blocking(move || {
            let _guard = guard;
            let current = service.resolve(&prepared.context.target)?;
            let config = service.config(prepared.host, &current)?;
            if current != prepared.context || config.user_file != prepared.config.user_file {
                return Err("项目或配置根已变化，请重新预览。".into());
            }
            let runtime = service.runtime(prepared.host, &current);
            if service
                .snapshot(&config, runtime.as_ref().ok())?
                .fingerprint
                != prepared.observed_fingerprint
            {
                return Err("配置已变化，请重新预览。".into());
            }
            service.record(prepared.host, &current, "writing", "正在写入并核对配置。")?;
            let backup = service.0.paths.app_data().join("mcp-backups").join(&token);
            let result = service.write_plan(&config, &prepared, &backup);
            let snapshot = config.read().ok();
            let items: Vec<Value> =
                prepared
                    .plan
                    .changes
                    .iter()
                    .map(|change| {
                        let expected =
                            prepared.plan.after.entries.iter().find(|entry| {
                                entry.name == change.name && entry.layer == change.layer
                            });
                        let observed = snapshot.as_ref().and_then(|snapshot| {
                            snapshot.entries.iter().find(|entry| {
                                entry.name == change.name && entry.layer == change.layer
                            })
                        });
                        let matched = snapshot.as_ref().is_some_and(|snapshot| {
                            if let Some(enabled) = change.enabled {
                                return snapshot.entries.iter().any(|entry| {
                                    entry.name == change.name
                                        && (prepared.host == Host::Claude
                                            || entry.layer == change.layer)
                                        && entry.enabled == Some(enabled)
                                });
                            }
                            observed.map(|entry| &entry.definition)
                                == expected.map(|entry| &entry.definition)
                        });
                        let status = if matched {
                            "已完成并核对"
                        } else if snapshot.is_none() {
                            "结果待核对"
                        } else {
                            "未完成，请重新读取后重试"
                        };
                        json!({"name":change.name, "layer":change.layer, "status":status})
                    })
                    .collect();
            let (status, mut message) = match result {
                Ok(_) if items.iter().all(|item| item["status"] == "已完成并核对") => (
                    "succeeded",
                    "配置已保存并核对。现有宿主会话的重载状态请另行核对。".into(),
                ),
                Ok(_) => (
                    "unconfirmed",
                    "写入已返回，但重新读取未能核对全部结果，请刷新后检查。".into(),
                ),
                Err(error) => ("unconfirmed", error),
            };
            if let Err(error) = service.record(prepared.host, &current, "finished", &message) {
                message.push_str(&format!(" 操作记录保存失败：{error}"));
            }
            Ok(Outcome {
                status: status.into(),
                message,
                snapshot,
                items,
                backup_directory: backup.to_string_lossy().into(),
            })
        })
        .await
        .map_err(|error| error.to_string())?
    }
    fn write_plan(
        &self,
        config: &Configuration,
        prepared: &Prepared,
        backup: &std::path::Path,
    ) -> Result<Snapshot, String> {
        let mut edits = Vec::new();
        let official = prepared.host == Host::Codex
            && prepared.plan.changes.iter().all(|change| {
                if change.layer != Layer::User {
                    return false;
                }
                let key = format!(
                    "mcp_servers.{}",
                    serde_json::to_string(&change.name).unwrap()
                );
                let old = prepared
                    .plan
                    .before
                    .entries
                    .iter()
                    .find(|e| e.layer == change.layer && e.name == change.name)
                    .map(|e| &e.definition)
                    .unwrap_or(&Value::Null);
                let Some(next) = prepared
                    .plan
                    .after
                    .entries
                    .iter()
                    .find(|e| e.layer == change.layer && e.name == change.name)
                else {
                    return false;
                };
                collect_edits(&key, old, &next.definition, &mut edits)
            });
        if official && !edits.is_empty() {
            if let Ok(rt) = self.runtime(prepared.host, &prepared.context) {
                let native = rt.rpc("config/read", json!({"cwd":rt.cwd,"includeLayers":true}))?;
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
                    .ok_or("无法取得用户配置版本，请重新读取。")?;
                return config.apply_with(&prepared.plan, backup, |path, _| {
                    rt.rpc(
                        "config/batchWrite",
                        json!({"edits":edits,"filePath":path,"expectedVersion":version}),
                    )
                    .map(|_| ())
                });
            }
        }
        config.apply(&prepared.plan, backup)
    }
    pub fn cancel_action(&self, host: Host, context: &Context) -> Result<(), String> {
        let active = self
            .0
            .active_action
            .lock()
            .map_err(|_| "操作状态不可用。")?;
        let Some((active_host, active_context, cancel)) = active.as_ref() else {
            return Ok(());
        };
        if *active_host != host || active_context != context {
            return Err("当前操作属于另一个 Agent 或配置层。".into());
        }
        cancel.store(true, Ordering::Relaxed);
        Ok(())
    }
    pub async fn runtime_action(
        &self,
        host: Host,
        context: Context,
        name: String,
        fingerprint: String,
        action: RuntimeAction,
    ) -> Result<RuntimeResult, String> {
        let guard = self
            .0
            .tasks
            .begin_mcp(
                context.scope.clone(),
                format!("{} MCP · {}", host.command(), name),
            )
            .map_err(|e| e.message)?;
        let cancel = Arc::new(AtomicBool::new(false));
        *self
            .0
            .active_action
            .lock()
            .map_err(|_| "操作状态不可用。")? = Some((host, context.clone(), cancel.clone()));
        let service = self.clone();
        let worker = tokio::task::spawn_blocking(move || {
            let _guard = guard;
            let result =
                service.perform_runtime_action(host, context, name, fingerprint, action, &cancel);
            *service
                .0
                .active_action
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = None;
            result
        });
        worker.await.map_err(|e| e.to_string())?
    }
    fn perform_runtime_action(
        &self,
        host: Host,
        target: Context,
        name: String,
        fingerprint: String,
        action: RuntimeAction,
        cancel: &AtomicBool,
    ) -> Result<RuntimeResult, String> {
        let context = self.resolve(&target)?;
        let config = self.config(host, &context)?;
        let rt = self.runtime(host, &context)?;
        let snapshot = self.snapshot(&config, Some(&rt))?;
        if snapshot.fingerprint != fingerprint {
            return Err("配置已变化，请重新读取再操作。".into());
        }
        if !snapshot.entries.iter().any(|entry| entry.name == name) {
            return Err("MCP 配置已不存在。".into());
        }
        self.record(host, &context, "writing", "正在执行 MCP 检测或授权。")?;
        let outcome = (|| {
            if matches!(action, RuntimeAction::Check) && host == Host::Codex {
                let value = rt.mcp_status(&name, cancel)?;
                let row = value["data"]
                    .as_array()
                    .and_then(|rows| rows.iter().find(|r| r["name"] == name))
                    .ok_or("宿主未返回该 MCP 的状态。")?;
                let status = row["runtimeStatus"].as_str().unwrap_or("unknown");
                let label = match status {
                    "connected" => "已连接",
                    "authenticationRequired" => "需要授权",
                    "failed" => "连接失败",
                    "disabled" => "已禁用",
                    "cancelled" => "已取消",
                    "starting" => "正在连接",
                    "notStarted" => "尚未启动",
                    _ => "连接状态未知",
                };
                return Ok((
                    status.into(),
                    format!(
                        "{label}，认证状态 {}，工具数 {}。",
                        row["authStatus"].as_str().unwrap_or("未知"),
                        row["tools"].as_object().map_or(0, |o| o.len())
                    ),
                ));
            }
            if host == Host::Claude {
                let expected = snapshot
                    .entries
                    .iter()
                    .rev()
                    .find(|e| e.name == name)
                    .ok_or("MCP 配置已不存在。")?;
                let (_, output) = rt.run_mcp(
                    &["mcp".into(), "get".into(), "--".into(), name.clone()],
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
                    return Ok(claude_status(&output));
                }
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
            let mut profile_file = None;
            if host == Host::Codex {
                let native = rt.rpc("config/read", json!({"cwd":rt.cwd,"includeLayers":true}))?;
                let definition = &native["config"]["mcp_servers"][&name];
                if !definition.is_object() {
                    return Err("此配置未被宿主加载，请核对项目的信任状态。".into());
                }
                if definition.get("url").is_none() {
                    return Err("此 stdio 服务不支持 OAuth 登录或退出授权。".into());
                }
                let mut profile = json!({"mcp_servers":{name.clone():definition}});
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
                    .map_err(|_| "无法构造宿主授权上下文。")?;
                fs::create_dir_all(&rt.root).map_err(|e| e.to_string())?;
                let mut file = tempfile::Builder::new()
                    .prefix("skills-box-mcp-")
                    .suffix(".config.toml")
                    .tempfile_in(&rt.root)
                    .map_err(|e| e.to_string())?;
                use std::io::Write;
                file.write_all(bytes.as_bytes())
                    .map_err(|e| e.to_string())?;
                let filename = file
                    .path()
                    .file_name()
                    .and_then(|s| s.to_str())
                    .ok_or("临时授权上下文无效。")?;
                args.extend([
                    "-p".into(),
                    filename.trim_end_matches(".config.toml").into(),
                ]);
                profile_file = Some(file);
            }
            args.extend(["mcp".into(), verb.into(), "--".into(), name.clone()]);
            let (success, _) = rt.run_mcp(&args, cancel)?;
            drop(profile_file);
            Ok((
                if success { "completed" } else { "failed" }.into(),
                if success {
                    "宿主授权操作已完成。"
                } else {
                    "授权未完成，宿主可能需要交互、项目批准或不同的授权方式。请在宿主核对后重试。"
                }
                .into(),
            ))
        })();
        let (status, message) = outcome.unwrap_or_else(|error: String| {
            (
                if cancel.load(Ordering::Relaxed) {
                    "cancelled"
                } else {
                    "failed"
                }
                .into(),
                error,
            )
        });
        self.record(host, &context, "finished", &message)?;
        Ok(RuntimeResult {
            name,
            status,
            message,
            checked_at: crate::time::now_ms(),
            fingerprint,
        })
    }
}

fn claude_status(output: &str) -> (String, String) {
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

pub fn config_root(host: Host, paths: &AppPaths) -> Result<PathBuf, String> {
    let (key, default) = if host == Host::Codex {
        ("CODEX_HOME", ".codex")
    } else {
        ("CLAUDE_CONFIG_DIR", ".claude")
    };
    let root = std::env::var_os(key)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| paths.home().join(default));
    if !root.is_absolute() {
        return Err(format!("{key} 必须是绝对路径。"));
    }
    match fs::canonicalize(&root) {
        Ok(path) => Ok(path),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(root),
        Err(e) => Err(format!("无法访问配置目录：{e}")),
    }
}

#[tauri::command]
pub async fn read_mcp(
    state: tauri::State<'_, crate::AppState>,
    host: Host,
    context: Context,
) -> Result<Page, String> {
    state.independent_mcp.read(host, context).await
}
#[tauri::command]
pub async fn prepare_mcp(
    state: tauri::State<'_, crate::AppState>,
    request: Request,
) -> Result<Preview, String> {
    state.independent_mcp.prepare(request).await
}
#[tauri::command]
pub async fn execute_mcp(
    state: tauri::State<'_, crate::AppState>,
    token: String,
) -> Result<Outcome, String> {
    state.independent_mcp.execute(token).await
}
#[tauri::command]
pub fn parse_mcp_import(host: Host, text: String) -> Result<Vec<(String, Value)>, String> {
    parse_import(host, &text)
}
#[tauri::command]
pub async fn run_mcp_action(
    state: tauri::State<'_, crate::AppState>,
    host: Host,
    context: Context,
    name: String,
    fingerprint: String,
    action: RuntimeAction,
) -> Result<RuntimeResult, String> {
    state
        .independent_mcp
        .runtime_action(host, context, name, fingerprint, action)
        .await
}

#[tauri::command]
pub fn cancel_mcp_action(
    state: tauri::State<'_, crate::AppState>,
    host: Host,
    context: Context,
) -> Result<(), String> {
    state.independent_mcp.cancel_action(host, &context)
}
