use std::collections::HashSet;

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
    let detected_ids: HashSet<&str> = detected.iter().map(|d| d.id.as_str()).collect();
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
            let native_host = crate::native_plugins::Host::from_agent_id(&a.id);
            let mut attachment_ids = vec![a.id.clone()];
            if a.id == "codex" {
                attachment_ids.push("codex-legacy".into());
            }
            let in_detected = attachment_ids
                .iter()
                .any(|id| detected_ids.contains(id.as_str()));
            let has_config = || {
                native_host.is_some_and(|h| h.resolve_config_root(paths).is_ok_and(|p| p.exists()))
                    || (a.id == "claude-code" && paths.home().join(".claude.json").exists())
            };
            let configured_project = || {
                projects.iter().filter(|p| p.available).any(|p| {
                    // The canonical store is shared by many tools and cannot
                    // establish that any particular Agent is configured.
                    (!a.skills_dir.is_empty()
                        && a.skills_dir != ".agents/skills"
                        && p.project.root.join(&a.skills_dir).is_dir())
                        || native_host
                            .is_some_and(|h| p.project.root.join(h.project_mcp_relpath()).exists())
                })
            };
            let has_cli = || {
                native_host.is_some_and(|host| {
                    crate::native_plugins::transport::Runtime::discover(host, paths).is_ok()
                })
            };
            AgentView {
                detected: in_detected || has_config() || configured_project() || has_cli(),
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn shared_project_skills_do_not_detect_unconfigured_agents() {
        let fixture = tempfile::tempdir().unwrap();
        let paths = AppPaths::new(fixture.path().join("home"), fixture.path().join("app"));
        let project = fixture.path().join("project");
        fs::create_dir_all(project.join(".agents/skills")).unwrap();
        crate::projects::ProjectRegistry::new(paths.clone())
            .add(project.to_str().unwrap())
            .unwrap();

        let views = list(&paths);
        for id in ["antigravity", "cline", "deepagents", "dexto", "firebender", "fx"] {
            assert!(
                !views.iter().find(|agent| agent.id == id).unwrap().detected,
                "shared project skills must not detect {id}"
            );
        }
    }

    #[test]
    fn agent_specific_configuration_still_detects_agents_with_shared_skills() {
        let fixture = tempfile::tempdir().unwrap();
        let paths = AppPaths::new(fixture.path().join("home"), fixture.path().join("app"));
        let project = fixture.path().join("project");
        fs::create_dir_all(paths.home().join(".cline")).unwrap();
        fs::create_dir_all(project.join(".agents/skills")).unwrap();
        fs::create_dir_all(project.join(".qoder/skills")).unwrap();
        crate::projects::ProjectRegistry::new(paths.clone())
            .add(project.to_str().unwrap())
            .unwrap();

        let views = list(&paths);
        for id in ["cline", "qoder"] {
            assert!(
                views.iter().find(|agent| agent.id == id).unwrap().detected,
                "Agent-specific configuration must detect {id}"
            );
        }
    }
}
