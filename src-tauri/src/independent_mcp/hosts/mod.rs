//! Complete host observations and confirmed operations. Callers own Scope,
//! permits, preview lifetime and operation records; native evidence stays here.
mod claude;
mod codex;
mod external;

use super::{Change, Configuration, Host, Outcome, Plan, RuntimeAction, Snapshot, redact};
use crate::{native_plugins::ResolvedContext, paths::AppPaths};
use external::Native;
pub use external::config_root;
pub(super) use external::{External, HostRuntime};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, atomic::AtomicBool},
};

pub(super) struct Hosts {
    paths: AppPaths,
    external: Arc<dyn External>,
}

pub(super) struct Target<'a> {
    hosts: &'a Hosts,
    context: &'a ResolvedContext,
    config: Configuration,
}

pub(super) struct Observation {
    pub snapshot: Snapshot,
    pub cli_available: bool,
    pub cli_error: Option<String>,
}

pub(super) struct ConfirmedPlan {
    host: Host,
    context: ResolvedContext,
    user_file: PathBuf,
    plan: Plan,
    observed_fingerprint: String,
}
impl ConfirmedPlan {
    pub fn host(&self) -> Host {
        self.host
    }
    pub fn context(&self) -> &ResolvedContext {
        &self.context
    }
}

pub(super) struct PlanPreview {
    pub changes: Vec<Value>,
    pub paths: Vec<String>,
    pub consequences: Vec<String>,
}

// Revalidation precedes the coordinator's writing record; actual writes follow it.
pub(super) struct ReadyWrite<'a> {
    target: &'a Target<'a>,
    plan: &'a ConfirmedPlan,
}

pub(super) struct ReadyAction {
    host: Host,
    runtime: Box<dyn HostRuntime>,
    snapshot: Snapshot,
    name: String,
    action: RuntimeAction,
}

impl Hosts {
    pub fn new(paths: AppPaths) -> Self {
        Self {
            paths,
            external: Arc::new(Native),
        }
    }

    #[cfg(test)]
    pub fn with_external(paths: AppPaths, external: Arc<dyn External>) -> Self {
        Self { paths, external }
    }

    pub fn target<'a>(
        &'a self,
        host: Host,
        context: &'a ResolvedContext,
    ) -> Result<Target<'a>, String> {
        let root = self.external.config_root(host, &self.paths)?;
        let user_file = if host == Host::Codex {
            root.join("config.toml")
        } else if self.external.claude_config_overridden() {
            root.join(".claude.json")
        } else {
            self.paths.home().join(".claude.json")
        };
        Ok(Target {
            hosts: self,
            context,
            config: Configuration::new(
                host,
                user_file,
                context.project_root.as_ref().map(PathBuf::from),
            ),
        })
    }
}

