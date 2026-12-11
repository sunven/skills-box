//! Semantic error constructors: the taxonomy owns code, copy, hint and
//! retryability; call sites only provide contextual detail.

use super::{AppError, ErrorCode};
use crate::tr;

impl AppError {
    pub fn skills_sh_unavailable(detail: impl std::fmt::Display) -> Self {
        Self::new(ErrorCode::MarketplaceUnavailable, tr!("error.skills_sh_unavailable.message"))
        .detail(detail.to_string())
        .hint(tr!("error.skills_sh_unavailable.hint"))
        .retryable(true)
    }
    pub fn marketplace_unavailable(detail: impl std::fmt::Display) -> Self {
        Self::new(ErrorCode::MarketplaceUnavailable, tr!("error.marketplace_unavailable.message"))
        .detail(detail.to_string())
        .hint(tr!("error.marketplace_unavailable.hint"))
        .retryable(true)
    }
    pub fn clawhub_unavailable(detail: impl std::fmt::Display) -> Self {
        Self::new(ErrorCode::MarketplaceUnavailable, tr!("error.clawhub_unavailable.message"))
            .detail(detail.to_string())
            .hint(tr!("error.clawhub_unavailable.hint"))
            .retryable(true)
    }
    /// A caller-side ClawHub search term the app refuses to send upstream.
    pub fn clawhub_invalid_query(detail: impl std::fmt::Display) -> Self {
        Self::new(ErrorCode::MarketplaceUnavailable, tr!("error.clawhub_invalid_query.message"))
        .detail(detail.to_string())
        .hint(tr!("error.clawhub_invalid_query.hint"))
        .retryable(false)
    }
    /// A 429 from the anonymous ClawHub API. The retry window is structured so
    /// the UI can back off instead of hammering the endpoint.
    pub fn clawhub_rate_limited(seconds: u64) -> Self {
        Self::new(ErrorCode::MarketplaceRateLimited, tr!("error.clawhub_rate_limited.message"))
        .detail(tr!("error.clawhub_rate_limited.detail", seconds = seconds))
        .hint(tr!("error.clawhub_rate_limited.hint"))
        .retry_after(seconds)
        .retryable(true)
    }
    /// The ClawHub detail endpoint has no public record for this coordinate.
    /// Never conflated with a network failure or another source.
    pub fn clawhub_detail_missing(detail: impl std::fmt::Display) -> Self {
        Self::new(ErrorCode::MarketplaceUnavailable, tr!("error.clawhub_detail_missing.message"))
        .detail(detail.to_string())
        .hint(tr!("error.clawhub_detail_missing.hint"))
        .retryable(false)
    }
    /// A ClawHub version that the registry no longer serves.
    pub fn clawhub_version_missing(version: &str, detail: impl std::fmt::Display) -> Self {
        Self::new(ErrorCode::MarketplaceUnavailable, tr!("error.clawhub_version_missing.message", version = version))
        .detail(detail.to_string())
        .hint(tr!("error.clawhub_version_missing.hint"))
        .retryable(false)
    }
    /// A path that is not part of the requested ClawHub version.
    pub fn clawhub_file_missing(path: &str, detail: impl std::fmt::Display) -> Self {
        Self::new(ErrorCode::MarketplaceUnavailable, tr!("error.clawhub_file_missing.message", path = path))
        .detail(detail.to_string())
        .hint(tr!("error.clawhub_file_missing.hint"))
        .retryable(false)
    }
    /// A ClawHub installation package that failed structural or content
    /// verification before publication.
    pub fn clawhub_package_invalid(detail: impl std::fmt::Display) -> Self {
        Self::new(ErrorCode::VerifyFailed, tr!("error.clawhub_package_invalid.message"))
            .detail(detail.to_string())
            .hint(tr!("error.clawhub_package_invalid.hint"))
            .retryable(true)
    }
    /// Upstream moderation blocks this ClawHub installation. There is no force
    /// path equivalent to the CLI's `--force`.
    pub fn clawhub_install_blocked(detail: impl std::fmt::Display) -> Self {
        Self::new(ErrorCode::MarketplaceUnavailable, tr!("error.clawhub_install_blocked.message"))
        .detail(detail.to_string())
        .hint(tr!("error.clawhub_install_blocked.hint"))
        .retryable(false)
    }
    /// This ClawHub entry class (GitHub-backed or a skills.sh alias) has no
    /// native archive installation channel.
    pub fn clawhub_install_unsupported(detail: impl std::fmt::Display) -> Self {
        Self::new(ErrorCode::MarketplaceUnavailable, tr!("error.clawhub_install_unsupported.message"))
        .detail(detail.to_string())
        .hint(tr!("error.clawhub_install_unsupported.hint"))
        .retryable(false)
    }
    pub fn marketplace_cli_unavailable(detail: impl std::fmt::Display) -> Self {
        Self::new(ErrorCode::MarketplaceCliUnavailable, tr!("error.marketplace_cli_unavailable.message"))
        .detail(detail.to_string())
        .hint(tr!("error.marketplace_cli_unavailable.hint"))
        .retryable(true)
    }

