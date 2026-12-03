//! Update confirmation owns preview targets and temporary resources. TaskManager
//! supplies a permit-held layout to bind(), and reports registration success.
use super::{ExecutionPlan, Origin, UpdateItem, UpdatePlan, plan_updates};
use crate::{
    cli::{
        CliRuntimeProvider,
        preview::{CliCommandPreview, CommandPlan},
    },
    error::AppError,
    marketplace::{
        Coordinate,
        clawhub::{InstallTarget, StagedPackage},
        provider,
        records::{Installation, Records},
        runtime,
    },
    paths::AppPaths,
    process::ProcessExecutor,
    scope::ScopeId,
    scope_layout::ScopeLayout,
    tasks::marketplace::{Plan, StagingDirectory},
};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

/// Only remote observations and package staging vary between adapters. Local
/// planning, confirmation, cache policy and ownership are shared by both.
#[async_trait::async_trait]
trait Sources: Send + Sync {
    fn now_ms(&self) -> u64 {
        crate::time::now_ms()
    }
    async fn skillhub_runtime(&self) -> Result<runtime::Runtime, AppError>;
    async fn skillhub_detail(&self, coordinate: &Coordinate) -> Result<provider::Detail, AppError>;
    async fn skillhub_release(
        &self,
        coordinate: &Coordinate,
        version: &str,
    ) -> Result<String, AppError>;
    async fn clawhub_plan(
        &self,
        paths: &AppPaths,
        layout: &ScopeLayout,
        item: &UpdateItem,
        record: &Installation,
    ) -> Result<crate::tasks::marketplace::clawhub::Plan, AppError>;
    async fn clawhub_target(&self, coordinate: &Coordinate) -> Result<InstallTarget, AppError>;
    async fn stage_clawhub(
        &self,
        coordinate: &Coordinate,
        target: &InstallTarget,
    ) -> Result<StagedPackage, AppError>;
}

struct LiveSources {
    paths: AppPaths,
    executor: Arc<dyn ProcessExecutor>,
}

#[async_trait::async_trait]
impl Sources for LiveSources {
    async fn skillhub_runtime(&self) -> Result<runtime::Runtime, AppError> {
        let (status, runtime) = runtime::detect(&self.paths, self.executor.as_ref()).await;
        runtime.ok_or_else(|| {
            status
                .error
                .unwrap_or_else(|| AppError::marketplace_cli_unavailable("CLI 不可用"))
        })
    }
    async fn skillhub_detail(&self, coordinate: &Coordinate) -> Result<provider::Detail, AppError> {
        provider::detail(coordinate).await
    }
    async fn skillhub_release(
        &self,
        coordinate: &Coordinate,
        version: &str,
    ) -> Result<String, AppError> {
        provider::release_markdown(coordinate, version).await
    }
    async fn clawhub_plan(
        &self,
        paths: &AppPaths,
        layout: &ScopeLayout,
        item: &UpdateItem,
        record: &Installation,
    ) -> Result<crate::tasks::marketplace::clawhub::Plan, AppError> {
        crate::tasks::marketplace::clawhub::prepare_update_plan(
            paths,
            layout,
            &item.name,
            record,
            item.targets.clone(),
        )
        .await
    }
    async fn clawhub_target(&self, coordinate: &Coordinate) -> Result<InstallTarget, AppError> {
        crate::marketplace::clawhub::resolve_install_target(coordinate).await
    }
    async fn stage_clawhub(
        &self,
        coordinate: &Coordinate,
        target: &InstallTarget,
    ) -> Result<StagedPackage, AppError> {
        crate::tasks::marketplace::clawhub::stage_target(coordinate, target).await
    }
}

pub(crate) struct Updates {
    paths: AppPaths,
    runtime: Arc<dyn CliRuntimeProvider>,
    sources: Arc<dyn Sources>,
    previews: Mutex<HashMap<String, (ScopeId, UpdatePlan)>>,
}

