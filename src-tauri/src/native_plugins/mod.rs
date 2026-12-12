//! Native Plugin boundary. Installation truth belongs to the host. Stored
//! records describe only operations and never replace the native inventory.
mod contracts;
mod hosts;
mod inventory;
mod model;
mod operations;
pub(crate) mod transport;
use crate::{paths::AppPaths, projects::ProjectRegistry, tasks::TaskManager};
use crate::tr;
use hosts::Observation;
pub use model::*;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs,
    sync::{Arc, Mutex},
};
use transport::Runtime;

#[derive(Clone)]
pub struct Service(Arc<Inner>);
struct Inner {
    paths: AppPaths,
    tasks: TaskManager,
    projects: Arc<ProjectRegistry>,
    previews: Mutex<HashMap<String, (Preview, u64)>>,
    contracts: Mutex<HashMap<String, contracts::Contract>>,
    #[cfg(test)]
    runtime: Mutex<Option<Runtime>>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OperationRecord {
    pub phase: String,
    pub preview: Preview,
    pub outcome: Option<Outcome>,
    pub message: Option<String>,
}
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PageState {
    pub snapshot: Option<Snapshot>,
    pub error: Option<String>,
    pub operation: Option<OperationRecord>,
}
impl Service {
    pub fn new(paths: AppPaths, tasks: TaskManager, projects: Arc<ProjectRegistry>) -> Self {
        Self(Arc::new(Inner {
            paths,
            tasks,
            projects,
            previews: Mutex::new(HashMap::new()),
            contracts: Mutex::new(HashMap::new()),
            #[cfg(test)]
            runtime: Mutex::new(None),
        }))
    }
    fn runtime(&self, host: Host) -> Result<Runtime, String> {
        #[cfg(test)]
        if let Some(rt) = self.0.runtime.lock().unwrap().clone() {
            return Ok(rt);
        }
        Runtime::discover(host, &self.0.paths)
    }
    fn resolve(&self, target: &Context) -> Result<ResolvedContext, String> {
        if target.scope.is_global() {
            if target.layer != Layer::User {
                return Err(tr!("native.page.global_user_only").into());
            }
            return Ok(ResolvedContext::default());
        }
        if target.layer == Layer::User {
            return Err(tr!("native.page.project_layer_required").into());
        }
        let entry = self
            .0
            .projects
            .lookup_available(target.scope.project_id().unwrap())
            .map_err(|e| e.message)?;
        Ok(ResolvedContext {
            target: target.clone(),
            project_root: Some(entry.project.root.to_string_lossy().into()),
            project_name: Some(entry.project.display_name),
            revision: Some(entry.project.check_revision),
        })
    }
    fn scoped_runtime(&self, host: Host, context: &ResolvedContext) -> Result<Runtime, String> {
        host.check_context(context)?;
        let mut rt = self.runtime(host)?;
        if let Some(root) = &context.project_root {
            rt.cwd = root.into();
        }
        Ok(rt)
    }
    fn observe_context(
        &self,
        rt: &Runtime,
        context: ResolvedContext,
    ) -> Result<Observation, String> {
        let version = rt.version()?;
        let key = contracts::context_key(
            rt,
            &version,
            context.target.layer,
            context.project_root.as_deref(),
        );
        let contract = self
            .0
            .contracts
            .lock()
            .map_err(|_| tr!("native.page.compat_state_unavailable"))?
            .get(&key)
            .cloned()
            .unwrap_or_else(|| rt.host.defaults());
        let projects = self.0.projects.list();
        let roots = projects
            .projects
            .iter()
            .map(|p| p.project.root.clone())
            .collect::<Vec<_>>();
        let mut observation = rt
            .host
            .observe(rt, contract.capabilities, &roots, context)?;
        if observation.snapshot.version != version {
            return Err(tr!("native.page.cli_changed").into());
        }
        observation.snapshot.source_kinds = contract.sources;
        if !projects.warnings.is_empty() {
            for m in &mut observation.snapshot.markets {
                m.remove_blocked_reason = Some(tr!("native.page.project_registry_incomplete").into());
            }
        }
        Ok(observation)
    }
    fn record_path(&self, host: Host) -> std::path::PathBuf {
        self.0
            .paths
            .runtime_dir()
            .join(format!("native-plugin-{}.json", host.command()))
    }
    fn write_record(&self, record: &OperationRecord) -> Result<(), String> {
        crate::fsutil::write_atomic(
            &self.record_path(record.preview.request.host),
            &serde_json::to_vec_pretty(record).map_err(|e| e.to_string())?,
        )
        .map_err(|e| tr!("native.page.record_save_failed", error = e))
    }
    fn record(&self, host: Host) -> Result<Option<OperationRecord>, String> {
        match fs::read(self.record_path(host)) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map(Some)
                .map_err(|_| tr!("native.page.record_unreadable").into()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }
    pub async fn read(&self, host: Host) -> Result<PageState, String> {
        self.read_at(host, Context::default()).await
    }
    pub async fn read_at(&self, host: Host, target: Context) -> Result<PageState, String> {
        let service = self.clone();
        tokio::task::spawn_blocking(move||{
            let mut operation=service.record(host)?;
            let active=service.0.tasks.active_mutation().is_some_and(|m|m.kind==crate::interrupted::MutationKind::NativePlugin);
            if let Some(r)=&mut operation {if matches!(r.phase.as_str(),"writing"|"verifying")&&!active{r.phase="interrupted".into();r.message=Some(tr!("native.page.interrupted_message").into());service.write_record(r)?;}}
            if active{return Ok(PageState{snapshot:None,error:Some(tr!("native.page.native_running").into()),operation});}
            match service.resolve(&target).and_then(|context|service.scoped_runtime(host,&context).and_then(|rt|service.observe_context(&rt,context))) {
                Ok(obs)=>Ok(PageState{snapshot:Some(obs.snapshot),error:None,operation}),
                Err(e)=>Ok(PageState{snapshot:None,error:Some(e),operation}),
            }
        }).await.map_err(|e|e.to_string())?
    }
    pub async fn prepare(&self, request: Request) -> Result<Preview, String> {
        let service = self.clone();
        tokio::task::spawn_blocking(move || {
            let context = service.resolve(&request.context)?;
            let rt = service.scoped_runtime(request.host, &context)?;
            let obs = service.observe_context(&rt, context.clone())?;
            let prepared = obs.prepare(&request)?;
            let token = uuid::Uuid::new_v4().to_string();
            let command = std::iter::once(rt.executable.to_string_lossy().into_owned())
                .chain(prepared.arguments)
                .map(|a| shell_display(&a))
                .collect::<Vec<_>>()
                .join(" ");
            let preview = Preview {
                token: token.clone(),
                request,
                context,
                config_root: obs.snapshot.config_root,
                version: obs.snapshot.version,
                command,
                consequences: prepared.consequences,
                affected_plugins: prepared.affected_plugins,
                fingerprint: prepared.fingerprint,
            };
            let mut previews = service.0.previews.lock().map_err(|_| tr!("native.page.confirm_state_unavailable"))?;
            previews.retain(|_, (_, time)| crate::time::now_ms().saturating_sub(*time) < 600_000);
            if previews.len() >= 16 {
                previews.clear();
            }
            previews.insert(token, (preview.clone(), crate::time::now_ms()));
            Ok(preview)
        })
        .await
        .map_err(|e| e.to_string())?
    }
    pub async fn execute(&self, token: String) -> Result<Outcome, String> {
        let (preview, created) = self
            .0
            .previews
            .lock()
            .map_err(|_| tr!("native.page.confirm_state_unavailable"))?
            .remove(&token)
            .ok_or(tr!("native.page.confirm_expired"))?;
        if crate::time::now_ms().saturating_sub(created) > 600_000 {
            return Err(tr!("native.page.confirm_stale").into());
        }
        // Acquire and register before spawning, move ownership into the worker.
        // Dropping the IPC future cannot release the write slot or kill a child.
        let guard = self
            .0
            .tasks
            .begin_native_plugin(format!(
                "{} · {} · {}",
                preview.request.host.command(),
                preview.request.action.label(),
                if preview.request.action == Action::AddMarket {
                    &preview.request.source
                } else {
                    &preview.request.target
                }
            ))
            .map_err(|e| e.message)?;
        let service = self.clone();
        tokio::task::spawn_blocking(move || {
            let _guard = guard;
            let context = service.resolve(&preview.request.context)?;
            if context != preview.context { return Err(tr!("native.page.target_changed").into()); }
            let rt = service.scoped_runtime(preview.request.host, &context)?;
            let before = service.observe_context(&rt, context.clone())?;
            let prepared = before.prepare(&preview.request)?;
            if prepared.fingerprint != preview.fingerprint
            {
                return Ok(Outcome {
                    status: "conflict".into(),
                    message:
                        tr!("native.page.state_changed")
                            .into(),
                    executed: false,
                    command_succeeded: None,
                    verification: "changed".into(),
                    snapshot: Some(before.snapshot),
                    preview,
                });
            }
            let mut record = OperationRecord {
                phase: "writing".into(),
                preview: preview.clone(),
                outcome: None,
                message: None,
            };
            service.write_record(&record)?;
            let output = before.execute(&rt, &preview.request);
            record.phase = "verifying".into();
            let record_error = service.write_record(&record).err();
            let mut after = service.observe_context(&rt, context.clone());
            let contract_changed = output.as_ref().is_ok_and(|out| {
                out.success
                    && (!out.response_accepted
                        || after.as_ref().is_ok_and(|next| {
                            next.snapshot.capabilities.iter().any(|c| {
                                c.action == preview.request.action && c.blocked_reason.is_none()
                            }) && !before.verify(&preview.request, next, out)
                        }))
            });
            if contract_changed {
                let reason = if preview.request.context.layer != Layer::User {
                    tr!("native.page.outcome_layer_unexpected")
                } else if matches!(preview.request.action, Action::SyncMarket | Action::RemoveMarket) {
                    tr!("native.page.outcome_action_unexpected")
                } else {
                    tr!("native.page.outcome_check_compat")
                }.to_string();
                if let Ok(mut cache) = service.0.contracts.lock() {
                    let key = contracts::context_key(
                        &rt,
                        &before.snapshot.version,
                        preview.request.context.layer,
                        context.project_root.as_deref(),
                    );
                    let contract = cache
                        .entry(key)
                        .or_insert_with(|| rt.host.defaults());
                    if let Some(c) = contract
                        .capabilities
                        .iter_mut()
                        .find(|c| c.action == preview.request.action)
                    {
                        c.blocked_reason = Some(reason.clone());
                    }
                }
                if let Ok(next) = &mut after {
                    if let Some(c) = next
                        .snapshot
                        .capabilities
                        .iter_mut()
                        .find(|c| c.action == preview.request.action)
                    {
                        c.blocked_reason = Some(reason);
                    }
                }
            }
            let mut outcome = operations::outcome(preview, &before, after, output);
            if let Some(e) = record_error {
                outcome.message.push(' ');
                outcome.message.push_str(&tr!("native.page.record_update_failed", error = e));
            }
            record.phase = "finished".into();
            record.outcome = Some(outcome.clone());
            if let Err(e) = service.write_record(&record) {
                outcome.message.push_str(&format!(" {e}"));
            }
            Ok(outcome)
        })
        .await
        .map_err(|e| tr!("native.page.worker_failed", error = e))?
    }
    pub async fn components_at(&self, host: Host, target: Context) -> Result<Vec<serde_json::Value>, String> {
        let service = self.clone();
        tokio::task::spawn_blocking(move || {
            let context = service.resolve(&target)?;
            let rt = service.scoped_runtime(host, &context)?;
            let observation = service.observe_context(&rt, context)?;
            Ok(observation.snapshot.plugins.iter().filter(|p| p.installation_state != "absent").map(|p| {
                let details = inventory::component_details(p);
                serde_json::json!({"pluginId":p.id,"name":p.name,"components":details.components,"messages":details.messages,"enabled":p.effective_enabled,"installations":p.installations})
            }).collect())
        }).await.map_err(|e| e.to_string())?
    }
    pub async fn details_at(
        &self,
        host: Host,
        id: String,
        target: Context,
    ) -> Result<Details, String> {
        let service = self.clone();
        tokio::task::spawn_blocking(move || {
            let context = service.resolve(&target)?;
            let rt = service.scoped_runtime(host, &context)?;
            let obs = service.observe_context(&rt, context)?;
            let p = obs
                .snapshot
                .plugins
                .iter()
                .find(|p| p.id == id)
                .ok_or(tr!("native.page.plugin_missing"))?;
            Ok(inventory::details(p))
        })
        .await
        .map_err(|e| e.to_string())?
    }
    pub async fn verify(&self, host: Host) -> Result<PageState, String> {
        let service = self.clone();
        let guard = self
            .0
            .tasks
            .begin_native_plugin(tr!("native.page.contract_context", command = host.command()))
            .map_err(|e| e.message)?;
        tokio::task::spawn_blocking(move || {
            let _guard = guard;
            let rt = service.runtime(host)?;
            let version = rt.version()?;
            let key = contracts::key(&rt, &version);
            let tested = contracts::verify(&rt)?;
            let mut cache = service.0.contracts.lock().map_err(|_| tr!("native.page.compat_state_unavailable"))?;
            cache
                .entry(key)
                .or_insert_with(|| host.defaults())
                .apply_probe(&tested);
            Ok::<(), String>(())
        })
        .await
        .map_err(|e| e.to_string())??;
        self.read(host).await
    }
}
fn shell_display(s: &str) -> String {
    if s.chars()
        .all(|c| c.is_ascii_alphanumeric() || "/-_@.:".contains(c))
    {
        s.into()
    } else {
        format!("'{}'", s.replace('\'', "'\\''"))
    }
}

#[tauri::command]
pub async fn read_native_plugins(
    state: tauri::State<'_, crate::AppState>,
    host: Host,
    context: Option<Context>,
) -> Result<PageState, String> {
    state
        .native_plugins
        .read_at(host, context.unwrap_or_default())
        .await
}
#[tauri::command]
pub async fn prepare_native_plugin(
    state: tauri::State<'_, crate::AppState>,
    request: Request,
) -> Result<Preview, String> {
    state.native_plugins.prepare(request).await
}
#[tauri::command]
pub async fn execute_native_plugin(
    state: tauri::State<'_, crate::AppState>,
    token: String,
) -> Result<Outcome, String> {
    state.native_plugins.execute(token).await
}
#[tauri::command]
pub async fn native_plugin_details(
    state: tauri::State<'_, crate::AppState>,
    host: Host,
    id: String,
    context: Option<Context>,
) -> Result<Details, String> {
    state
        .native_plugins
        .details_at(host, id, context.unwrap_or_default())
        .await
}
#[tauri::command]
pub async fn verify_native_plugin_host(
    state: tauri::State<'_, crate::AppState>,
    host: Host,
) -> Result<PageState, String> {
    state.native_plugins.verify(host).await
}

#[tauri::command]
pub async fn native_plugin_components(state: tauri::State<'_, crate::AppState>, host: Host, context: Context) -> Result<Vec<serde_json::Value>, String> {
    state.native_plugins.components_at(host, context).await
}