    pub fn app_update_check_failed(error: impl std::fmt::Display) -> Self {
        Self::new(ErrorCode::AppUpdateCheckFailed, tr!("error.app_update_check_failed.message"))
            .detail(error.to_string())
            .hint(tr!("error.app_update_check_failed.hint"))
            .retryable(true)
    }

    pub fn app_update_download_failed(error: impl std::fmt::Display) -> Self {
        Self::new(ErrorCode::AppUpdateDownloadFailed, tr!("error.app_update_download_failed.message"))
            .detail(error.to_string())
            .hint(tr!("error.app_update_download_failed.hint"))
            .retryable(true)
    }

    pub fn app_update_signature_failed() -> Self {
        Self::new(ErrorCode::AppUpdateSignatureFailed, tr!("error.app_update_signature_failed.message"))
        .hint(tr!("error.app_update_signature_failed.hint"))
        .retryable(true)
    }

    pub fn app_update_install_failed(error: impl std::fmt::Display) -> Self {
        Self::new(ErrorCode::AppUpdateInstallFailed, tr!("error.app_update_install_failed.message"))
            .detail(error.to_string())
            .hint(tr!("error.app_update_install_failed.hint"))
            .retryable(true)
    }

    pub fn app_update_unavailable() -> Self {
        Self::new(ErrorCode::AppUpdateUnavailable, tr!("error.app_update_unavailable.message"))
        .hint(tr!("error.app_update_unavailable.hint"))
    }

    pub fn app_update_read_only() -> Self {
        Self::new(ErrorCode::AppUpdateReadOnly, tr!("error.app_update_read_only.message"))
        .hint(tr!("error.app_update_read_only.hint"))
        .retryable(true)
    }

    pub fn app_update_busy() -> Self {
        Self::new(ErrorCode::AppUpdateBusy, tr!("error.app_update_busy.message"))
        .hint(tr!("error.app_update_busy.hint"))
        .retryable(true)
    }

    pub fn discovery_read_failed() -> Self {
        Self::new(ErrorCode::DiscoveryReadFailed, tr!("error.discovery_read_failed.message"))
        .hint(tr!("error.discovery_read_failed.hint"))
    }
    pub fn discovery_write_failed() -> Self {
        Self::new(ErrorCode::DiscoveryWriteFailed, tr!("error.discovery_write_failed.message"))
        .retryable(true)
    }

    pub fn update_state_cleanup_failed(detail: impl Into<String>) -> Self {
        Self::new(ErrorCode::UpdateStateCleanupFailed, tr!("error.update_state_cleanup_failed.message"))
        .detail(detail)
        .hint(tr!("error.update_state_cleanup_failed.hint"))
    }

    pub fn env_node_missing(detail: impl Into<String>) -> Self {
        Self::new(ErrorCode::EnvNodeMissing, tr!("error.env_node_missing.message"))
        .detail(detail)
        .hint(tr!("error.env_node_missing.hint"))
        .retryable(true)
    }

    pub fn env_node_too_old(version: &str, path: &str) -> Self {
        Self::new(ErrorCode::EnvNodeTooOld, tr!("error.env_node_too_old.message", version = version))
        .detail(tr!("error.env_node_too_old.detail", path = path, version = version))
        .hint(tr!("error.env_node_too_old.hint"))
        .retryable(true)
    }

    pub fn env_node_probe_failed(detail: impl Into<String>) -> Self {
        Self::new(ErrorCode::EnvNodeProbeFailed, tr!("error.env_node_probe_failed.message"))
        .detail(detail)
        .hint(tr!("error.env_node_probe_failed.hint"))
        .retryable(true)
    }

    pub fn env_node_probe_timeout(detail: impl Into<String>) -> Self {
        Self::new(ErrorCode::EnvNodeProbeTimeout, tr!("error.env_node_probe_timeout.message"))
            .detail(detail)
            .hint(tr!("error.env_node_probe_timeout.hint"))
            .retryable(true)
    }

    pub fn env_override_invalid(detail: impl Into<String>) -> Self {
        Self::new(ErrorCode::EnvOverrideInvalid, tr!("error.env_override_invalid.message"))
        .detail(detail)
        .hint(tr!("error.env_override_invalid.hint"))
    }

    pub fn env_npx_missing(detail: impl Into<String>) -> Self {
        Self::new(ErrorCode::EnvNpxMissing, tr!("error.env_npx_missing.message"))
            .detail(detail)
            .hint(tr!("error.env_npx_missing.hint"))
    }

    pub fn env_git_missing(detail: impl Into<String>) -> Self {
        Self::new(ErrorCode::EnvGitMissing, tr!("error.env_git_missing.message"))
            .detail(detail)
            .hint(tr!("error.env_git_missing.hint"))
    }