impl Updates {
    pub(crate) fn new(
        paths: AppPaths,
        runtime: Arc<dyn CliRuntimeProvider>,
        executor: Arc<dyn ProcessExecutor>,
    ) -> Self {
        Self {
            sources: Arc::new(LiveSources {
                paths: paths.clone(),
                executor,
            }),
            paths,
            runtime,
            previews: Mutex::new(HashMap::new()),
        }
    }

    /// Network preparation precedes acquiring the write slot. Dropping this
    /// future or its result drops only its own resources; cached plans survive.
    pub(crate) async fn prepare_start(
        &self,
        skills: &[String],
        preview_id: &Option<String>,
    ) -> Result<PreparedUpdate, AppError> {
        let names = crate::tasks::install::validate_skill_names(skills)?;
        let pinned = self.pinned_updates(preview_id);
        self.validate_pinned_updates(&pinned).await?;
        let mut prepared = PreparedUpdate {
            names,
            pinned,
            staged: HashMap::new(),
            failed: HashMap::new(),
        };
        if let Some((_, preview)) = &prepared.pinned {
            for item in &preview.items {
                if let Some(plan) = item.clawhub() {
                    let stage = async {
                        let current = self
                            .sources
                            .clawhub_target(&plan.publication.coordinate)
                            .await?;
                        if current != plan.target() {
                            return Err(AppError::cli_command_changed());
                        }
                        self.sources
                            .stage_clawhub(&plan.publication.coordinate, &current)
                            .await
                    }
                    .await;
                    match stage {
                        Ok(staged) => {
                            prepared.staged.insert(item.name.clone(), Arc::new(staged));
                        }
                        Err(error) if prepared.names.len() == 1 => return Err(error),
                        Err(error) => {
                            prepared.failed.insert(item.name.clone(), error);
                        }
                    }
                }
            }
        }
        Ok(prepared)
    }

    /// Consume confirmation only after successful registration, even if the
    /// registered session subsequently fails or is cancelled.
    pub(crate) fn registered<T>(
        &self,
        preview_id: Option<&str>,
        result: Result<T, AppError>,
    ) -> Result<T, AppError> {
        if result.is_ok()
            && let Some(id) = preview_id
        {
            self.previews
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(id);
        }
        result
    }

    async fn prepare_marketplace_updates(
        &self,
        layout: &crate::scope_layout::ScopeLayout,
        plan: &mut UpdatePlan,
    ) -> Result<(), AppError> {
        if !plan.items.iter().any(|i| !i.is_git()) {
            return Ok(());
        }
        let single = plan.total() == 1;
        let needs_skillhub = plan.items.iter().any(|item| {
            item.marketplace_record().is_some_and(|record| {
                record.coordinate.source == crate::marketplace::MarketplaceSource::Skillhub
            })
        });
        let (runtime, cli_error) = if needs_skillhub {
            match self.sources.skillhub_runtime().await {
                Ok(runtime) => (Some(runtime), None),
                Err(error) => (None, Some(error)),
            }
        } else {
            (None, None)
        };
        for mut item in std::mem::take(&mut plan.items) {
            let Some(record) = item.marketplace_record().cloned() else {
                plan.items.push(item);
                continue;
            };
            let prepared = self
                .prepare_marketplace_update_item(&mut item, &record, layout, &runtime, &cli_error)
                .await;
            match prepared {
                Ok(()) => plan.items.push(item),
                Err(error) if single => return Err(error),
                Err(error) => plan.skipped.push(crate::tasks::update::UpdateSkip {
                    name: item.name,
                    error,
                }),
            }
        }
        Ok(())
    }

