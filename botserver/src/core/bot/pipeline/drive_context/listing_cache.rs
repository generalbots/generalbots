//! #3282 — the bounded, single-flight listing cache behind Drive grounding.
//!
//! One listing per bucket+prefix used to live for a minute in an unbounded
//! `HashMap`, and every turn that arrived on the expiry boundary listed the
//! same prefix again. Under a busy bot with a large tree that is both unbounded
//! memory and an object-store stampede. This cache adds the missing contract:
//!
//! * **bounded:** an entry count and a retained-byte cap, evicted least
//!   recently used first; a listing bigger than the whole cap is used once and
//!   not retained, so one huge tenant tree cannot flush the cache for everybody;
//! * **single-flight:** concurrent cold lookups of one key share a single
//!   listing — the leader fetches, the followers wait and read what it stored;
//! * **staggered expiry:** each key lives `ttl - hash(key) % jitter`, so the
//!   entries stored in one burst do not all die on the same second;
//! * **typed counters** (hit, miss, coalesced, evicted, expired, oversized,
//!   failures, fetch latency) for the grounding log line.
//!
//! The cache still stores the raw bucket view only. Ownership is decided per
//! call by [`crate::core::bot::artifact_scope::KeyScope`] (#3278), so a shared
//! entry can never widen what a caller sees.

use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::future::Future;
use std::hash::{Hash, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde::Serialize;
use tokio::sync::Mutex as AsyncMutex;

use super::IndexedDoc;

/// Caps of one listing cache. Tests build small ones; the process cache uses
/// [`CacheLimits::default`].
#[derive(Clone, Copy, Debug)]
pub(super) struct CacheLimits {
    /// Entries kept at most.
    pub max_entries: usize,
    /// Retained listing bytes kept at most.
    pub max_bytes: usize,
    /// Nominal lifetime of an entry.
    pub ttl: Duration,
    /// How far expiry may be pulled forward, per key, to stagger a burst.
    pub jitter: Duration,
}

impl Default for CacheLimits {
    fn default() -> Self {
        Self {
            max_entries: 128,
            max_bytes: 12 * 1024 * 1024,
            ttl: Duration::from_secs(60),
            jitter: Duration::from_secs(20),
        }
    }
}

/// One cached listing plus what eviction needs to know about it.
struct Entry {
    docs: Arc<Vec<IndexedDoc>>,
    bytes: usize,
    last_used: Instant,
    expires_at: Instant,
}

#[derive(Default)]
struct State {
    entries: HashMap<String, Entry>,
    /// One gate per key: holders of it are `get_or_fetch` calls of that key.
    gates: HashMap<String, Arc<AsyncMutex<()>>>,
    bytes: usize,
}

#[derive(Default)]
struct Counters {
    hit: AtomicU64,
    miss: AtomicU64,
    coalesced: AtomicU64,
    evicted: AtomicU64,
    expired: AtomicU64,
    oversized: AtomicU64,
    fetch: AtomicU64,
    failed: AtomicU64,
    fetch_micros: AtomicU64,
    fetch_micros_max: AtomicU64,
}

/// Typed counters of the listing cache, logged once per grounding turn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub(super) struct ListingCacheMetrics {
    pub entries: usize,
    pub bytes: usize,
    /// Lookups answered by a warm entry.
    pub hit: u64,
    /// Cold lookups (every one of them, coalesced or not).
    pub miss: u64,
    /// Cold lookups that waited for an in-flight listing instead of listing.
    pub coalesced: u64,
    pub evicted: u64,
    pub expired: u64,
    /// Listings too large to retain.
    pub oversized: u64,
    pub fetch: u64,
    pub failed: u64,
    pub fetch_ms_avg: u64,
    pub fetch_ms_max: u64,
}

impl ListingCacheMetrics {
    /// One log-friendly line; the field names are the metric names.
    #[must_use]
    pub(super) fn log_line(&self) -> String {
        let ListingCacheMetrics {
            entries,
            bytes,
            hit,
            miss,
            coalesced,
            evicted,
            expired,
            oversized,
            fetch,
            failed,
            fetch_ms_avg,
            fetch_ms_max,
        } = *self;
        format!(
            "hits={hit} misses={miss} coalesced={coalesced} evicted={evicted} \
             expired={expired} oversized={oversized} entries={entries} bytes={bytes} \
             fetches={fetch} failed={failed} fetch_ms_avg={fetch_ms_avg} \
             fetch_ms_max={fetch_ms_max}"
        )
    }
}

