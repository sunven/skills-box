//! Scope preparation and write-slot ownership inside TaskManager.
//!
//! A layout is acquired under the permit. Blocking workers own both while
//! running; callers only receive a plan that can start a mutation session.

use crate::error::AppError;
use crate::tr;
use crate::interrupted::MutationKind;
use crate::paths::AppPaths;
use crate::scope::ScopeId;
use crate::scope_layout::ScopeLayout;

use super::{EventSink, MutationPermit, TaskAction, TaskId, TaskManager, session};

struct ScopeMutation {
    permit: MutationPermit,
    layout: ScopeLayout,
}

impl ScopeMutation {
    fn acquire(manager: &TaskManager, scope: &ScopeId) -> Result<Self, AppError> {
        let permit = manager.try_acquire_mutation()?;
        let layout = manager.scope_layout(scope)?;
        Ok(Self { permit, layout })
    }
}

pub(super) struct PlannedMutation<P> {
    manager: TaskManager,
    kind: MutationKind,
    scope: ScopeMutation,
    plan: P,
    expected_commands: Option<Vec<String>>,
}

impl<P> PlannedMutation<P> {
    pub(super) fn plan(&self) -> &P {
        &self.plan
    }

    pub(super) fn map_plan<U>(self, f: impl FnOnce(P) -> U) -> PlannedMutation<U> {
        PlannedMutation {
            manager: self.manager,
            kind: self.kind,
            scope: self.scope,
            plan: f(self.plan),
            expected_commands: self.expected_commands,
        }
    }


    fn launch<F, Fut>(
        self,
        action_kind: TaskAction,
        kind: MutationKind,
        skills: Vec<String>,
        on_event: EventSink,
        run: F,
    ) -> Result<TaskId, AppError>
    where
        F: FnOnce(TaskManager, ScopeLayout, session::SessionContext, P, TaskId) -> Fut,
        Fut: std::future::Future<Output = super::FinishOutcome> + Send + 'static,
    {
        let registered = self.manager.register_mutation(
            action_kind,
            kind,
            skills,
            self.scope.layout.scope.clone(),
            self.scope.layout.lock_path.to_string_lossy().into_owned(),
        )?;
        let mut ctx = self.manager.session_context(&registered, on_event.clone());
        ctx.expected_commands = self.expected_commands;
        let manager = self.manager;
        let spawned_id = registered.task_id.clone();
        let future = run(
            manager.clone(),
            self.scope.layout,
            ctx,
            self.plan,
            spawned_id.clone(),
        );
        let permit = self.scope.permit;
        tokio::spawn(async move {
            let outcome = future.await;
            let _ = tokio::task::spawn_blocking(move || {
                let _permit = permit;
                manager.finish(&spawned_id, &on_event, outcome);
            })
            .await;
        });
        Ok(registered.task_id)
    }

    /// Registration and execution consume the owned scope together. No caller
    /// can detach its layout from the permit or release it before finish.
    pub(super) fn start<A, F>(
        self,
        skills: Vec<String>,
        on_event: EventSink,
        build_action: F,
    ) -> Result<TaskId, AppError>
    where
        P: Send + Sync + Clone + 'static,
        A: session::MutationAction<Plan = P>,
        F: FnOnce(ScopeLayout, TaskId) -> A,
    {
        let kind = self.kind;
        let action_kind = match kind {
            MutationKind::Install => TaskAction::Install,
            MutationKind::Update => TaskAction::Update,
            MutationKind::Uninstall => TaskAction::Uninstall,
            MutationKind::Batch => TaskAction::Batch,
            MutationKind::NativePlugin | MutationKind::IndependentMcp => {
                return Err(AppError::path_invalid(tr!(
                    "task.manager.native_config_blocked"
                )));
            }
        };
        self.launch(
            action_kind,
            kind,
            skills,
            on_event,
            move |_, layout, ctx, plan, task_id| {
                let action = build_action(layout, task_id);
                session::run(ctx, action, plan)
            },
        )
    }
}

#[cfg(test)]
mod tests;