    pub fn env_cli_missing(detail: impl Into<String>) -> Self {
        Self::new(ErrorCode::EnvCliMissing, tr!("error.env_cli_missing.message"))
        .detail(detail)
        .hint(tr!("error.env_cli_missing.hint"))
        .retryable(true)
    }

    /// The CLI returned an invalid version or did not match an exact selector.
    pub fn env_version_unsupported(expected: &str, actual: &str) -> Self {
        Self::new(ErrorCode::EnvVersionUnsupported, tr!("error.env_version_unsupported.message", expected = expected, actual = actual))
        .detail(tr!("error.env_version_unsupported.detail", expected = expected, actual = actual))
        .hint(tr!("error.env_version_unsupported.hint", expected = expected))
        .retryable(true)
    }

    pub fn lock_corrupt(detail: impl Into<String>) -> Self {
        Self::new(ErrorCode::LockCorrupt, tr!("error.lock_corrupt.message"))
            .detail(detail)
            .hint(tr!("error.lock_corrupt.hint"))
    }

    pub fn lock_unsupported_version(version: u64) -> Self {
        Self::new(ErrorCode::LockUnsupportedVersion, tr!("error.lock_unsupported_version.message", version = version))
        .detail(tr!("error.lock_unsupported_version.detail", version = version))
        .hint(tr!("error.lock_unsupported_version.hint"))
    }

    pub fn lock_read_failed(detail: impl Into<String>) -> Self {
        Self::new(ErrorCode::LockReadFailed, tr!("error.lock_read_failed.message"))
            .detail(detail)
            .hint(tr!("error.lock_read_failed.hint"))
    }

    pub fn path_app_data(detail: impl Into<String>) -> Self {
        Self::new(ErrorCode::PathAppData, tr!("error.path_app_data.message"))
            .detail(detail)
            .hint(tr!("error.path_app_data.hint"))
    }

    pub fn skill_not_found(name: &str) -> Self {
        Self::new(ErrorCode::SkillNotFound, tr!("error.skill_not_found.message", name = name))
        .hint(tr!("error.skill_not_found.hint"))
    }

    /// The inventory id resolves to more than one physical location with
    /// conflicting content, so no single folder can be chosen safely.
    pub fn skill_ambiguous(name: &str, detail: impl Into<String>) -> Self {
        Self::new(ErrorCode::SkillAmbiguous, tr!("error.skill_ambiguous.message", name = name))
        .detail(detail)
        .hint(tr!("error.skill_ambiguous.hint"))
    }

    pub fn skill_read_failed(detail: impl Into<String>) -> Self {
        Self::new(ErrorCode::SkillReadFailed, tr!("error.skill_read_failed.message"))
            .detail(detail)
            .hint(tr!("error.skill_read_failed.hint"))
            .retryable(true)
    }

    pub fn skill_read_timeout(what: &str, timeout: std::time::Duration) -> Self {
        Self::new(ErrorCode::SkillReadTimeout, tr!("error.skill_read_timeout.message", what = what, seconds = timeout.as_secs()))
        .hint(tr!("error.skill_read_timeout.hint"))
        .retryable(true)
    }

    pub fn skill_unmanaged(name: &str) -> Self {
        Self::new(ErrorCode::SkillUnmanaged, tr!("error.skill_unmanaged.message", name = name))
        .hint(tr!("error.skill_unmanaged.hint"))
    }

    pub fn skill_copy_only(name: &str) -> Self {
        Self::new(ErrorCode::SkillCopyOnly, tr!("error.skill_copy_only.message", name = name))
        .hint(tr!("error.skill_copy_only.hint"))
    }

    pub fn skill_source_unresolvable(name: &str, detail: impl Into<String>) -> Self {
        Self::new(ErrorCode::SkillSourceUnresolvable, tr!("error.skill_source_unresolvable.message", name = name))
        .detail(detail)
        .hint(tr!("error.skill_source_unresolvable.hint"))
    }

    pub fn update_local_modified(name: &str, detail: impl Into<String>) -> Self {
        Self::new(ErrorCode::UpdateLocalModified, tr!("error.update_local_modified.message", name = name))
        .detail(detail)
        .hint(tr!("error.update_local_modified.hint"))
    }

    pub fn update_copy_to_symlink(name: &str, agents: &str) -> Self {
        Self::new(ErrorCode::UpdateCopyToSymlink, tr!("error.update_copy_to_symlink.message", name = name, agents = agents))
        .detail(tr!("error.update_copy_to_symlink.detail", agents = agents))
    }

    pub fn path_invalid(detail: impl Into<String>) -> Self {
        Self::new(ErrorCode::PathInvalid, tr!("error.path_invalid.message")).detail(detail)
    }

    pub fn path_outside_allowed_root(detail: impl Into<String>) -> Self {
        Self::new(ErrorCode::PathOutsideAllowedRoot, tr!("error.path_outside_allowed_root.message"))
        .detail(detail)
        .hint(tr!("error.path_outside_allowed_root.hint"))
    }