    async fn prepare_marketplace_update_item(
        &self,
        item: &mut crate::tasks::update::UpdateItem,
        record: &crate::marketplace::records::Installation,
        layout: &crate::scope_layout::ScopeLayout,
        runtime: &Option<runtime::Runtime>,
        cli_error: &Option<AppError>,
    ) -> Result<(), AppError> {
        match record.coordinate.source {
            crate::marketplace::MarketplaceSource::Skillhub => {
                let runtime = runtime.clone().ok_or_else(|| {
                    cli_error
                        .clone()
                        .unwrap_or_else(|| AppError::marketplace_cli_unavailable("CLI 不可用"))
                })?;
                let detail = self.sources.skillhub_detail(&record.coordinate).await?;
                if detail.original_name.as_deref() != Some(&item.name) {
                    return Err(AppError::marketplace_unavailable(format!(
                        "新版本的原始技能名已变化（原名 {}），请卸载后重新安装。",
                        item.name
                    )));
                }
                if let Some(error) = &detail.install_error {
                    return Err(error.clone());
                }
                let paths = self.paths.clone();
                let layout = layout.clone();
                let item_snapshot = item.clone();
                let record = record.clone();
                let sources = self.sources.clone();
                let prepared = tokio::task::spawn_blocking(move || {
                    let previous_paths = crate::tasks::uninstall::plan_uninstall(
                        &paths,
                        &layout,
                        &layout.scope.skill_id(&item_snapshot.name),
                    )?;
                    let previous_fingerprint =
                        crate::baseline::fingerprint_folder(&item_snapshot.canonical)
                            .map_err(AppError::skill_fingerprint_failed)?
                            .content_hash;
                    let prepared = Plan {
                        publication: crate::tasks::publication::Plan {
                            name: detail
                                .original_name
                                .clone()
                                .expect("validated original name"),
                            coordinate: detail.summary.coordinate.clone(),
                            layout: layout.clone(),
                            targets: item_snapshot.targets.clone(),
                            previous: Some(record.clone()),
                            previous_paths: Some(previous_paths),
                            previous_fingerprint: Some(previous_fingerprint),
                        },
                        detail,
                        runtime,
                        stage: StagingDirectory::new()?,
                        created_at: sources.now_ms(),
                    };
                    prepared.check(&paths, &layout)?;
                    Ok::<_, AppError>(prepared)
                })
                .await
                .map_err(|error| AppError::task_internal("市场更新预览", error))??;
                item.origin = Origin::SkillHub(Box::new(prepared));
                Ok(())
            }
            crate::marketplace::MarketplaceSource::Clawhub => {
                let prepared = self
                    .sources
                    .clawhub_plan(&self.paths, layout, item, record)
                    .await?;
                item.origin = Origin::ClawHub(Box::new(prepared));
                Ok(())
            }
        }
    }

    pub(crate) async fn preview(
        &self,
        layout: ScopeLayout,
        skills: Vec<String>,
    ) -> Result<CliCommandPreview, AppError> {
        let names = crate::tasks::install::validate_skill_names(&skills)?;
        let paths = self.paths.clone();
        let worker_layout = layout.clone();
        let mut plan = tokio::task::spawn_blocking(move || {
            crate::tasks::update::plan_updates(&paths, &worker_layout, &names)
        })
        .await
        .map_err(|e| AppError::task_internal("更新预览", e))??;
        self.prepare_marketplace_updates(&layout, &mut plan).await?;
        let runtime = if plan.needs_cli() {
            match self.runtime.cli_runtime().await {
                Ok(runtime) => Some(runtime),
                Err(error)
                    if plan
                        .items
                        .iter()
                        .any(|i| i.skillhub().is_some() || i.clawhub().is_some()) =>
                {
                    let items = std::mem::take(&mut plan.items);
                    for item in items {
                        if !item.is_git() {
                            plan.items.push(item);
                        } else {
                            plan.skipped.push(crate::tasks::update::UpdateSkip {
                                name: item.name,
                                error: error.clone(),
                            });
                        }
                    }
                    None
                }
                Err(error) => return Err(error),
            }
        } else {
            None
        };
        let preview = plan.command_preview(&layout, runtime.as_ref());
        {
            let mut cache = self.previews.lock().unwrap_or_else(|e| e.into_inner());
            if cache.len() >= 32 {
                cache.clear();
            }
            cache.insert(preview.id.clone(), (layout.scope, plan));
        }
        Ok(preview)
    }

