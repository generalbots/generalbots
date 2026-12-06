//! Process-wide budgets and small in-process memories (#3252 follow-up).
//!
//! Kept apart from the orchestration so each piece is testable on its own:
//!
//! * [`RateLimiter`] — the per-user sliding window;
//! * [`SuggestionCache`] — short-lived answers keyed by intent + context;
//! * [`ShapeMemory`] — the completion shape a model last needed, so a
//!   reasoning-only gateway is probed once, not on every request;
//! * [`Deadline`] — one shared request budget across every provider attempt.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use super::errors::AiSuggestError;
use super::provider::CompletionShape;

/// Whole-request provider budget (#3252 follow-up).
///
/// A reasoning model on the live gateway needs ~10–15 s per call, and the
/// structured→plain fallback plus the repair retry may need two of those; 25 s
/// expired before the fallback finished. 60 s covers the realistic path and
/// still bounds the endpoint. It is a single deadline shared by every attempt,
/// not a per-call timeout.
pub(crate) const REQUEST_TIMEOUT: Duration = Duration::from_secs(60);
/// Provider calls one user may spend inside [`RATE_LIMIT_WINDOW`].
pub(crate) const RATE_LIMIT_CALLS: u32 = 5;
/// The limiter's sliding window.
pub(crate) const RATE_LIMIT_WINDOW: Duration = Duration::from_secs(60);
/// How long a model answer stays cacheable for the same intent + context.
pub(crate) const CACHE_TTL: Duration = Duration::from_secs(600);
/// Answers kept in the in-process cache.
pub(crate) const CACHE_CAPACITY: usize = 32;
/// Models remembered in [`ShapeMemory`].
pub(crate) const SHAPE_MEMORY_CAPACITY: usize = 32;

/// Locks a mutex without panicking on a poisoned lock: the data is plain
/// bookkeeping, so a previous panic cannot leave it inconsistent.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    match mutex.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// Sliding-window limiter, per user, in process.
#[derive(Debug)]
pub(crate) struct RateLimiter {
    limit: u32,
    window: Duration,
    entries: Mutex<HashMap<uuid::Uuid, Vec<Instant>>>,
}

impl RateLimiter {
    pub(crate) fn new(limit: u32, window: Duration) -> Self {
        Self {
            limit,
            window,
            entries: Mutex::new(HashMap::new()),
        }
    }

    /// Records one attempt. `Err` carries the seconds until the window frees a
    /// slot; `Ok` carries the number of calls left.
    pub(crate) fn check(&self, user_id: uuid::Uuid, now: Instant) -> Result<u32, u64> {
        let mut entries = lock(&self.entries);
        let window = self.window;
        let hits = entries.entry(user_id).or_default();
        hits.retain(|at| now.duration_since(*at) < window);
        if hits.len() as u32 >= self.limit {
            let oldest = hits.first().copied().unwrap_or(now);
            let remaining = window.saturating_sub(now.duration_since(oldest));
            return Err(remaining.as_secs().max(1));
        }
        hits.push(now);
        Ok((self.limit - hits.len() as u32).max(0))
    }
}

#[derive(Debug, Clone)]
struct CacheEntry {
    stored_at: Instant,
    raw: String,
}

/// Bounded, short-lived cache keyed by intent + workspace context.
#[derive(Debug)]
pub(crate) struct SuggestionCache {
    ttl: Duration,
    capacity: usize,
    entries: Mutex<HashMap<u64, CacheEntry>>,
}

impl SuggestionCache {
    pub(crate) fn new(ttl: Duration, capacity: usize) -> Self {
        Self {
            ttl,
            capacity: capacity.max(1),
            entries: Mutex::new(HashMap::new()),
        }
    }

    pub(crate) fn get(&self, key: u64, now: Instant) -> Option<String> {
        let mut entries = lock(&self.entries);
        let entry = entries.get(&key)?;
        if now.duration_since(entry.stored_at) >= self.ttl {
            entries.remove(&key);
            return None;
        }
        Some(entry.raw.clone())
    }

    pub(crate) fn put(&self, key: u64, raw: &str, now: Instant) {
        let mut entries = lock(&self.entries);
        if entries.len() >= self.capacity && !entries.contains_key(&key) {
            if let Some(oldest) = entries
                .iter()
                .min_by_key(|(_, entry)| entry.stored_at)
                .map(|(key, _)| *key)
            {
                entries.remove(&oldest);
            }
        }
        entries.insert(
            key,
            CacheEntry {
                stored_at: now,
                raw: raw.to_string(),
            },
        );
    }
}

/// Remembers, per model id, which completion shape that model last needed.
///
/// The live gateway answers a reasoning model with an empty `content` in
/// structured mode; once observed, starting in [`CompletionShape::Plain`] makes
/// the common path a single call. Bounded and in-process: a restart only costs
/// one extra probe per model.
#[derive(Debug)]
pub(crate) struct ShapeMemory {
    capacity: usize,
    entries: Mutex<HashMap<String, CompletionShape>>,
}

impl ShapeMemory {
    pub(crate) fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            entries: Mutex::new(HashMap::new()),
        }
    }

    /// Shape to try first for this model (structured until learned otherwise).
    pub(crate) fn preferred(&self, model: &str) -> CompletionShape {
        match lock(&self.entries).get(model) {
            Some(shape) => *shape,
            None => CompletionShape::Structured,
        }
    }

    /// Records the shape that worked (or failed) for this model.
    pub(crate) fn remember(&self, model: &str, shape: CompletionShape) {
        let mut entries = lock(&self.entries);
        if !entries.contains_key(model) && entries.len() >= self.capacity {
            if let Some(oldest) = entries.keys().next().cloned() {
                entries.remove(&oldest);
            }
        }
        entries.insert(model.to_string(), shape);
    }
}

/// One shared budget for every provider call of a request.
pub(crate) struct Deadline {
    expires: Instant,
    budget: Duration,
}

impl Deadline {
    pub(crate) fn new(budget: Duration) -> Self {
        Self {
            expires: Instant::now() + budget,
            budget,
        }
    }

    /// Time left for the next attempt; an expired budget is the typed timeout
    /// carrying the **real** budget, not the leftover.
    pub(crate) fn remaining(&self) -> Result<Duration, AiSuggestError> {
        let now = Instant::now();
        if now >= self.expires {
            return Err(AiSuggestError::Timeout {
                seconds: self.budget.as_secs(),
            });
        }
        Ok(self.expires - now)
    }
}