    pub fn project_not_found(id: &str) -> Self {
        Self::new(ErrorCode::ProjectNotFound, tr!("error.project_not_found.message", id = id))
            .hint(tr!("error.project_not_found.hint"))
    }

    pub fn project_invalid_root(detail: impl Into<String>) -> Self {
        Self::new(ErrorCode::ProjectInvalidRoot, tr!("error.project_invalid_root.message"))
            .detail(detail)
            .hint(tr!("error.project_invalid_root.hint"))
    }

    pub fn project_root_unavailable(name: &str, detail: impl Into<String>) -> Self {
        Self::new(ErrorCode::ProjectRootUnavailable, tr!("error.project_root_unavailable.message", name = name))
        .detail(detail)
        .hint(tr!("error.project_root_unavailable.hint"))
    }

    pub fn project_duplicate(root: &std::path::Path, name: &str) -> Self {
        Self::new(ErrorCode::ProjectDuplicate, tr!("error.project_duplicate.message", name = name))
        .detail(root.display().to_string())
        .hint(tr!("error.project_duplicate.hint"))
    }

    pub fn project_registry_corrupt(detail: impl Into<String>) -> Self {
        Self::new(ErrorCode::ProjectRegistryCorrupt, tr!("error.project_registry_corrupt.message"))
        .detail(detail)
        .hint(tr!("error.project_registry_corrupt.hint"))
    }

    /// Project locks are v1/v2; the global `lock.unsupported_version` copy names
    /// the wrong version and path, so project scopes get their own code.
    pub fn project_lock_unsupported_version(version: u64) -> Self {
        Self::new(ErrorCode::ProjectLockUnsupported, tr!("error.project_lock_unsupported_version.message", version = version))
        .detail(tr!("error.project_lock_unsupported_version.detail", version = version))
        .hint(tr!("error.project_lock_unsupported_version.hint"))
    }

    /// Same `lock.corrupt` family as the global lock so the frontend keeps one
    /// lock-error branch, with project-specific copy and hint.
    pub fn project_lock_corrupt(detail: impl Into<String>) -> Self {
        Self::new(ErrorCode::LockCorrupt, tr!("error.project_lock_corrupt.message"))
        .detail(detail)
        .hint(tr!("error.project_lock_corrupt.hint"))
    }

    pub fn project_lock_read_failed(detail: impl Into<String>) -> Self {
        Self::new(ErrorCode::LockReadFailed, tr!("error.project_lock_read_failed.message"))
            .detail(detail)
            .hint(tr!("error.project_lock_read_failed.hint"))
    }

    pub fn open_failed(detail: impl Into<String>) -> Self {
        Self::new(ErrorCode::OpenFailed, tr!("error.open_failed.message"))
            .detail(detail)
            .hint(tr!("error.open_failed.hint"))
            .retryable(true)
    }

    /// External links are restricted to absolute https URLs. Retrying the same
    /// input cannot succeed, so this is not retryable.
    pub fn open_url_rejected(detail: impl Into<String>) -> Self {
        Self::new(ErrorCode::OpenFailed, tr!("error.open_url_rejected.message"))
            .detail(detail)
            .hint(tr!("error.open_url_rejected.hint"))
            .retryable(false)
    }

    pub fn source_missing() -> Self {
        Self::new(ErrorCode::SourceMissing, tr!("error.source_missing.message"))
        .hint(tr!("error.source_missing.hint"))
    }

    pub fn source_invalid(detail: impl Into<String>) -> Self {
        Self::new(ErrorCode::SourceInvalid, tr!("error.source_invalid.message"))
        .detail(detail)
        .hint(tr!("error.source_invalid.hint"))
    }

    pub fn source_unsupported_subdir() -> Self {
        Self::new(ErrorCode::SourceUnsupportedSubdir, tr!("error.source_unsupported_subdir.message"))
        .hint(tr!("error.source_unsupported_subdir.hint"))
    }

    pub fn source_unsupported_ref() -> Self {
        Self::new(ErrorCode::SourceUnsupportedRef, tr!("error.source_unsupported_ref.message"))
        .hint(tr!("error.source_unsupported_ref.hint"))
    }

    pub fn source_unsupported_provider(provider: &str) -> Self {
        Self::new(ErrorCode::SourceUnsupportedProvider, tr!("error.source_unsupported_provider.message", provider = provider))
        .hint(tr!("error.source_unsupported_provider.hint"))
    }

    pub fn source_preview_failed(detail: impl Into<String>) -> Self {
        Self::new(ErrorCode::SourcePreviewFailed, tr!("error.source_preview_failed.message"))
            .detail(detail)
            .hint(tr!("error.source_preview_failed.hint"))
            .retryable(true)
    }

    pub fn network_fetch_failed(detail: impl Into<String>) -> Self {
        Self::new(ErrorCode::NetworkFetchFailed, tr!("error.network_fetch_failed.message"))
        .detail(detail)
        .hint(tr!("error.network_fetch_failed.hint"))
        .retryable(true)
    }

