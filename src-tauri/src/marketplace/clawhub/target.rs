//! Installation/update target resolution for ClawHub entries.
//!
//! Archive entries resolve to a ClawHub-hosted semver release. GitHub-backed
//! entries resolve to the pinned commit and folder content hash from the
//! anonymous resolver. Alias entries never install through this source.

use super::github::GithubReference;
use crate::tr;
use crate::{
    error::AppError,
    marketplace::{Coordinate, MarketplaceSource, clawhub, validate_reference},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallTarget {
    Archive(String),
    Github(GithubReference),
}

pub async fn resolve(coordinate: &Coordinate) -> Result<InstallTarget, AppError> {
    if coordinate.source != MarketplaceSource::Clawhub {
        return Err(AppError::clawhub_install_unsupported(
            tr!("clawhub.install_requires_coordinate"),
        ));
    }
    coordinate.validate()?;
    let detail = match clawhub::detail(coordinate).await? {
        clawhub::Detail::Native(detail) => detail,
        clawhub::Detail::Alias(_) => {
            return Err(AppError::clawhub_install_unsupported(
                tr!("clawhub.skills_sh_alias"),
            ));
        }
    };
    if let Some(version) = detail.latest_version.or_else(|| {
        detail
            .versions
            .first()
            .map(|version| version.version.clone())
    }) {
        validate_reference(MarketplaceSource::Clawhub, &version)?;
        return Ok(InstallTarget::Archive(version));
    }
    let reference = detail.resolved_reference.ok_or_else(|| {
        AppError::clawhub_install_unsupported(tr!("clawhub.no_installable_version"))
    })?;
    let content_hash = reference.content_hash.ok_or_else(|| {
        AppError::clawhub_install_unsupported(tr!("clawhub.resolve_missing_content_fingerprint"))
    })?;
    validate_reference(MarketplaceSource::Clawhub, &reference.commit)?;
    Ok(InstallTarget::Github(GithubReference {
        repo: reference.repo,
        path: reference.path,
        commit: reference.commit,
        content_hash,
    }))
}
