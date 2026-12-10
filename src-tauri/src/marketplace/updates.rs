//! Per-record Marketplace version lookup and comparison for Update checks.

use super::{MarketplaceSource, clawhub, provider};
use crate::tr;
use crate::{
    error::AppError,
    inventory::UpdateState,
    update::{UpdateSkillResult, UpdateUnknownReason},
};
use futures::future::BoxFuture;
use std::sync::Arc;

pub(crate) type LatestCheck =
    Arc<dyn Fn(super::Coordinate) -> BoxFuture<'static, Result<String, AppError>> + Send + Sync>;

pub(crate) fn latest_check() -> LatestCheck {
    Arc::new(|coordinate| {
        Box::pin(async move {
            match coordinate.source {
                MarketplaceSource::Skillhub => provider::latest(&coordinate).await,
                MarketplaceSource::Clawhub => {
                    match clawhub::resolve_install_target(&coordinate).await? {
                        clawhub::InstallTarget::Archive(version) => Ok(version),
                        clawhub::InstallTarget::Github(reference) => Ok(reference.commit),
                    }
                }
            }
        })
    })
}

pub(crate) fn row(
    record: &super::records::Installation,
    latest: Option<String>,
    error: Option<AppError>,
    skipped: bool,
) -> UpdateSkillResult {
    let state = if skipped {
        UpdateState::Unknown
    } else if error.is_some() {
        UpdateState::Error
    } else if latest.as_deref() == Some(&record.version) {
        UpdateState::Current
    } else {
        UpdateState::Update
    };
    UpdateSkillResult {
        name: record.name.clone(),
        source: Some(record.coordinate.canonical()),
        reference: None,
        lock_hash: Some(record.version.clone()),
        remote_hash: latest,
        state,
        unknown_reason: skipped.then_some(UpdateUnknownReason::NotChecked),
        cached: false,
        last_success_at_epoch_ms: (!skipped && error.is_none()).then(crate::time::now_ms),
        previous_state: None,
        error,
        note: Some(
            if skipped {
                tr!("marketplace.updates.source_cap")
            } else {
                match record.coordinate.source {
                    MarketplaceSource::Skillhub => {
                        tr!("marketplace.updates.skillhub_reference")
                    }
                    MarketplaceSource::Clawhub => {
                        tr!("marketplace.updates.clawhub_reference")
                    }
                }
            }
            .into(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::marketplace::{Coordinate, records::Installation};

    fn installation(
        name: &str,
        coordinate: Coordinate,
        version: &str,
        content_hash: &str,
    ) -> Installation {
        let mut record = Installation::fixture(name, coordinate, version);
        record.content_hash = content_hash.into();
        record
    }

    #[test]
    fn marketplace_checks_compare_platform_labels_and_never_substitute_package_hashes() {
        let installed = installation(
            "original",
            Coordinate::from_canonical("@publisher/slug").unwrap(),
            "release-2026.11",
            "local-content-hash",
        );
        let current = row(&installed, Some(installed.version.clone()), None, false);
        assert_eq!(current.state, UpdateState::Current);
        assert_eq!(current.lock_hash.as_deref(), Some("release-2026.11"));
        assert_eq!(
            row(&installed, Some("release-2026.12".into()), None, false).state,
            UpdateState::Update
        );
        let failed = row(
            &installed,
            None,
            Some(AppError::marketplace_unavailable("offline")),
            false,
        );
        assert_eq!(failed.state, UpdateState::Error);
        assert!(failed.remote_hash.is_none());
        assert_eq!(
            row(&installed, None, None, true).unknown_reason,
            Some(UpdateUnknownReason::NotChecked)
        );
    }
}
