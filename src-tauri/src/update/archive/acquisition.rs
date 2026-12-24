//! Source archive acquisition shared only within one Check attempt.

use std::collections::BTreeMap;
use std::sync::Arc;

use futures::FutureExt;
use futures::future::{BoxFuture, Shared};
use tokio::sync::Mutex;

use super::{ArchiveClient, ArchiveError, ArchiveLimits, CommitArchiveCache, SourceArchive};
use crate::error::AppError;
use crate::tr;
use crate::update::Clock;
use crate::update::cache::is_fresh;

type Acquisition = Shared<BoxFuture<'static, Result<AcquiredArchive, AcquisitionFailure>>>;
type CommitAcquisition = Shared<BoxFuture<'static, Result<AcquiredArchive, ArchiveError>>>;

pub(crate) struct SourceArchives {
    client: Arc<dyn ArchiveClient>,
    cache: CommitArchiveCache,
    clock: Arc<dyn Clock>,
    cache_ttl_ms: u64,
    limits: ArchiveLimits,
    acquisitions: Mutex<BTreeMap<String, Acquisition>>,
    commit_acquisitions: Mutex<BTreeMap<String, CommitAcquisition>>,
}

#[derive(Debug, Clone)]
pub(crate) struct AcquiredArchive {
    pub archive: Arc<SourceArchive>,
    pub fetched_at_epoch_ms: u64,
    pub cached: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct AcquisitionFailure {
    pub error: AppError,
    pub previous_fetched_at: Option<u64>,
}

impl SourceArchives {
    pub(crate) fn new(
        client: Arc<dyn ArchiveClient>,
        cache: CommitArchiveCache,
        clock: Arc<dyn Clock>,
        cache_ttl_ms: u64,
        limits: ArchiveLimits,
    ) -> Self {
        Self {
            client,
            cache,
            clock,
            cache_ttl_ms,
            limits,
            acquisitions: Mutex::new(BTreeMap::new()),
            commit_acquisitions: Mutex::new(BTreeMap::new()),
        }
    }

    /// Fetch the archive for an already-resolved immutable commit.
    ///
    /// Unlike [`Self::acquire`], commit-keyed payloads never expire by age: the
    /// commit SHA already names immutable content. Used by Update target
    /// preparation, never by read-only Update check.
    pub(crate) async fn acquire_commit(
        &self,
        source: &str,
        commit: &str,
    ) -> Result<AcquiredArchive, ArchiveError> {
        let (acquisition, reused) = {
            let mut acquisitions = self.commit_acquisitions.lock().await;
            let key = format!("{}:{commit}", self.client.cache_namespace(source));
            if let Some(acquisition) = acquisitions.get(&key) {
                (acquisition.clone(), true)
            } else {
                let acquisition =
                    self.commit_acquisition(source.to_string(), commit.to_string());
                acquisitions.insert(key, acquisition.clone());
                (acquisition, false)
            }
        };
        acquisition.await.map(|mut acquired| {
            acquired.cached |= reused;
            acquired
        })
    }

    fn commit_acquisition(&self, source: String, commit: String) -> CommitAcquisition {
        let client = Arc::clone(&self.client);
        let cache = self.cache.namespaced(self.client.cache_namespace(&source));
        let clock = Arc::clone(&self.clock);
        let limits = self.limits;
        async move {
            let cache_read = cache.clone();
            let commit_read = commit.clone();
            let cached = tokio::task::spawn_blocking(move || cache_read.load(&commit_read, limits))
                .await
                .ok()
                .flatten();
            if let Some(cached) = cached {
                return Ok(AcquiredArchive {
                    archive: Arc::new(cached.archive),
                    fetched_at_epoch_ms: cached.fetched_at_epoch_ms,
                    cached: true,
                });
            }
            let now = clock.now_epoch_ms();
            let raw = client
                .download_archive(&source, &commit)
                .await
                .map_err(ArchiveError::from)?;
            if raw.len() as u64 > limits.max_compressed_bytes {
                return Err(ArchiveError::TooLarge {
                    detail: tr!("update.archive.acquired_size", size = raw.len()),
                });
            }
            let cache_store = cache.clone();
            let commit_store = commit.clone();
            let archive = tokio::task::spawn_blocking(move || {
                let archive = SourceArchive::from_tar_gz(&raw, limits)?;
                let _ = cache_store.store(&commit_store, &raw, now);
                Ok::<_, ArchiveError>(archive)
            })
            .await
            .map_err(|error| ArchiveError::Invalid {
                detail: error.to_string(),
            })??;
            Ok(AcquiredArchive {
                archive: Arc::new(archive),
                fetched_at_epoch_ms: now,
                cached: false,
            })
        }
        .boxed()
        .shared()
    }