    /// Update checks never degrade to "up to date": a failed source keeps its
    /// previous result and surfaces this error instead.
    pub fn network_offline(detail: impl Into<String>) -> Self {
        Self::new(ErrorCode::NetworkOffline, tr!("error.network_offline.message"))
        .detail(detail)
        .hint(tr!("error.network_offline.hint"))
        .retryable(true)
    }

    pub fn network_rate_limited(detail: impl Into<String>) -> Self {
        Self::new(ErrorCode::NetworkRateLimited, tr!("error.network_rate_limited.message"))
        .detail(detail)
        .hint(tr!("error.network_rate_limited.hint"))
        .retryable(true)
    }

    pub fn network_auth_failed() -> Self {
        Self::new(ErrorCode::NetworkAuthFailed, tr!("error.network_auth_failed.message"))
            .hint(tr!("error.network_auth_failed.hint"))
    }

    pub fn settings_invalid_token() -> Self {
        Self::new(ErrorCode::SettingsInvalidToken, tr!("error.settings_invalid_token.message"))
            .hint(tr!("error.settings_invalid_token.hint"))
    }

    pub fn settings_read_failed() -> Self {
        Self::new(ErrorCode::SettingsReadFailed, tr!("error.settings_read_failed.message"))
            .hint(tr!("error.settings_read_failed.hint"))
    }

    pub fn settings_write_failed() -> Self {
        Self::new(ErrorCode::SettingsWriteFailed, tr!("error.settings_write_failed.message"))
        .hint(tr!("error.settings_write_failed.hint"))
        .retryable(true)
    }

    pub fn auto_update_read_failed(detail: impl Into<String>) -> Self {
        Self::new(ErrorCode::AutoUpdateReadFailed, tr!("error.auto_update_read_failed.message"))
        .detail(detail)
        .hint(tr!("error.auto_update_read_failed.hint"))
    }

    pub fn auto_update_write_failed() -> Self {
        Self::new(ErrorCode::AutoUpdateWriteFailed, tr!("error.auto_update_write_failed.message"))
        .hint(tr!("error.auto_update_write_failed.hint"))
        .retryable(true)
    }

    pub fn auto_update_ineligible(reason: impl Into<String>) -> Self {
        Self::new(ErrorCode::AutoUpdateIneligible, tr!("error.auto_update_ineligible.message"))
        .detail(reason)
    }

    pub(crate) fn auto_update_policy_changed() -> Self {
        Self::new(
            ErrorCode::AutoUpdatePolicyChanged,
            tr!("error.auto_update_policy_changed.message"),
        )
    }

    pub fn network_error(detail: impl Into<String>) -> Self {
        Self::new(ErrorCode::NetworkError, tr!("error.network_error.message"))
        .detail(detail)
        .hint(tr!("error.network_error.hint"))
        .retryable(true)
    }

    pub fn cli_failed(detail: impl Into<String>) -> Self {
        Self::new(ErrorCode::CliFailed, tr!("error.cli_failed.message"))
            .detail(detail)
            .hint(tr!("error.cli_failed.hint"))
            .retryable(true)
    }

    pub fn cli_spawn_failed(detail: impl Into<String>) -> Self {
        Self::new(ErrorCode::CliSpawnFailed, tr!("error.cli_spawn_failed.message"))
            .detail(detail)
            .hint(tr!("error.cli_spawn_failed.hint"))
            .retryable(true)
    }

    pub fn cli_timeout(what: &str, timeout: std::time::Duration) -> Self {
        Self::new(ErrorCode::CliTimeout, tr!("error.cli_timeout.message", what = what, seconds = timeout.as_secs()))
        .hint(tr!("error.cli_timeout.hint"))
        .retryable(true)
    }

    pub fn cli_exit_nonzero(detail: impl Into<String>) -> Self {
        Self::new(ErrorCode::CliExitNonzero, tr!("error.cli_exit_nonzero.message"))
            .detail(detail)
            .hint(tr!("error.cli_exit_nonzero.hint"))
            .retryable(true)
    }

    pub fn cli_invalid_json(detail: impl Into<String>) -> Self {
        Self::new(ErrorCode::CliInvalidJson, tr!("error.cli_invalid_json.message"))
        .detail(detail)
        .hint(tr!("error.cli_invalid_json.hint"))
        .retryable(true)
    }

    pub fn cli_partial_failure(detail: impl Into<String>) -> Self {
        Self::new(ErrorCode::CliPartialFailure, tr!("error.cli_partial_failure.message"))
        .detail(detail)
        .hint(tr!("error.cli_partial_failure.hint"))
        .retryable(true)
    }

    /// The CLI process group was terminated because the task was cancelled or
    /// the application is shutting down. Task-level results still use
    /// `task.cancelled`; this code is what the operation log records for the
    /// interrupted CLI row.
    pub fn cli_cancelled() -> Self {
        Self::new(ErrorCode::CliCancelled, tr!("error.cli_cancelled.message")).retryable(true)
    }

