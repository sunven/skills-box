use super::{EventSink, TaskId, TaskManager};
use crate::tr;
use crate::{
    cli::preview::CommandPlan,
    error::AppError,
    marketplace::{Coordinate, provider, runtime},
    scope::ScopeId,
    tasks::marketplace::{Action, Plan, Preview, StagingDirectory},
};

impl TaskManager {
    pub async fn marketplace_cli(&self) -> runtime::Status {
        runtime::detect(&self.inner.paths, self.inner.executor.as_ref())
            .await
            .0
    }

    pub async fn prepare_marketplace(
        &self,
        scope: ScopeId,
        coordinate: Coordinate,
        agents: Vec<String>,
    ) -> Result<Preview, AppError> {
        let layout = self.scope_layout(&scope)?;
        let (detail, detection) = tokio::join!(
            provider::detail(&coordinate),
            runtime::detect(&self.inner.paths, self.inner.executor.as_ref())
        );
        let detail = detail?;
        if let Some(error) = &detail.install_error {
            return Err(error.clone());
        }
        let runtime = detection.1.ok_or_else(|| detection.0.error.unwrap())?;
        let paths = self.inner.paths.clone();
        let plan = tokio::task::spawn_blocking(move || {
            let (_, targets) =
                crate::tasks::install::validate_selected_agents(&paths, &layout, &agents)?;
            let stage = StagingDirectory::new()?;
            let plan = Plan {
                publication: crate::tasks::publication::Plan {
                    name: detail
                        .original_name
                        .clone()
                        .expect("validated original name"),
                    coordinate: detail.summary.coordinate.clone(),
                    layout,
                    targets,
                    previous: None,
                    previous_paths: None,
                    previous_fingerprint: None,
                },
                detail,
                runtime,
                stage,
                created_at: crate::time::now_ms(),
                prestaged: false,
            };
            plan.check(&paths, &plan.publication.layout)?;
            Ok::<_, AppError>(plan)
        })
        .await
        .map_err(|e| AppError::task_internal(&tr!("task.manager.context_market_preview"), e))??;
        let commands = plan.command_preview(&plan.publication.layout, None);
        let preview = Preview {
            detail: plan.detail.clone(),
            commands: commands.clone(),
        };
        let mut cache = self
            .inner
            .marketplace_previews
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        cache.retain(|_, p| crate::time::now_ms().saturating_sub(p.created_at) < 900_000);
        if cache.len() >= 32 {
            cache.clear();
        }
        cache.insert(commands.id, plan);
        Ok(preview)
    }

    pub async fn start_marketplace(
        &self,
        scope: ScopeId,
        preview_id: String,
        sink: EventSink,
    ) -> Result<TaskId, AppError> {
        let plan = self
            .inner
            .marketplace_previews
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&preview_id)
            .cloned()
            .ok_or_else(AppError::cli_command_changed)?;
        if scope != plan.publication.layout.scope
            || crate::time::now_ms().saturating_sub(plan.created_at) > 900_000
        {
            return Err(AppError::cli_command_changed());
        }
        let detection = runtime::detect(&self.inner.paths, self.inner.executor.as_ref()).await;
        let current_runtime = detection.1.ok_or_else(|| detection.0.error.unwrap())?;
        if current_runtime.program != plan.runtime.program {
            return Err(AppError::cli_command_changed());
        }
        // Recheck exact release availability, never resolve latest after confirmation.
        if provider::release_markdown(&plan.publication.coordinate, &plan.detail.summary.version)
            .await?
            != plan.detail.markdown
        {
            return Err(AppError::cli_command_changed());
        }
        let name = plan.name().to_string();
        let planned = self
            .plan_scoped_mutation(
                scope,
                crate::interrupted::MutationKind::Install,
                move |paths, layout| {
                    plan.check(paths, layout)?;
                    Ok(plan)
                },
            )
            .await?;
        let planned = planned
            .with_command_preview(Some(preview_id.clone()))
            .await?;
        let result = planned.start(vec![name], sink, |layout, _| Action {
            paths: self.inner.paths.clone(),
            layout,
        });
        if result.is_ok() {
            self.inner
                .marketplace_previews
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&preview_id);
        }
        result
    }
}