impl TaskManager {
    pub(super) async fn plan_scoped_mutation<P, F>(
        &self,
        scope: ScopeId,
        kind: MutationKind,
        plan: F,
    ) -> Result<PlannedMutation<P>, AppError>
    where
        P: Send + 'static,
        F: FnOnce(&AppPaths, &ScopeLayout) -> Result<P, AppError> + Send + 'static,
    {
        let scope = ScopeMutation::acquire(self, &scope)?;
        let paths = self.inner.paths.clone();
        let manager = self.clone();
        // Dropping the requesting future cannot abort a running blocking
        // worker. Move the permit into it, then back with the completed plan.
        tokio::task::spawn_blocking(move || {
            let plan = plan(&paths, &scope.layout)?;
            Ok(PlannedMutation {
                manager,
                kind,
                scope,
                plan,
                expected_commands: None,
            })
        })
        .await
        .map_err(|error| AppError::task_internal(&kind.label(), error))?
    }

    pub(super) async fn run_scoped_native<R, F, E>(
        &self,
        scope: ScopeId,
        run: F,
        join_error: E,
    ) -> Result<R, AppError>
    where
        R: Send + 'static,
        F: FnOnce(&AppPaths, &ScopeLayout) -> Result<R, AppError> + Send + 'static,
        E: FnOnce(tokio::task::JoinError) -> AppError,
    {
        let scope = ScopeMutation::acquire(self, &scope)?;
        let paths = self.inner.paths.clone();
        tokio::task::spawn_blocking(move || {
            let _permit = scope.permit;
            run(&paths, &scope.layout)
        })
        .await
        .map_err(join_error)?
    }
}

impl<P: crate::cli::preview::CommandPlan> PlannedMutation<P> {
    pub(super) async fn with_command_preview(
        mut self,
        id: Option<String>,
    ) -> Result<Self, AppError> {
        if let Some(id) = id {
            let runtime = if self.plan.needs_cli() {
                Some(self.manager.inner.runtime.cli_runtime().await?)
            } else {
                None
            };
            let preview = self
                .plan
                .command_preview(&self.scope.layout, runtime.as_ref());
            self.expected_commands = Some(preview.validate(&id)?);
        }
        Ok(self)
    }
}

impl PlannedMutation<crate::tasks::update::ExecutionPlan> {
    /// ADR-0026 permit-held revalidation before task registration, bound to the
    /// confirmed preview handle's command snapshot (replaces hash-of-entries).
    pub(super) async fn with_update_target_commands(
        mut self,
        expected: &[String],
    ) -> Result<Self, AppError> {
        use crate::cli::preview::CommandPlan as _;
        let runtime = if self.plan.needs_cli() {
            Some(self.manager.inner.runtime.cli_runtime().await?)
        } else {
            None
        };
        let preview = self.plan.command_preview(&self.scope.layout, runtime.as_ref());
        let current: Vec<String> = preview
            .entries
            .into_iter()
            .filter_map(|entry| entry.command)
            .collect();
        if current.len() != expected.len()
            || !current.iter().all(|command| expected.contains(command))
        {
            return Err(AppError::cli_command_changed());
        }
        self.expected_commands = Some(current);
        Ok(self)
    }
}

impl PlannedMutation<crate::tasks::batch::BatchPlan> {
    pub(super) async fn with_batch_commands(
        mut self,
        expected: Vec<String>,
    ) -> Result<Self, AppError> {
        self.manager
            .fill_batch_commands(&self.scope.layout, &mut self.plan)
            .await?;
        let current: Vec<_> = self
            .plan
            .preview
            .targets
            .iter()
            .filter_map(|t| t.command.clone())
            .collect();
        if current != expected {
            return Err(AppError::cli_command_changed());
        }
        Ok(self)
    }

    pub(super) fn start_batch(mut self, sink: EventSink) -> Result<TaskId, AppError> {
        if let Some(copy) = &self.plan.copy {
            self.scope.layout = copy.layout.clone();
        }
        let mut seen = std::collections::HashSet::new();
        let skills = self
            .plan
            .targets
            .iter()
            .filter(|target| seen.insert(target.target.skill_id.clone()))
            .map(|target| target.target.name.clone())
            .collect();
        self.launch(
            TaskAction::Batch,
            MutationKind::Batch,
            skills,
            sink,
            |manager, layout, ctx, plan, _| super::batch::run(manager, layout, ctx, plan),
        )
    }
}

impl PlannedMutation<crate::tasks::expert_packs::Plan> {
    pub(super) fn start_pack(self, sink: EventSink) -> Result<TaskId, AppError> {
        let skills = self.plan.snapshot.names().map(str::to_string).collect();
        self.launch(
            TaskAction::Install,
            MutationKind::Install,
            skills,
            sink,
            |manager, _, ctx, plan, _| {
                crate::tasks::expert_packs::run(manager.inner.paths.clone(), ctx, plan)
            },
        )
    }
}