    pub fn cli_command_changed() -> Self {
        Self::new(ErrorCode::CliCommandChanged, tr!("error.cli_command_changed.message"))
        .retryable(true)
    }

    pub fn batch_preview_expired() -> Self {
        Self::new(ErrorCode::BatchPreviewExpired, tr!("error.batch_preview_expired.message"))
        .retryable(true)
    }

    pub fn batch_confirmation_needed() -> Self {
        Self::new(ErrorCode::BatchConfirmationNeeded, tr!("error.batch_confirmation_needed.message"))
    }

    pub fn batch_target_changed(detail: impl Into<String>) -> Self {
        Self::new(ErrorCode::BatchTargetChanged, tr!("error.batch_target_changed.message"))
        .detail(detail)
        .retryable(true)
    }

    pub fn update_preview_failed(detail: impl Into<String>) -> Self {
        Self::new(ErrorCode::VerifyFailed, tr!("error.update_preview_failed.message"))
            .detail(detail)
            .hint(tr!("error.update_preview_failed.hint"))
            .retryable(true)
    }

    pub fn task_busy() -> Self {
        Self::new(ErrorCode::TaskBusy, tr!("error.task_busy.message"))
        .retryable(true)
    }

    pub fn task_not_found() -> Self {
        Self::new(ErrorCode::TaskNotFound, tr!("error.task_not_found.message")).retryable(false)
    }

    pub fn task_cannot_cancel() -> Self {
        Self::new(ErrorCode::TaskCannotCancel, tr!("error.task_cannot_cancel.message"))
        .retryable(false)
    }

    /// Terminal marker for a task the user cancelled.
    pub fn task_cancelled() -> Self {
        Self::new(ErrorCode::TaskCancelled, tr!("error.task_cancelled.message")).retryable(true)
    }

    pub fn task_shutting_down() -> Self {
        Self::new(ErrorCode::TaskShuttingDown, tr!("error.task_shutting_down.message"))
        .retryable(false)
    }

    pub fn skill_conflict(name: &str, detail: impl Into<String>) -> Self {
        Self::new(ErrorCode::SkillConflict, tr!("error.skill_conflict.message", name = name))
        .detail(detail)
        .hint(tr!("error.skill_conflict.hint"))
    }

    pub fn skill_invalid_name(detail: impl Into<String>) -> Self {
        Self::new(ErrorCode::SkillInvalidName, tr!("error.skill_invalid_name.message"))
        .detail(detail)
        .hint(tr!("error.skill_invalid_name.hint"))
    }

    pub fn skill_not_in_source(name: &str, detail: impl Into<String>) -> Self {
        Self::new(ErrorCode::SkillNotInSource, tr!("error.skill_not_in_source.message", name = name))
        .detail(detail)
        .hint(tr!("error.skill_not_in_source.hint"))
        .retryable(true)
    }

    pub fn skill_install_failed(name: &str, detail: impl Into<String>) -> Self {
        Self::new(ErrorCode::SkillInstallFailed, tr!("error.skill_install_failed.message", name = name))
        .detail(detail)
        .hint(tr!("error.skill_install_failed.hint"))
        .retryable(true)
    }

    pub fn agent_invalid(detail: impl Into<String>) -> Self {
        Self::new(ErrorCode::AgentInvalid, tr!("error.agent_invalid.message")).detail(detail)
    }

    pub fn agent_unsupported_global(name: &str) -> Self {
        Self::new(ErrorCode::AgentUnsupportedGlobal, tr!("error.agent_unsupported_global.message", name = name))
        .hint(tr!("error.agent_unsupported_global.hint"))
    }

    pub fn agent_not_detected(name: &str) -> Self {
        Self::new(ErrorCode::AgentNotDetected, tr!("error.agent_not_detected.message", name = name))
        .hint(tr!("error.agent_not_detected.hint"))
        .retryable(true)
    }

    pub fn agent_not_attached(name: &str) -> Self {
        Self::new(ErrorCode::AgentNotAttached, tr!("error.agent_not_attached.message", name = name))
        .hint(tr!("error.agent_not_attached.hint"))
    }

    /// Universal/shared agents read the canonical store directly; there is no
    /// per-agent attachment to remove.
    pub fn agent_native(name: &str) -> Self {
        Self::new(ErrorCode::AgentNative, tr!("error.agent_native.message", name = name))
        .detail(tr!("error.agent_native.detail"))
        .hint(tr!("error.agent_native.hint"))
    }

    pub fn agent_broken(name: &str, path: &std::path::Path) -> Self {
        Self::new(ErrorCode::AgentBroken, tr!("error.agent_broken.message", name = name))
        .detail(path.display().to_string())
        .hint(tr!("error.agent_broken.hint"))
    }

    /// A copy attachment is referenced by another agent's symlink, so removing
    /// it would leave dangling links. Shared by detach and uninstall: both
    /// block instead of rewriting other agents' attachments.
    pub fn agent_dependency_conflict(agent: &str, dependents: &[String]) -> Self {
        Self::new(ErrorCode::AgentDependencyConflict, tr!("error.agent_dependency_conflict.message", agent = agent))
        .detail(tr!("error.agent_dependency_conflict.detail", dependents = crate::i18n::join_clauses(&dependents)))
        .hint(tr!("error.agent_dependency_conflict.hint"))
    }

