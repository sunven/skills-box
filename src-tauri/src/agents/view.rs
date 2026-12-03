use crate::{
    agents::{catalog, extras},
    paths::AppPaths,
};
use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentView {
    pub id: String,
    pub display_name: String,
    pub attachment_ids: Vec<String>,
    pub detected: bool,
    pub native_host: Option<crate::native_plugins::Host>,
}

pub fn list(paths: &AppPaths) -> Vec<AgentView> {
    let detected = crate::inventory::detected_agent_dirs(paths);
    let projects = crate::projects::ProjectRegistry::new(paths.clone())
        .list()
        .projects;
    let mut definitions = catalog().agents.clone();
    definitions.extend(extras::load(paths).agents.iter().map(|extra| {
        let mut definition = extra.definition();
        definition.skills_dir = extra.project_skills_dir.clone().unwrap_or_default();
        definition
    }));
    definitions
        .into_iter()
        .filter(|a| !matches!(a.id.as_str(), "universal" | "codex-legacy"))
        .map(|a| {
            let native_host = match a.id.as_str() {
                "codex" => Some(crate::native_plugins::Host::Codex),
                "claude-code" => Some(crate::native_plugins::Host::Claude),
                _ => None,
            };
            let mut attachment_ids = vec![a.id.clone()];
            if a.id == "codex" {
                attachment_ids.push("codex-legacy".into());
            }
            let configured_project = projects.iter().filter(|p| p.available).any(|p| {
                (!a.skills_dir.is_empty() && p.project.root.join(&a.skills_dir).exists())
                    || (a.id == "codex" && p.project.root.join(".codex/config.toml").exists())
                    || (a.id == "claude-code" && p.project.root.join(".mcp.json").exists())
            });
            let has_cli = native_host.is_some_and(|host| {
                crate::native_plugins::transport::Runtime::discover(host, paths).is_ok()
            });
            let has_config = native_host.is_some_and(|h| {
                crate::independent_mcp::config_root(h, paths).is_ok_and(|p| p.exists())
            }) || (a.id == "claude-code"
                && paths.home().join(".claude.json").exists());
            AgentView {
                detected: has_config
                    || has_cli
                    || configured_project
                    || detected.iter().any(|d| attachment_ids.contains(&d.id)),
                id: a.id,
                display_name: a.display_name,
                attachment_ids,
                native_host,
            }
        })
        .collect()
}

#[tauri::command]
pub async fn list_agent_views(
    state: tauri::State<'_, crate::AppState>,
) -> Result<Vec<AgentView>, String> {
    let paths = state.paths.clone();
    tokio::task::spawn_blocking(move || list(&paths))
        .await
        .map_err(|e| e.to_string())
}
