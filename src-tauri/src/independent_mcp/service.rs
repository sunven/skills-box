use super::hosts::{ConfirmedPlan, Hosts};
use super::*;
use crate::tr;
use crate::{
    native_plugins::{Context, ResolvedContext},
    paths::AppPaths,
    projects::ProjectRegistry,
    tasks::TaskManager,
};
use serde_json::{Value, json};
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
    hosts: Hosts,
    now: Arc<dyn Fn() -> u64 + Send + Sync>,
    previews: Mutex<HashMap<String, Prepared>>,
    active_action: Mutex<Option<(Host, Context, Arc<AtomicBool>)>>,
}
struct Prepared {
    plan: ConfirmedPlan,
    created: u64,
}
impl Service {
    pub fn new(paths: AppPaths, projects: Arc<ProjectRegistry>, tasks: TaskManager) -> Self {
        let hosts = Hosts::new(paths.clone());
        Self::with_hosts(paths, projects, tasks, hosts, Arc::new(crate::time::now_ms))
    }
    pub(super) fn with_hosts(
        paths: AppPaths,
        projects: Arc<ProjectRegistry>,
        tasks: TaskManager,
        hosts: Hosts,
        now: Arc<dyn Fn() -> u64 + Send + Sync>,
    ) -> Self {
        Self(Arc::new(Inner {
            paths,
            projects,
            tasks,
            hosts,
            now,
            previews: Mutex::new(HashMap::new()),
            active_action: Mutex::new(None),
        }))
    }
    fn resolve(&self, context: &Context) -> Result<ResolvedContext, String> {
        if context.scope.is_global() {
            if context.layer != Layer::User {
                return Err(tr!("mcp.service.global_user_layer").into());
            }
            return Ok(ResolvedContext::default());
        }
        let entry = self
            .0
            .projects
            .lookup_available(context.scope.project_id().ok_or(tr!("mcp.service.invalid_project"))?)
            .map_err(|e| e.message)?;
        Ok(ResolvedContext {
            target: context.clone(),
            project_root: Some(entry.project.root.to_string_lossy().into()),
            project_name: Some(entry.project.display_name),
            revision: Some(entry.project.check_revision),
        })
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
            let observed = service.0.hosts.target(host, &context)?.read()?;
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
            if let Some(record) = operation.as_mut()
                && record["phase"] == "writing"
                && !service
                    .0
                    .tasks
                    .active_mutation()
                    .is_some_and(|m| record["taskId"].as_str() == Some(&m.task_id))
            {
                record["phase"] = json!("interrupted");
                record["message"] = json!(tr!("mcp.service.interrupted"));
            }
            Ok(Page {
                host,
                context,
                snapshot: observed.snapshot,
                cli_available: observed.cli_available,
                cli_error: observed.cli_error,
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
            let target = service.0.hosts.target(request.host, &context)?;
            if !context.target.scope.is_global()
                && request
                    .changes
                    .iter()
                    .any(|change| change.layer == Layer::User)
            {
                return Err(tr!("mcp.service.switch_global").into());
            }
            let (plan, details) = target.prepare(request.changes, &request.fingerprint)?;
            let token = uuid::Uuid::new_v4().to_string();
            let preview = Preview {
                token: token.clone(),
                context: context.clone(),
                changes: details.changes,
                paths: details.paths,
                consequences: details.consequences,
            };
            let mut previews = service.0.previews.lock().map_err(|_| tr!("mcp.service.preview_state_unavailable"))?;
            previews
                .retain(|_, prepared| (service.0.now)().saturating_sub(prepared.created) < 600_000);
            if previews.len() >= 16 {
                previews.clear();
            }
            previews.insert(
                token,
                Prepared {
                    plan,
                    created: (service.0.now)(),
                },
            );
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
            .map_err(|_| tr!("mcp.service.preview_state_unavailable"))?
            .remove(&token)
            .ok_or(tr!("mcp.service.preview_invalid"))?;
        if (self.0.now)().saturating_sub(prepared.created) > 600_000 {
            return Err(tr!("mcp.service.preview_expired").into());
        }
        let guard = self
            .0
            .tasks
            .begin_mcp(
                prepared.plan.context().target.scope.clone(),
                tr!("mcp.service.preview_context", host = prepared.plan.host().command()),
            )
            .map_err(|e| e.message)?;
        let service = self.clone();
        tokio::task::spawn_blocking(move || {
            let _guard = guard;
            let host = prepared.plan.host();
            let current = service.resolve(&prepared.plan.context().target)?;
            let target = service.0.hosts.target(host, &current)?;
            let ready = target.revalidate(&prepared.plan)?;
            service.record(host, &current, "writing", &tr!("mcp.service.writing"))?;
            let backup = service.0.paths.app_data().join("mcp-backups").join(&token);
            let mut outcome = ready.execute(&backup);
            if let Err(error) = service.record(host, &current, "finished", &outcome.message) {
                {
                outcome.message.push(' ');
                outcome
                    .message
                    .push_str(&tr!("mcp.service.record_save_failed", error = error));
            }
            }
            Ok(outcome)
        })
        .await
        .map_err(|error| error.to_string())?
    }
    pub fn cancel_action(&self, host: Host, context: &Context) -> Result<(), String> {
        let active = self
            .0
            .active_action
            .lock()
            .map_err(|_| tr!("mcp.service.operation_state_unavailable"))?;
        let Some((active_host, active_context, cancel)) = active.as_ref() else {
            return Ok(());
        };
        if *active_host != host || active_context != context {
            return Err(tr!("mcp.service.operation_owned").into());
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
            .map_err(|_| tr!("mcp.service.operation_state_unavailable"))? = Some((host, context.clone(), cancel.clone()));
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
        let target = self.0.hosts.target(host, &context)?;
        let ready = target.prepare_action(&name, &fingerprint, action)?;
        self.record(host, &context, "writing", &tr!("mcp.service.running"))?;
        let outcome = ready.run(cancel);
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
            checked_at: (self.0.now)(),
            fingerprint,
        })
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
