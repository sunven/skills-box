//! Update confirmation owns preview targets and temporary resources. TaskManager
//! supplies a permit-held layout to bind(), and reports registration success.
use super::changes::{
    self, CHANGES_TTL_MS, ChangeEvidence, ChangesRecord, TargetBinding, UpdateChangePreview,
};
use super::{ExecutionPlan, Origin, UpdateItem, UpdatePlan, plan_updates};
use crate::{
    cli::{
        CliRuntimeProvider,
        commands::display_command,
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
    process::{CancelToken, CommandSpec, ExecOutput, ProcessExecutor},
    scope::ScopeId,
    scope_layout::ScopeLayout,
    tasks::marketplace::{Plan, StagingDirectory},
    update::archive::{
        ARCHIVE_MAX_BYTES, ArchiveClient, ArchiveLimits, CommitArchiveCache, SourceArchive,
    },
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
    async fn git_commit(&self, source: &str, reference: Option<&str>) -> Result<String, AppError> {
        Err(AppError::update_preview_failed(format!(
            "测试适配器未实现 Git commit 解析：{source}#{reference:?}"
        )))
    }
    async fn git_archive(&self, source: &str, commit: &str) -> Result<SourceArchive, AppError> {
        Err(AppError::update_preview_failed(format!(
            "测试适配器未实现 Git 归档读取：{source}#{commit}"
        )))
    }
    async fn run_stage(&self, spec: CommandSpec) -> Result<ExecOutput, AppError> {
        Err(AppError::update_preview_failed(format!(
            "测试适配器未实现暂存命令：{}",
            display_command(&spec)
        )))
    }
}

struct LiveSources {
    paths: AppPaths,
    executor: Arc<dyn ProcessExecutor>,
    archive: Arc<dyn ArchiveClient>,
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
    async fn git_commit(&self, source: &str, reference: Option<&str>) -> Result<String, AppError> {
        self.archive
            .latest_commit(source, reference)
            .await
            .map_err(|error| error.to_app_error())
    }
    async fn git_archive(&self, source: &str, commit: &str) -> Result<SourceArchive, AppError> {
        let cache =
            CommitArchiveCache::new(&self.paths).namespaced(self.archive.cache_namespace(source));
        if let Some(cached) = cache.load(commit, ArchiveLimits::default()) {
            return Ok(cached.archive);
        }
        let raw = self
            .archive
            .download_archive(source, commit)
            .await
            .map_err(|error| error.to_app_error())?;
        if raw.len() as u64 > ARCHIVE_MAX_BYTES {
            return Err(AppError::update_preview_failed("来源归档超过大小上限。"));
        }
        let archive = SourceArchive::from_tar_gz(&raw, ArchiveLimits::default())
            .map_err(|error| error.to_app_error())?;
        let _ = cache.store(commit, &raw, self.now_ms());
        Ok(archive)
    }
    async fn run_stage(&self, spec: CommandSpec) -> Result<ExecOutput, AppError> {
        self.executor
            .run(spec, CancelToken::new())
            .await
            .map_err(|error| {
                crate::error::cli::classify_exec_error(crate::error::cli::CliAction::Install, error)
            })
    }
}

pub(crate) struct Updates {
    paths: AppPaths,
    runtime: Arc<dyn CliRuntimeProvider>,
    sources: Arc<dyn Sources>,
    previews: Mutex<HashMap<String, (ScopeId, UpdatePlan)>>,
    changes: Mutex<HashMap<String, Arc<ChangesRecord>>>,
}

impl Updates {
    pub(crate) fn new(
        paths: AppPaths,
        runtime: Arc<dyn CliRuntimeProvider>,
        executor: Arc<dyn ProcessExecutor>,
        archive: Arc<dyn ArchiveClient>,
    ) -> Self {
        Self {
            sources: Arc::new(LiveSources {
                paths: paths.clone(),
                executor,
                archive,
            }),
            paths,
            runtime,
            previews: Mutex::new(HashMap::new()),
            changes: Mutex::new(HashMap::new()),
        }
    }

    /// Network preparation precedes acquiring the write slot. Dropping this
    /// future or its result drops only its own resources; cached plans survive.
    pub(crate) async fn prepare_start(
        &self,
        skills: &[String],
        preview_id: &Option<String>,
        change_preview_id: &Option<String>,
    ) -> Result<PreparedUpdate, AppError> {
        let names = crate::tasks::install::validate_skill_names(skills)?;
        let change = match change_preview_id {
            Some(id) => Some(
                self.changes
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .get(id)
                    .cloned()
                    .ok_or_else(AppError::cli_command_changed)?,
            ),
            None => None,
        };
        if let Some(record) = &change
            && (names.len() != 1
                || record.skill != names[0]
                || preview_id.as_deref() != Some(record.command_preview_id.as_str())
                || self.sources.now_ms().saturating_sub(record.created_at) > CHANGES_TTL_MS)
        {
            return Err(AppError::cli_command_changed());
        }
        let pinned = self.pinned_updates(preview_id);
        if pinned.is_none() && change.is_some() {
            return Err(AppError::cli_command_changed());
        }
        self.validate_pinned_updates(&pinned).await?;
        let mut prepared = PreparedUpdate {
            names,
            pinned,
            staged: HashMap::new(),
            failed: HashMap::new(),
            change,
        };
        if let Some((_, preview)) = &prepared.pinned {
            for item in &preview.items {
                if let Some(plan) = item.clawhub() {
                    if plan.staged.is_some() {
                        // Already verified and staged by the change preview.
                        continue;
                    }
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

    /// Prepare target content for the single-Skill Update entry. The returned
    /// preview owns its staged copy; a later start must consume it instead of
    /// re-observing the source.
    pub(crate) async fn preview_changes(
        &self,
        layout: ScopeLayout,
        skill: &str,
        command_preview_id: &str,
    ) -> Result<UpdateChangePreview, AppError> {
        let names =
            crate::tasks::install::validate_skill_names(std::slice::from_ref(&skill.to_string()))?;
        let Some((scope, plan)) = self.pinned_updates(&Some(command_preview_id.to_string())) else {
            return Err(AppError::cli_command_changed());
        };
        if scope != layout.scope
            || plan.skipped.len() + plan.items.len() != 1
            || plan.items.first().is_none_or(|item| item.name != names[0])
        {
            return Err(AppError::cli_command_changed());
        }
        let item = plan.items[0].clone();
        let now = self.sources.now_ms();
        let local_fingerprint = changes::local_fingerprint(&item.canonical)?;
        let prepared = match &item.origin {
            Origin::Git => self.prepare_git_changes(&layout, &item, now).await?,
            Origin::SkillHub(plan) => {
                self.prepare_skillhub_changes(&layout, &item, plan, now)
                    .await?
            }
            Origin::ClawHub(plan) => {
                self.prepare_clawhub_changes(&layout, &item, plan, now)
                    .await?
            }
            Origin::Marketplace(_) => return Err(AppError::cli_command_changed()),
        };
        let diff = {
            let local = item.canonical.clone();
            let target = prepared.target_root.clone();
            tokio::task::spawn_blocking(move || changes::diff_folders(&local, &target))
                .await
                .map_err(|error| AppError::task_internal("更新变更预览", error))??
        };
        let runtime = if prepared.item.is_git() {
            Some(self.runtime.cli_runtime().await?)
        } else {
            None
        };
        let mut pinned_plan = plan.clone();
        pinned_plan.items = vec![prepared.item.clone()];
        let pinned_preview = pinned_plan.command_preview(&layout, runtime.as_ref());
        {
            let mut cache = self
                .previews
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            if cache.len() >= 32 {
                cache.clear();
            }
            cache.insert(
                pinned_preview.id.clone(),
                (layout.scope.clone(), pinned_plan),
            );
        }
        let binding = prepared
            .item
            .binding
            .clone()
            .expect("change preview prepared a binding");
        let id = uuid::Uuid::new_v4().to_string();
        {
            let mut cache = self
                .changes
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            cache.retain(|_, existing| {
                !(existing.scope == layout.scope && existing.skill == item.name)
            });
            if cache.len() >= 32 {
                cache.clear();
            }
            cache.insert(
                id.clone(),
                Arc::new(ChangesRecord {
                    scope: layout.scope.clone(),
                    root: layout.root.clone(),
                    check_revision: layout
                        .project
                        .as_ref()
                        .map(|project| project.check_revision.clone()),
                    skill: item.name.clone(),
                    command_preview_id: pinned_preview.id.clone(),
                    created_at: now,
                    local_fingerprint: local_fingerprint.clone(),
                    lock_hash: item.lock_hash.clone(),
                    source: item.source.clone(),
                    source_skill_name: item.source_skill_name.clone(),
                    targets: item.targets.clone(),
                    attachments: item.attachments.clone(),
                    marketplace_record: item.marketplace_record().cloned(),
                }),
            );
        }
        Ok(UpdateChangePreview {
            id,
            command_preview: pinned_preview,
            skill: item.name.clone(),
            scope: layout.scope,
            source: item.source.clone(),
            reference: prepared.reference,
            evidence: prepared.evidence,
            generated_at: now,
            local_fingerprint,
            target_fingerprint: binding.target_fingerprint,
            stats: diff.stats,
            files: diff.files,
            truncated: diff.truncated,
            truncated_note: diff.truncated_note,
            staging_command: prepared.staging_command,
        })
    }

    async fn prepare_git_changes(
        &self,
        layout: &ScopeLayout,
        item: &UpdateItem,
        _now: u64,
    ) -> Result<PreparedChanges, AppError> {
        let entry = layout
            .lock()?
            .get(&item.name)
            .cloned()
            .ok_or_else(AppError::cli_command_changed)?;
        let target = crate::update_target::resolve(&entry)
            .map_err(|error| AppError::skill_source_unresolvable(&item.name, error.detail()))?;
        if target.cli_source() != item.source || entry.skill_folder_hash != item.lock_hash {
            return Err(AppError::cli_command_changed());
        }
        let skill_path = entry
            .skill_path
            .as_deref()
            .and_then(crate::update::github::normalize_tree_path)
            .ok_or_else(|| {
                AppError::update_preview_failed(
                    "lock 未记录有效的 skillPath，无法准备完整目标内容。",
                )
            })?;
        let commit = self
            .sources
            .git_commit(&target.source, target.reference.as_deref())
            .await?;
        let archive = self.sources.git_archive(&target.source, &commit).await?;
        let folder = skill_folder(&archive, &skill_path).ok_or_else(|| {
            AppError::update_preview_failed("来源中已找不到记录的 skillPath，无法准备更新预览。")
        })?;
        let target_guard = changes::extract_folder(&archive, &folder)?;
        let target_fingerprint = changes::local_fingerprint(target_guard.path())?;
        let mut pinned = item.clone();
        pinned.source = format!("{}#{commit}", target.source);
        pinned.binding = Some(TargetBinding {
            target_fingerprint,
            restore_reference: Some(target.reference.clone()),
        });
        let reference = target.reference.clone();
        let evidence = ChangeEvidence {
            kind: "git".into(),
            label: format!(
                "commit {} · {}",
                &commit[..commit.len().min(12)],
                reference.as_deref().unwrap_or("默认分支")
            ),
        };
        Ok(PreparedChanges {
            target_root: target_guard.path().to_path_buf(),
            _target_guard: Some(target_guard),
            item: pinned,
            reference,
            evidence,
            staging_command: None,
        })
    }

    async fn prepare_skillhub_changes(
        &self,
        layout: &ScopeLayout,
        item: &UpdateItem,
        plan: &Plan,
        now: u64,
    ) -> Result<PreparedChanges, AppError> {
        if now.saturating_sub(plan.created_at) > CHANGES_TTL_MS {
            return Err(AppError::cli_command_changed());
        }
        plan.check(&self.paths, layout)?;
        let mut spec = plan.command();
        let staging_command = display_command(&spec);
        spec.cli_context = Some(crate::cli::commands::CliCommandContext::background(
            "update-preview",
            Some(plan.publication.coordinate.canonical()),
        ));
        let output = self.sources.run_stage(spec).await?;
        let root = crate::tasks::marketplace::validate_staged(plan, &output)?;
        let target_fingerprint = changes::local_fingerprint(&root)?;
        let mut pinned_plan = plan.clone();
        pinned_plan.prestaged = true;
        let mut pinned = item.clone();
        pinned.origin = Origin::SkillHub(Box::new(pinned_plan));
        pinned.binding = Some(TargetBinding {
            target_fingerprint,
            restore_reference: None,
        });
        let evidence = ChangeEvidence {
            kind: "skillhub".into(),
            label: format!(
                "SkillHub {} · {}",
                plan.publication.coordinate.canonical(),
                plan.detail.summary.version
            ),
        };
        Ok(PreparedChanges {
            target_root: root,
            _target_guard: None,
            item: pinned,
            reference: None,
            evidence,
            staging_command: Some(staging_command),
        })
    }

    async fn prepare_clawhub_changes(
        &self,
        _layout: &ScopeLayout,
        item: &UpdateItem,
        plan: &crate::tasks::marketplace::clawhub::Plan,
        now: u64,
    ) -> Result<PreparedChanges, AppError> {
        if now.saturating_sub(plan.created_at) > CHANGES_TTL_MS {
            return Err(AppError::cli_command_changed());
        }
        let target = self
            .sources
            .clawhub_target(&plan.publication.coordinate)
            .await?;
        if target != plan.target() {
            return Err(AppError::cli_command_changed());
        }
        let staged = Arc::new(
            self.sources
                .stage_clawhub(&plan.publication.coordinate, &target)
                .await?,
        );
        let target_fingerprint = staged.content_hash.clone();
        let target_root = staged.path().to_path_buf();
        let mut pinned_plan = plan.clone();
        pinned_plan.attach_staged_shared(staged);
        let mut pinned = item.clone();
        pinned.origin = Origin::ClawHub(Box::new(pinned_plan));
        pinned.binding = Some(TargetBinding {
            target_fingerprint,
            restore_reference: None,
        });
        let evidence = ChangeEvidence {
            kind: "clawhub".into(),
            label: format!("ClawHub {}", plan.reference_label()),
        };
        Ok(PreparedChanges {
            target_root,
            _target_guard: None,
            item: pinned,
            reference: None,
            evidence,
            staging_command: None,
        })
    }

    /// Consume confirmation only after successful registration, even if the
    /// registered session subsequently fails or is cancelled.
    pub(crate) fn registered<T>(
        &self,
        preview_id: Option<&str>,
        change_preview_id: Option<&str>,
        result: Result<T, AppError>,
    ) -> Result<T, AppError> {
        if result.is_ok() {
            if let Some(id) = preview_id {
                self.previews
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .remove(id);
            }
            if let Some(id) = change_preview_id {
                self.changes
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .remove(id);
            }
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
                        prestaged: false,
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
        let needs_cli = plan
            .items
            .iter()
            .any(|item| item.skillhub().is_some_and(|plan| !plan.prestaged));
        let runtime = if needs_cli {
            Some(self.sources.skillhub_runtime().await?)
        } else {
            None
        };
        for item in &plan.items {
            if let Some(plan) = item.skillhub() {
                if self.sources.now_ms().saturating_sub(plan.created_at) > 900_000 {
                    return Err(AppError::cli_command_changed());
                }
                // Pre-staged content replaces both the runtime and release
                // re-observation: execution consumes the verified folder.
                if plan.prestaged {
                    continue;
                }
                let runtime = runtime
                    .as_ref()
                    .expect("SkillHub plan requires a detected CLI runtime");
                if runtime.program != plan.runtime.program {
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

/// Target content prepared for one change preview. Git keeps the extracted
/// folder alive only until the diff is computed; Marketplace plans already own
/// their staging directory.
struct PreparedChanges {
    item: UpdateItem,
    reference: Option<String>,
    evidence: ChangeEvidence,
    staging_command: Option<String>,
    target_root: std::path::PathBuf,
    _target_guard: Option<tempfile::TempDir>,
}

fn skill_folder(archive: &SourceArchive, skill_path: &str) -> Option<String> {
    if archive.contains_file(skill_path) {
        Some(crate::update::parent_path(skill_path))
    } else if archive.contains_folder(skill_path) {
        Some(skill_path.to_string())
    } else {
        None
    }
}

/// Owns all pre-permit preparation until the blocking planner takes it over.
pub(crate) struct PreparedUpdate {
    names: Vec<String>,
    pinned: Option<(ScopeId, UpdatePlan)>,
    staged: HashMap<String, Arc<StagedPackage>>,
    failed: HashMap<String, AppError>,
    change: Option<Arc<ChangesRecord>>,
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
            if let Some(change) = &self.change {
                verify_change_binding(change, item, layout)?;
            }
            if item.is_git() {
                if let Some(change) = &self.change {
                    // The pinned item carries the reserved commit and binding;
                    // local state was just verified against the preview.
                    let previous = self
                        .pinned
                        .as_ref()
                        .and_then(|(_, plan)| plan.items.iter().find(|i| i.name == change.skill))
                        .ok_or_else(AppError::cli_command_changed)?;
                    *item = previous.clone();
                }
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
            item.binding = previous.binding.clone();
            item.origin = match &previous.origin {
                Origin::SkillHub(plan) => Origin::SkillHub(plan.clone()),
                Origin::ClawHub(plan) => {
                    let mut plan = plan.clone();
                    let staged = plan
                        .staged
                        .clone()
                        .or_else(|| self.staged.get(&item.name).cloned());
                    let staged = staged.ok_or_else(AppError::cli_command_changed)?;
                    plan.attach_staged_shared(staged);
                    Origin::ClawHub(plan)
                }
                _ => return Err(AppError::cli_command_changed()),
            };
        }
        plan.into_execution()
    }
}

fn verify_change_binding(
    record: &ChangesRecord,
    fresh: &UpdateItem,
    layout: &ScopeLayout,
) -> Result<(), AppError> {
    let revision = layout
        .project
        .as_ref()
        .map(|project| project.check_revision.as_str());
    if record.scope != layout.scope
        || record.root != layout.root
        || record.check_revision.as_deref() != revision
        || record.skill != fresh.name
        || record.source != fresh.source
        || record.source_skill_name != fresh.source_skill_name
        || record.lock_hash != fresh.lock_hash
        || record.marketplace_record.as_ref() != fresh.marketplace_record()
        || record.targets != fresh.targets
        || record.attachments != fresh.attachments
        || changes::local_fingerprint(&fresh.canonical)? != record.local_fingerprint
    {
        return Err(AppError::cli_command_changed());
    }
    Ok(())
}

#[cfg(test)]
mod tests;
