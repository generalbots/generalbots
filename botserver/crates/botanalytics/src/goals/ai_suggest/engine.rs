//! The suggestion engine (#3252): rate limit, cache, timeout, repair retry.
//!
//! One orchestrator serves both the HTTP handler and the tests:
//!
//! 1. the per-user limiter decides whether the endpoint may answer at all
//!    (a cache hit is cheap but still rate-limited, so the endpoint cannot be
//!    used as a free oracle);
//! 2. an intent/context hash answers from the short-lived cache when possible;
//! 3. the provider is called inside the request budget;
//! 4. a rejected answer gets exactly one repair retry, then the typed
//!    `ai_invalid_output` refusal — never a silent fallback to the old
//!    hard-coded template;
//! 5. the answer is validated, de-duplicated, ranked and returned as a draft.
//!
//! Nothing is written to the database on any path: applying a suggestion is a
//! separate, explicit `POST /api/goals/objectives` (+ key results) by the
//! caller.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use super::contract::{interpret, Interpreted};
use super::errors::AiSuggestError;
use super::prompt::{build_prompt, repair_prompt, PromptContext};
use super::provider::{ProviderFailure, SuggestionProvider};

/// Budget of one provider call.
pub(crate) const REQUEST_TIMEOUT: Duration = Duration::from_secs(25);
/// Provider calls one user may spend inside [`RATE_LIMIT_WINDOW`].
pub(crate) const RATE_LIMIT_CALLS: u32 = 5;
/// The limiter's sliding window.
pub(crate) const RATE_LIMIT_WINDOW: Duration = Duration::from_secs(60);
/// How long a model answer stays cacheable for the same intent + context.
pub(crate) const CACHE_TTL: Duration = Duration::from_secs(600);
/// Answers kept in the in-process cache.
pub(crate) const CACHE_CAPACITY: usize = 32;

/// Locks a mutex without panicking on a poisoned lock: the data is a plain
/// counter, so a previous panic cannot leave it inconsistent.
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

    fn get(&self, key: u64, now: Instant) -> Option<String> {
        let mut entries = lock(&self.entries);
        let entry = entries.get(&key)?;
        if now.duration_since(entry.stored_at) >= self.ttl {
            entries.remove(&key);
            return None;
        }
        Some(entry.raw.clone())
    }

    fn put(&self, key: u64, raw: &str, now: Instant) {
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

/// Stable hash of everything that shapes the prompt. Two identical requests in
/// the TTL window share one provider call.
fn request_key(context: &PromptContext<'_>, model: &str) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    context.org_id.hash(&mut hasher);
    context.branch_id.hash(&mut hasher);
    context.period.hash(&mut hasher);
    context.role.hash(&mut hasher);
    context.department.hash(&mut hasher);
    context.intent.hash(&mut hasher);
    model.hash(&mut hasher);
    for objective in &context.existing.objectives {
        objective.title.hash(&mut hasher);
        objective.period.hash(&mut hasher);
        objective.status.hash(&mut hasher);
    }
    for key_result in &context.existing.key_results {
        key_result.title.hash(&mut hasher);
        key_result.target.to_bits().hash(&mut hasher);
        key_result.unit.hash(&mut hasher);
    }
    hasher.finish()
}

/// The dry-run answer of one request.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct SuggestOutcome {
    pub suggestions: Vec<super::AISuggestion>,
    pub duplicates_filtered: usize,
    pub cached: bool,
}

async fn call(
    provider: &dyn SuggestionProvider,
    prompt: &super::provider::Prompt,
    timeout: Duration,
) -> Result<String, AiSuggestError> {
    match tokio::time::timeout(timeout, provider.complete(prompt)).await {
        Err(_) => Err(AiSuggestError::Timeout {
            seconds: timeout.as_secs(),
        }),
        Ok(Err(ProviderFailure::HttpStatus(status))) => Err(AiSuggestError::ProviderError {
            status: Some(status),
        }),
        Ok(Err(ProviderFailure::Transport(_))) => {
            Err(AiSuggestError::ProviderError { status: None })
        }
        Ok(Err(ProviderFailure::EmptyBody)) => Err(AiSuggestError::InvalidOutput {
            reason: "empty_response",
            attempts: 1,
        }),
        Ok(Ok(text)) => Ok(text),
    }
}

async fn fetch(
    provider: &dyn SuggestionProvider,
    context: &PromptContext<'_>,
    timeout: Duration,
    limit: usize,
) -> Result<(String, Interpreted), AiSuggestError> {
    let prompt = build_prompt(context);
    let first = call(provider, &prompt, timeout).await?;
    match interpret(&first, context.existing, provider.model_id(), limit) {
        Ok(interpreted) => Ok((first, interpreted)),
        Err(rejected) => {
            log::info!(
                "goals ai suggest: answer rejected reason={} attempts=1 retrying",
                rejected.reason()
            );
            let repair = repair_prompt(&prompt, &first, rejected.reason());
            let second = call(provider, &repair, timeout).await?;
            match interpret(&second, context.existing, provider.model_id(), limit) {
                Ok(interpreted) => Ok((second, interpreted)),
                Err(rejected_again) => Err(AiSuggestError::InvalidOutput {
                    reason: rejected_again.reason(),
                    attempts: 2,
                }),
            }
        }
    }
}

/// Runs the whole pipeline and returns a draft. Persists nothing.
pub(crate) async fn suggest(
    provider: &dyn SuggestionProvider,
    cache: &SuggestionCache,
    limiter: &RateLimiter,
    user_id: uuid::Uuid,
    context: &PromptContext<'_>,
    timeout: Duration,
    limit: usize,
    now: Instant,
) -> Result<SuggestOutcome, AiSuggestError> {
    limiter
        .check(user_id, now)
        .map_err(|retry_after_seconds| AiSuggestError::RateLimited {
            retry_after_seconds,
        })?;

    let key = request_key(context, provider.model_id());
    if let Some(raw) = cache.get(key, now) {
        // A stale/invalid cached answer is ignored, not surfaced: the caller
        // gets a fresh model answer instead of a surprising error.
        if let Ok(interpreted) = interpret(&raw, context.existing, provider.model_id(), limit) {
            return Ok(SuggestOutcome {
                suggestions: interpreted.suggestions,
                duplicates_filtered: interpreted.duplicates_filtered,
                cached: true,
            });
        }
    }

    let (raw, interpreted) = fetch(provider, context, timeout, limit).await?;
    cache.put(key, &raw, now);
    Ok(SuggestOutcome {
        suggestions: interpreted.suggestions,
        duplicates_filtered: interpreted.duplicates_filtered,
        cached: false,
    })
}