    pub(crate) async fn acquire(
        &self,
        source: &str,
        reference: Option<&str>,
    ) -> Result<AcquiredArchive, AcquisitionFailure> {
        let commit = self
            .client
            .latest_commit(source, reference)
            .await
            .map_err(|error| AcquisitionFailure {
                error: error.to_app_error(),
                previous_fetched_at: None,
            })?;
        let (acquisition, reused) = {
            let mut acquisitions = self.acquisitions.lock().await;
            let key = format!("{}:{commit}", self.client.cache_namespace(source));
            if let Some(acquisition) = acquisitions.get(&key) {
                (acquisition.clone(), true)
            } else {
                let acquisition = self.acquisition(source.to_string(), commit.clone());
                acquisitions.insert(key, acquisition.clone());
                (acquisition, false)
            }
        };
        acquisition.await.map(|mut acquired| {
            acquired.cached |= reused;
            acquired
        })
    }

    fn acquisition(&self, source: String, commit: String) -> Acquisition {
        // Capture dependencies, not this module: the map owns the future and
        // must release it when the Check attempt ends, without a holding cycle.
        let client = Arc::clone(&self.client);
        let cache = self.cache.namespaced(self.client.cache_namespace(&source));
        let clock = Arc::clone(&self.clock);
        let cache_ttl_ms = self.cache_ttl_ms;
        let limits = self.limits;
        async move {
            let mut previous_fetched_at = cache.fetched_at(&commit);
            if let Some(fetched_at) = previous_fetched_at
                && is_fresh(fetched_at, clock.now_epoch_ms(), cache_ttl_ms)
            {
                let cache_read = cache.clone();
                let commit_read = commit.clone();
                let cached =
                    tokio::task::spawn_blocking(move || cache_read.load(&commit_read, limits))
                        .await
                        .ok()
                        .flatten();
                if let Some(cached) = cached {
                    return Ok(AcquiredArchive {
                        archive: Arc::new(cached.archive),
                        fetched_at_epoch_ms: cached.fetched_at_epoch_ms,
                        cached: true,
                    });
                }
                // Fresh metadata with an unreadable payload is not a hit.
                previous_fetched_at = None;
            }
            let now = clock.now_epoch_ms();
            let result = async {
                let raw = client
                    .download_archive(&source, &commit)
                    .await
                    .map_err(ArchiveError::from)?;
                if raw.len() as u64 > limits.max_compressed_bytes {
                    return Err(ArchiveError::TooLarge {
                        detail: tr!("update.archive.acquired_size", size = raw.len()),
                    });
                }
                let cache_store = cache.clone();
                let commit_store = commit.clone();
                let archive = tokio::task::spawn_blocking(move || {
                    let archive = SourceArchive::from_tar_gz(&raw, limits)?;
                    // Persistence failure cannot invalidate a parsed archive.
                    let _ = cache_store.store(&commit_store, &raw, now);
                    Ok::<_, ArchiveError>(archive)
                })
                .await
                .map_err(|error| ArchiveError::Invalid {
                    detail: error.to_string(),
                })??;
                Ok::<_, ArchiveError>(archive)
            }
            .await;
            match result {
                Ok(archive) => Ok(AcquiredArchive {
                    archive: Arc::new(archive),
                    fetched_at_epoch_ms: now,
                    cached: false,
                }),
                Err(error) => Err(AcquisitionFailure {
                    error: error.to_app_error(),
                    previous_fetched_at,
                }),
            }
        }
        .boxed()
        .shared()
    }
}

#[cfg(test)]
mod tests;