impl Target<'_> {
    fn runtime(&self) -> Result<Box<dyn HostRuntime>, String> {
        self.hosts.external.discover(
            self.config.host,
            &self.hosts.paths,
            self.config.project_root.as_deref(),
        )
    }

    fn snapshot(&self, runtime: Option<&dyn HostRuntime>) -> Result<Snapshot, String> {
        let mut snapshot = self.config.read()?;
        let mut revision = Sha256::new();
        revision.update(snapshot.fingerprint.as_bytes());
        match self.config.host {
            Host::Codex => codex::observe(&mut snapshot, &mut revision, runtime)?,
            Host::Claude => claude::observe(
                &self.config,
                &mut snapshot,
                &mut revision,
                &self.hosts.paths,
                self.hosts.external.as_ref(),
            )?,
        }
        snapshot.fingerprint = format!("{:x}", revision.finalize());
        Ok(snapshot)
    }

    pub fn read(&self) -> Result<Observation, String> {
        let runtime = self.runtime();
        let snapshot = self.snapshot(runtime.as_deref().ok())?;
        Ok(Observation {
            snapshot,
            cli_available: runtime.is_ok(),
            cli_error: runtime.err(),
        })
    }

    pub fn prepare(
        &self,
        changes: Vec<Change>,
        fingerprint: &str,
    ) -> Result<(ConfirmedPlan, PlanPreview), String> {
        let observed = self.read()?.snapshot;
        if self.config.host == Host::Codex {
            codex::validate_changes(&observed, &changes)?;
        }
        let plan = self.config.prepare(changes)?;
        if fingerprint != observed.fingerprint {
            return Err("配置已变化，请重新读取后再预览。".into());
        }
        let changes = plan
            .changes
            .iter()
            .map(|change| {
                let old = plan
                    .before
                    .entries
                    .iter()
                    .find(|entry| entry.name == change.name && entry.layer == change.layer)
                    .map(|entry| &entry.definition)
                    .unwrap_or(&Value::Null);
                let next = plan
                    .after
                    .entries
                    .iter()
                    .find(|entry| entry.name == change.name && entry.layer == change.layer)
                    .map(|entry| &entry.definition)
                    .unwrap_or(&Value::Null);
                json!({
                    "name": change.name,
                    "layer": change.layer,
                    "before": redact(old),
                    "after": redact(next),
                    "enabled": change.enabled,
                })
            })
            .collect();
        let mut consequences =
            vec!["写入前备份并检查外部变化，完成后核对原生配置。删除配置保留独立登录凭据。".into()];
        for change in &plan.changes {
            let inherited: Vec<_> = observed
                .entries
                .iter()
                .filter(|entry| {
                    entry.name == change.name
                        && (entry.layer != change.layer || entry.read_only_reason.is_some())
                })
                .map(|entry| format!("{} · {}", entry.layer.label(), entry.path))
                .collect();
            if change.definition.is_some() && !inherited.is_empty() {
                consequences.push(format!(
                    "{} 将写入{}。已有同名来源 {}，项目配置可能覆盖或合并这些定义，生效结果按宿主层级核对。",
                    change.name, change.layer.label(), crate::i18n::join_list(&inherited)
                ));
            }
            if change.definition.is_none() && change.enabled.is_none() {
                let remaining: Vec<_> = plan
                    .after
                    .entries
                    .iter()
                    .chain(
                        observed
                            .entries
                            .iter()
                            .filter(|entry| entry.read_only_reason.is_some()),
                    )
                    .filter(|entry| entry.name == change.name)
                    .map(|entry| format!("{} · {}", entry.layer.label(), entry.path))
                    .collect();
                let description = if remaining.is_empty() {
                    "为空".into()
                } else {
                    format!(
                        "仍有 {}，以宿主的层级和信任规则决定生效来源",
                        crate::i18n::join_list(&remaining)
                    )
                };
                consequences.push(format!(
                    "移除 {} 的{}配置后，同名来源{}。",
                    change.name,
                    change.layer.label(),
                    description
                ));
            }
            if self.config.host == Host::Claude && change.enabled.is_some() {
                consequences.push(format!(
                    "{} 的启停按项目服务名保存，作用于此项目的有效同名服务。",
                    change.name
                ));
            }
        }

        let preview = PlanPreview {
            changes,
            paths: plan
                .writes
                .iter()
                .map(|(path, _, _)| path.to_string_lossy().into())
                .collect(),
            consequences,
        };
        Ok((
            ConfirmedPlan {
                host: self.config.host,
                context: self.context.clone(),
                user_file: self.config.user_file.clone(),
                plan,
                observed_fingerprint: observed.fingerprint,
            },
            preview,
        ))
    }

    pub fn revalidate<'a>(&'a self, plan: &'a ConfirmedPlan) -> Result<ReadyWrite<'a>, String> {
        if self.context != &plan.context || self.config.user_file != plan.user_file {
            return Err("项目或配置根已变化，请重新预览。".into());
        }
        if self.read()?.snapshot.fingerprint != plan.observed_fingerprint {
            return Err("配置已变化，请重新预览。".into());
        }
        Ok(ReadyWrite { target: self, plan })
    }

    pub fn prepare_action(
        &self,
        name: &str,
        fingerprint: &str,
        action: RuntimeAction,
    ) -> Result<ReadyAction, String> {
        // Runtime discovery intentionally precedes file/fingerprint/name validation.
        let runtime = self.runtime()?;
        let snapshot = self.snapshot(Some(runtime.as_ref()))?;
        if snapshot.fingerprint != fingerprint {
            return Err("配置已变化，请重新读取再操作。".into());
        }
        if !snapshot.entries.iter().any(|entry| entry.name == name) {
            return Err("MCP 配置已不存在。".into());
        }
        Ok(ReadyAction {
            host: self.config.host,
            runtime,
            snapshot,
            name: name.into(),
            action,
        })
    }
}

impl ReadyWrite<'_> {
    pub fn execute(self, backup: &Path) -> Outcome {
        let config = &self.target.config;
        let plan = &self.plan.plan;
        let result = match config.host {
            Host::Codex => codex::apply(config, plan, backup, || self.target.runtime()),
            Host::Claude => config.apply(plan, backup),
        };
        // File readback confirms persistence, not host loading or MCP connectivity.
        let snapshot = config.read().ok();
        let mut all_matched = true;
        let items: Vec<Value> = plan
            .changes
            .iter()
            .map(|change| {
                let expected = plan
                    .after
                    .entries
                    .iter()
                    .find(|entry| entry.name == change.name && entry.layer == change.layer);
                let observed = snapshot.as_ref().and_then(|snapshot| {
                    snapshot
                        .entries
                        .iter()
                        .find(|entry| entry.name == change.name && entry.layer == change.layer)
                });
                let matched = snapshot.as_ref().is_some_and(|snapshot| {
                    if let Some(enabled) = change.enabled {
                        return snapshot.entries.iter().any(|entry| {
                            entry.name == change.name
                                && (config.host == Host::Claude || entry.layer == change.layer)
                                && entry.enabled == Some(enabled)
                        });
                    }
                    observed.map(|entry| &entry.definition)
                        == expected.map(|entry| &entry.definition)
                });
                all_matched &= matched;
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
        let (status, message) = match result {
            Ok(_) if all_matched => (
                "succeeded",
                "配置已保存并核对。现有宿主会话的重载状态请另行核对。".into(),
            ),
            Ok(_) => (
                "unconfirmed",
                "写入已返回，但重新读取未能核对全部结果，请刷新后检查。".into(),
            ),
            Err(error) => ("unconfirmed", error),
        };

        Outcome {
            status: status.into(),
            message,
            snapshot,
            items,
            backup_directory: backup.to_string_lossy().into(),
        }
    }
}

impl ReadyAction {
    pub fn run(self, cancel: &AtomicBool) -> Result<(String, String), String> {
        match self.host {
            Host::Codex => codex::run(self.runtime.as_ref(), &self.name, self.action, cancel),
            Host::Claude => claude::run(
                self.runtime.as_ref(),
                &self.snapshot,
                &self.name,
                self.action,
                cancel,
            ),
        }
    }
}