    fn pinned_updates(&self, preview_id: &Option<String>) -> Option<(ScopeId, UpdatePlan)> {
        preview_id.as_ref().and_then(|id| {
            self.previews
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get(id)
                .cloned()
        })
    }

    async fn validate_pinned_updates(
        &self,
        pinned: &Option<(ScopeId, UpdatePlan)>,
    ) -> Result<(), AppError> {
        let Some((_, plan)) = pinned.as_ref().filter(|(_, plan)| {
            plan.items
                .iter()
                .any(|item| item.skillhub().is_some() || item.clawhub().is_some())
        }) else {
            return Ok(());
        };
        let needs_cli = plan.items.iter().any(|item| item.skillhub().is_some());
        let runtime = if needs_cli {
            Some(self.sources.skillhub_runtime().await?)
        } else {
            None
        };
        for item in &plan.items {
            if let Some(plan) = item.skillhub() {
                let runtime = runtime
                    .as_ref()
                    .expect("SkillHub plan requires a detected CLI runtime");
                if self.sources.now_ms().saturating_sub(plan.created_at) > 900_000
                    || runtime.program != plan.runtime.program
                {
                    return Err(AppError::cli_command_changed());
                }
                if self
                    .sources
                    .skillhub_release(&plan.publication.coordinate, &plan.detail.summary.version)
                    .await?
                    != plan.detail.markdown
                {
                    return Err(AppError::cli_command_changed());
                }
            }
            if let Some(plan) = item.clawhub()
                && self.sources.now_ms().saturating_sub(plan.created_at) > 900_000
            {
                return Err(AppError::cli_command_changed());
            }
        }
        Ok(())
    }
}

/// Owns all pre-permit preparation until the blocking planner takes it over.
pub(crate) struct PreparedUpdate {
    names: Vec<String>,
    pinned: Option<(ScopeId, UpdatePlan)>,
    staged: HashMap<String, Arc<StagedPackage>>,
    failed: HashMap<String, AppError>,
}

impl PreparedUpdate {
    pub(crate) fn bind(
        self,
        paths: &AppPaths,
        layout: &ScopeLayout,
    ) -> Result<ExecutionPlan, AppError> {
        let mut plan = plan_updates(paths, layout, &self.names)?;
        if let Some((scope, previous)) = &self.pinned {
            if scope != &layout.scope {
                return Err(AppError::cli_command_changed());
            }
            for item in std::mem::take(&mut plan.items) {
                if let Some(skip) = previous.skipped.iter().find(|s| s.name == item.name) {
                    plan.skipped.push(skip.clone());
                } else if let Some(error) = self.failed.get(&item.name) {
                    plan.skipped.push(super::UpdateSkip {
                        name: item.name,
                        error: error.clone(),
                    });
                } else {
                    plan.items.push(item);
                }
            }
        }
        for item in &mut plan.items {
            if item.is_git() {
                continue;
            }
            let previous = self
                .pinned
                .as_ref()
                .filter(|(scope, _)| scope == &layout.scope)
                .and_then(|(_, p)| p.items.iter().find(|i| i.name == item.name))
                .ok_or_else(AppError::cli_command_changed)?;
            previous.check_source(paths, layout)?;
            if item.marketplace_record() != previous.marketplace_record()
                || Records::read(&layout.lock_path)?.skills.get(&item.name)
                    != previous.marketplace_record()
            {
                return Err(AppError::cli_command_changed());
            }
            item.origin = match &previous.origin {
                Origin::SkillHub(plan) => Origin::SkillHub(plan.clone()),
                Origin::ClawHub(plan) => {
                    let mut plan = plan.clone();
                    let staged = self
                        .staged
                        .get(&item.name)
                        .cloned()
                        .ok_or_else(AppError::cli_command_changed)?;
                    plan.attach_staged_shared(staged);
                    Origin::ClawHub(plan)
                }
                _ => return Err(AppError::cli_command_changed()),
            };
        }
        plan.into_execution()
    }
}

#[cfg(test)]
mod tests;
