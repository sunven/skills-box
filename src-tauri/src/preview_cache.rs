//! Bounded, TTL-expiring preview cache shared by two-phase preview → confirm flows.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};

pub(crate) enum TakeResult<T> {
    Fresh(T),
    Expired,
    Missing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EvictionPolicy {
    ClearAll,
    EvictOldest,
}

pub(crate) struct PreviewCache<T> {
    entries: Mutex<HashMap<String, (T, u64)>>,
    ttl_ms: Option<u64>,
    max_entries: usize,
    eviction: EvictionPolicy,
}

impl<T> PreviewCache<T> {
    pub(crate) fn new(ttl_ms: u64, max_entries: usize) -> Self {
        Self::with_policy(Some(ttl_ms), max_entries, EvictionPolicy::ClearAll)
    }

    pub(crate) fn new_evict_oldest(ttl_ms: u64, max_entries: usize) -> Self {
        Self::with_policy(Some(ttl_ms), max_entries, EvictionPolicy::EvictOldest)
    }

    pub(crate) fn bounded(max_entries: usize) -> Self {
        Self::with_policy(None, max_entries, EvictionPolicy::ClearAll)
    }

    fn with_policy(ttl_ms: Option<u64>, max_entries: usize, eviction: EvictionPolicy) -> Self {
        Self {
            entries: Mutex::new(HashMap::new()),
            ttl_ms,
            max_entries,
            eviction,
        }
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<String, (T, u64)>> {
        self.entries
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    fn is_fresh(&self, created_at: u64, now_ms: u64) -> bool {
        self.ttl_ms
            .is_none_or(|ttl| now_ms.saturating_sub(created_at) < ttl)
    }

    fn is_within_inclusive(&self, created_at: u64, now_ms: u64) -> bool {
        self.ttl_ms
            .is_none_or(|ttl| now_ms.saturating_sub(created_at) <= ttl)
    }

    pub(crate) fn insert_at(&self, id: String, value: T, created_at: u64, now_ms: u64) {
        let mut cache = self.lock();
        if let Some(ttl) = self.ttl_ms {
            cache.retain(|_, (_, ts)| now_ms.saturating_sub(*ts) < ttl);
        }
        if cache.len() >= self.max_entries {
            match self.eviction {
                EvictionPolicy::ClearAll => cache.clear(),
                EvictionPolicy::EvictOldest => {
                    if !cache.contains_key(&id)
                        && let Some(oldest) = cache
                            .iter()
                            .min_by_key(|(_, (_, ts))| *ts)
                            .map(|(key, _)| key.clone())
                    {
                        cache.remove(&oldest);
                    }
                }
            }
        }
        cache.insert(id, (value, created_at));
    }

    pub(crate) fn insert(&self, id: String, value: T, created_at: u64) {
        self.insert_at(id, value, created_at, crate::time::now_ms());
    }

    pub(crate) fn insert_now(&self, id: String, value: T, now_ms: u64) {
        self.insert_at(id, value, now_ms, now_ms);
    }

    pub(crate) fn replace(&self, id: String, value: T, created_at: u64) {
        self.lock().insert(id, (value, created_at));
    }

    pub(crate) fn retain_where(&self, mut predicate: impl FnMut(&str, &T) -> bool) {
        self.lock().retain(|key, (value, _)| predicate(key, value));
    }

    pub(crate) fn get_fresh_at(&self, id: &str, now_ms: u64) -> Option<T>
    where
        T: Clone,
    {
        self.lock()
            .get(id)
            .filter(|(_, ts)| self.is_within_inclusive(*ts, now_ms))
            .map(|(value, _)| value.clone())
    }

    pub(crate) fn get_fresh_strict(&self, id: &str) -> Option<T>
    where
        T: Clone,
    {
        let now_ms = crate::time::now_ms();
        self.lock()
            .get(id)
            .filter(|(_, ts)| self.is_fresh(*ts, now_ms))
            .map(|(value, _)| value.clone())
    }

    pub(crate) fn get_fresh(&self, id: &str) -> Option<T>
    where
        T: Clone,
    {
        self.get_fresh_at(id, crate::time::now_ms())
    }

    pub(crate) fn take_at(&self, id: &str, now_ms: u64) -> TakeResult<T> {
        let Some((value, ts)) = self.lock().remove(id) else {
            return TakeResult::Missing;
        };
        if self.is_within_inclusive(ts, now_ms) {
            TakeResult::Fresh(value)
        } else {
            TakeResult::Expired
        }
    }

    pub(crate) fn remove(&self, id: &str) -> Option<T> {
        self.lock().remove(id).map(|(value, _)| value)
    }
}