    pub fn agent_detach_failed(detail: impl Into<String>) -> Self {
        Self::new(ErrorCode::AgentDetachFailed, tr!("error.agent_detach_failed.message"))
            .detail(detail)
            .hint(tr!("error.agent_detach_failed.hint"))
            .retryable(true)
    }

    pub fn agent_already_attached(name: &str) -> Self {
        Self::new(ErrorCode::AgentAlreadyAttached, tr!("error.agent_already_attached.message", name = name))
        .hint(tr!("error.agent_already_attached.hint"))
    }

    pub fn agent_attach_failed(detail: impl Into<String>) -> Self {
        Self::new(ErrorCode::AgentAttachFailed, tr!("error.agent_attach_failed.message"))
            .detail(detail)
            .hint(tr!("error.agent_attach_failed.hint"))
            .retryable(true)
    }

    pub fn extra_agent_invalid(detail: impl Into<String>) -> Self {
        Self::new(ErrorCode::ExtraInvalid, tr!("error.extra_agent_invalid.message"))
            .detail(detail)
            .hint(tr!("error.extra_agent_invalid.hint"))
    }

    pub fn extra_agent_duplicate(id: &str) -> Self {
        Self::new(ErrorCode::ExtraDuplicate, tr!("error.extra_agent_duplicate.message", id = id))
        .hint(tr!("error.extra_agent_duplicate.hint"))
    }

    pub fn extra_agent_builtin(name: &str) -> Self {
        Self::new(ErrorCode::ExtraBuiltin, tr!("error.extra_agent_builtin.message", name = name))
        .hint(tr!("error.extra_agent_builtin.hint"))
    }

    pub fn extra_agent_not_found(id: &str) -> Self {
        Self::new(ErrorCode::ExtraNotFound, tr!("error.extra_agent_not_found.message", id = id))
        .hint(tr!("error.extra_agent_not_found.hint"))
    }

    pub fn extra_agent_config(detail: impl Into<String>) -> Self {
        Self::new(ErrorCode::ExtraConfig, tr!("error.extra_agent_config.message"))
            .detail(detail)
            .hint(tr!("error.extra_agent_config.hint"))
            .retryable(true)
    }

    pub fn extra_agent_remove_blocked(blockers: &[String]) -> Self {
        Self::new(ErrorCode::ExtraProjectBlocked, tr!("error.extra_agent_remove_blocked.message"))
        .detail(blockers.join("\n"))
        .hint(tr!("error.extra_agent_remove_blocked.hint"))
    }

    pub fn extra_agent_project_dir_blocked(projects: &[String]) -> Self {
        Self::new(ErrorCode::ExtraProjectBlocked, tr!("error.extra_agent_project_dir_blocked.message"))
        .detail(projects.join("\n"))
        .hint(tr!("error.extra_agent_project_dir_blocked.hint"))
    }

    pub fn backup_failed(detail: impl Into<String>) -> Self {
        Self::new(ErrorCode::BackupFailed, tr!("error.backup_failed.message"))
            .detail(detail)
            .hint(tr!("error.backup_failed.hint"))
            .retryable(true)
    }

    pub fn verify_failed(detail: impl Into<String>) -> Self {
        Self::new(ErrorCode::VerifyFailed, tr!("error.verify_failed.message"))
            .detail(detail)
            .hint(tr!("error.verify_failed.hint"))
            .retryable(true)
    }

    pub fn verify_canonical_missing(name: &str, path: &std::path::Path) -> Self {
        Self::new(ErrorCode::VerifyCanonicalMissing, tr!("error.verify_canonical_missing.message", name = name))
        .detail(path.display().to_string())
        .hint(tr!("error.verify_canonical_missing.hint"))
        .retryable(true)
    }

    pub fn verify_lock_missing(name: &str) -> Self {
        Self::new(ErrorCode::VerifyLockMissing, tr!("error.verify_lock_missing.message", name = name))
        .hint(tr!("error.verify_lock_missing.hint"))
        .retryable(true)
    }

    /// The CLI wrote a lock entry whose source differs from the requested one.
    pub fn verify_lock_mismatch(name: &str, expected: &str, actual: &str) -> Self {
        Self::new(ErrorCode::VerifyLockMismatch, tr!("error.verify_lock_mismatch.message", name = name))
        .detail(tr!("error.verify_lock_mismatch.detail", expected = expected, actual = actual))
        .hint(tr!("error.verify_lock_mismatch.hint"))
        .retryable(true)
    }

    pub fn verify_attachment_missing(name: &str, agent: &str, path: &std::path::Path) -> Self {
        Self::new(ErrorCode::VerifyAttachmentMissing, tr!("error.verify_attachment_missing.message", agent = agent, name = name))
        .detail(path.display().to_string())
        .hint(tr!("error.verify_attachment_missing.hint"))
        .retryable(true)
    }