/// Approximate retained bytes of one listing: the cache key plus the key and
/// relative path of every document, with one `String` of bookkeeping each.
fn retained_bytes(key: &str, docs: &[IndexedDoc]) -> usize {
    const DOC_OVERHEAD: usize = 2 * std::mem::size_of::<String>();
    key.len()
        + docs
            .iter()
            .map(|doc| doc.key.len() + doc.relative.len() + DOC_OVERHEAD)
            .sum::<usize>()
}

/// Bucket+prefix listings, bounded and coalesced per key.
pub(super) struct ListingCache {
    limits: CacheLimits,
    state: Mutex<State>,
    counters: Counters,
}

impl Default for ListingCache {
    fn default() -> Self {
        Self::new(CacheLimits::default())
    }
}

impl ListingCache {
    pub(super) fn new(limits: CacheLimits) -> Self {
        Self {
            limits,
            state: Mutex::new(State::default()),
            counters: Counters::default(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    /// Staggered lifetime of `key`: `ttl - hash(key) % (jitter + 1)`. Derived
    /// from the key, not from a clock or an RNG, so it is stable per entry and
    /// spreads a burst of inserts over the whole jitter window.
    fn ttl_for(&self, key: &str) -> Duration {
        let spread = self.limits.jitter.as_millis() as u64;
        if spread == 0 {
            return self.limits.ttl;
        }
        let mut hasher = DefaultHasher::new();
        key.hash(&mut hasher);
        let offset = hasher.finish() % (spread + 1);
        self.limits
            .ttl
            .saturating_sub(Duration::from_millis(offset))
    }

    /// A warm entry, or `None` when the key is unknown or expired. Expired
    /// entries are dropped here so a stale listing never lingers in the memory
    /// bound after its lifetime.
    fn fresh(&self, key: &str) -> Option<Arc<Vec<IndexedDoc>>> {
        let now = Instant::now();
        let mut state = self.lock();
        let expired = state
            .entries
            .get(key)
            .is_some_and(|entry| now >= entry.expires_at);
        if expired {
            if let Some(old) = state.entries.remove(key) {
                state.bytes = state.bytes.saturating_sub(old.bytes);
            }
            self.counters.expired.fetch_add(1, Ordering::Relaxed);
            return None;
        }
        match state.entries.get_mut(key) {
            Some(entry) => {
                entry.last_used = now;
                Some(entry.docs.clone())
            }
            None => None,
        }
    }

    /// The listing of `key`, from the cache or from `fetch`. Concurrent callers
    /// of one cold key share a single `fetch`; a failed fetch yields no
    /// documents and is not cached, so a store outage costs one request per
    /// turn instead of hiding the tree behind a negative entry.
    pub(super) async fn get_or_fetch<F, Fut>(&self, key: &str, fetch: F) -> Arc<Vec<IndexedDoc>>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<Vec<IndexedDoc>, String>>,
    {
        if let Some(docs) = self.fresh(key) {
            self.counters.hit.fetch_add(1, Ordering::Relaxed);
            return docs;
        }
        self.counters.miss.fetch_add(1, Ordering::Relaxed);
        let gate = self.gate(key);
        let guard = gate.lock().await;
        // The leader may have finished between our miss and this gate: read
        // what it stored instead of listing the same prefix again.
        if let Some(docs) = self.fresh(key) {
            self.counters.coalesced.fetch_add(1, Ordering::Relaxed);
            drop(guard);
            self.release_gate(key, &gate);
            return docs;
        }
        let started = Instant::now();
        let outcome = fetch().await;
        self.record_fetch(started.elapsed());
        let docs = match outcome {
            Ok(listed) => {
                let docs = Arc::new(listed);
                self.insert(key, docs.clone());
                docs
            }
            Err(e) => {
                self.counters.failed.fetch_add(1, Ordering::Relaxed);
                log::info!("drive context: listing {key} failed: {e}");
                Arc::new(Vec::new())
            }
        };
        drop(guard);
        self.release_gate(key, &gate);
        docs
    }

    /// Stores `docs` under `key` and restores both caps. A listing that alone
    /// exceeds the byte cap is reported and dropped instead of evicting the
    /// whole cache for one oversized tree.
    fn insert(&self, key: &str, docs: Arc<Vec<IndexedDoc>>) {
        let bytes = retained_bytes(key, &docs);
        if self.limits.max_entries == 0 || bytes > self.limits.max_bytes {
            self.counters.oversized.fetch_add(1, Ordering::Relaxed);
            return;
        }
        let now = Instant::now();
        let mut state = self.lock();
        if let Some(old) = state.entries.remove(key) {
            state.bytes = state.bytes.saturating_sub(old.bytes);
        }
        state.bytes += bytes;
        state.entries.insert(
            key.to_string(),
            Entry {
                docs,
                bytes,
                last_used: now,
                expires_at: now + self.ttl_for(key),
            },
        );
        self.enforce(&mut state, now);
    }

    /// Drops expired entries, then the least recently used ones, until the
    /// entry and byte caps hold again.
    fn enforce(&self, state: &mut State, now: Instant) {
        let expired: Vec<String> = state
            .entries
            .iter()
            .filter(|(_, entry)| now >= entry.expires_at)
            .map(|(key, _)| key.clone())
            .collect();
        for key in expired {
            if let Some(old) = state.entries.remove(&key) {
                state.bytes = state.bytes.saturating_sub(old.bytes);
                self.counters.expired.fetch_add(1, Ordering::Relaxed);
            }
        }
        while state.entries.len() > self.limits.max_entries || state.bytes > self.limits.max_bytes {
            let victim = state
                .entries
                .iter()
                .min_by_key(|(_, entry)| entry.last_used)
                .map(|(key, _)| key.clone());
            let victim = match victim {
                Some(key) => key,
                None => break,
            };
            if let Some(old) = state.entries.remove(&victim) {
                state.bytes = state.bytes.saturating_sub(old.bytes);
                self.counters.evicted.fetch_add(1, Ordering::Relaxed);
            }
        }
    }

    fn gate(&self, key: &str) -> Arc<AsyncMutex<()>> {
        let mut state = self.lock();
        match state.gates.get(key) {
            Some(gate) => gate.clone(),
            None => {
                let gate = Arc::new(AsyncMutex::new(()));
                state.gates.insert(key.to_string(), gate.clone());
                gate
            }
        }
    }

    /// Forgets an idle gate, so the gate map tracks live keys only instead of
    /// every prefix the process has ever listed. Holding the state lock means
    /// nobody else can clone the gate meanwhile, so a refcount of two (the map
    /// plus this caller) proves the entry is the last holder.
    fn release_gate(&self, key: &str, gate: &Arc<AsyncMutex<()>>) {
        let mut state = self.lock();
        if Arc::strong_count(gate) == 2 {
            state.gates.remove(key);
        }
    }

    fn record_fetch(&self, elapsed: Duration) {
        let micros = elapsed.as_micros().min(u128::from(u64::MAX)) as u64;
        self.counters.fetch.fetch_add(1, Ordering::Relaxed);
        self.counters
            .fetch_micros
            .fetch_add(micros, Ordering::Relaxed);
        self.counters
            .fetch_micros_max
            .fetch_max(micros, Ordering::Relaxed);
    }

    #[must_use]
    pub(super) fn metrics(&self) -> ListingCacheMetrics {
        let state = self.lock();
        let fetch = self.counters.fetch.load(Ordering::Relaxed);
        let micros = self.counters.fetch_micros.load(Ordering::Relaxed);
        let load = |counter: &AtomicU64| counter.load(Ordering::Relaxed);
        ListingCacheMetrics {
            entries: state.entries.len(),
            bytes: state.bytes,
            hit: load(&self.counters.hit),
            miss: load(&self.counters.miss),
            coalesced: load(&self.counters.coalesced),
            evicted: load(&self.counters.evicted),
            expired: load(&self.counters.expired),
            oversized: load(&self.counters.oversized),
            fetch,
            failed: load(&self.counters.failed),
            fetch_ms_avg: micros.checked_div(fetch).unwrap_or(0) / 1_000,
            fetch_ms_max: self.counters.fetch_micros_max.load(Ordering::Relaxed) / 1_000,
        }
    }
}

#[cfg(test)]
#[path = "listing_cache_tests.rs"]
mod tests;