    pub fn verify_attachment_mode(
        name: &str,
        agent: &str,
        path: &std::path::Path,
        detail: impl Into<String>,
    ) -> Self {
        Self::new(ErrorCode::VerifyAttachmentMode, tr!("error.verify_attachment_mode.message", agent = agent, name = name))
        .detail(tr!("error.verify_attachment_mode.detail", path = path.display(), detail = detail.into()))
        .hint(tr!("error.verify_attachment_mode.hint"))
        .retryable(true)
    }

    pub fn verify_copy_fallback(name: &str, agent: &str, path: &std::path::Path) -> Self {
        Self::new(ErrorCode::VerifyCopyFallback, tr!("error.verify_copy_fallback.message", name = name, agent = agent))
        .detail(path.display().to_string())
        .hint(tr!("error.verify_copy_fallback.hint"))
    }

    /// Post-uninstall verification: the CLI exited but the shared folder is
    /// still on disk. Never reported as success.
    pub fn verify_canonical_present(name: &str, path: &std::path::Path) -> Self {
        Self::new(ErrorCode::VerifyCanonicalPresent, tr!("error.verify_canonical_present.message", name = name))
        .detail(path.display().to_string())
        .hint(tr!("error.verify_canonical_present.hint"))
    }

    /// Post-uninstall verification: an agent attachment still exists.
    pub fn verify_attachment_present(name: &str, agent: &str, path: &std::path::Path) -> Self {
        Self::new(ErrorCode::VerifyAttachmentPresent, tr!("error.verify_attachment_present.message", agent = agent, name = name))
        .detail(path.display().to_string())
        .hint(tr!("error.verify_attachment_present.hint"))
    }

    /// Post-uninstall verification: the lock key survived the removal.
    pub fn verify_lock_present(name: &str) -> Self {
        Self::new(ErrorCode::VerifyLockPresent, tr!("error.verify_lock_present.message", name = name))
        .hint(tr!("error.verify_lock_present.hint"))
    }
    pub fn task_internal(context: &str, error: impl std::fmt::Display) -> Self {
        Self::new(ErrorCode::TaskInternal, tr!("error.task_internal.message", context = context, error = error))
    }

    pub fn skill_read_failed_context(context: &str, error: impl std::fmt::Display) -> Self {
        Self::new(ErrorCode::SkillReadFailed, tr!("error.skill_read_failed_context.message", context = context))
            .detail(error.to_string())
            .retryable(true)
    }

    pub fn skill_dir_not_found(path: &std::path::Path, error: impl std::fmt::Display) -> Self {
        Self::new(ErrorCode::SkillNotFound, tr!("error.skill_dir_not_found.message"))
            .detail(tr!("error.skill_dir_not_found.detail", path = path.display(), error = error))
    }

    pub fn skill_fingerprint_failed(error: impl std::fmt::Display) -> Self {
        Self::new(ErrorCode::SkillReadFailed, tr!("error.skill_fingerprint_failed.message")).detail(error.to_string())
    }

    pub fn baseline_dir_failed(error: impl std::fmt::Display) -> Self {
        Self::new(ErrorCode::BaselineWriteFailed, tr!("error.baseline_dir_failed.message"))
            .detail(error.to_string())
            .hint(tr!("error.baseline_dir_failed.hint"))
    }

    pub fn baseline_serialize_failed(error: impl std::fmt::Display) -> Self {
        Self::new(ErrorCode::BaselineWriteFailed, tr!("error.baseline_serialize_failed.message")).detail(error.to_string())
    }

    pub fn baseline_write_failed(error: impl std::fmt::Display) -> Self {
        Self::new(ErrorCode::BaselineWriteFailed, tr!("error.baseline_write_failed.message"))
            .detail(error.to_string())
            .hint(tr!("error.baseline_write_failed.hint"))
    }

    pub fn baseline_save_failed(error: impl std::fmt::Display) -> Self {
        Self::new(ErrorCode::BaselineWriteFailed, tr!("error.baseline_save_failed.message"))
            .detail(error.to_string())
            .hint(tr!("error.baseline_save_failed.hint"))
    }

    pub fn baseline_warning(error: AppError) -> Self {
        Self::new(ErrorCode::BaselineWriteFailed, tr!("error.baseline_warning.message"))
        .detail(error.message)
    }

    pub fn baseline_clear_failed(error: impl std::fmt::Display) -> Self {
        Self::new(ErrorCode::BaselineClearFailed, tr!("error.baseline_clear_failed.message"))
        .detail(error.to_string())
    }

    pub fn log_write_failed(path: &std::path::Path, error: impl std::fmt::Display) -> Self {
        Self::new(ErrorCode::LogWriteFailed, tr!("error.log_write_failed.message"))
            .detail(tr!("error.log_write_failed.detail", path = path.display(), error = error))
    }
}
