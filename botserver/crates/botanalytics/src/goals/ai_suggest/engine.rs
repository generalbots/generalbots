//! The suggestion engine (#3252): rate limit, cache, timeout, repair retry.
//!
//! One orchestrator serves both the HTTP handler and the tests:
//!
//! 1. the per-user limiter decides whether the endpoint may answer at all
//!    (a cache hit is cheap but still rate-limited, so the endpoint cannot be
//!    used as a free oracle);
//! 2. an intent/context hash answers from the short-lived cache when possible;
//! 3. the provider is called inside one shared request budget — the structured
//!    attempt, the plain fallback and the repair retry all spend from the same
//!    60 s, they do not each get a fresh one;
//! 4. a rejected answer gets exactly one repair retry, then the typed
//!    `ai_invalid_output` refusal — never a silent fallback to the old
//!    hard-coded template;
//! 5. a model that once answered reasoning-only (empty structured `content`) is
//!    remembered and starts in plain shape next time, so the common path is a
//!    single call;
//! 6. the answer is validated, de-duplicated, ranked and returned as a draft.
//!
//! Nothing is written to the database on any path: applying a suggestion is a
//! separate, explicit `POST /api/goals/objectives` (+ key results) by the
//! caller.

use std::hash::{Hash, Hasher};
use std::time::{Duration, Instant};

use super::budget::{Deadline, RateLimiter, ShapeMemory, SuggestionCache};
use super::contract::{interpret, Interpreted};
use super::errors::AiSuggestError;
use super::prompt::{build_prompt, repair_prompt, PromptContext};
use super::provider::{CompletionShape, ProviderFailure, SuggestionProvider};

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

fn empty_response() -> AiSuggestError {
    AiSuggestError::InvalidOutput {
        reason: "empty_response",
        attempts: 2,
    }
}

/// Why one provider call produced no text, split so the engine can retry the
/// *shape* (empty answer) apart from a real provider failure (refuse now).
enum CallFailure {
    Provider(AiSuggestError),
    Empty,
}

async fn call(
    provider: &dyn SuggestionProvider,
    prompt: &super::provider::Prompt,
    shape: CompletionShape,
    remaining: Duration,
    budget: Duration,
) -> Result<String, CallFailure> {
    match tokio::time::timeout(remaining, provider.complete(prompt, shape)).await {
        Err(_) => Err(CallFailure::Provider(AiSuggestError::Timeout {
            seconds: budget.as_secs(),
        })),
        Ok(Err(ProviderFailure::HttpStatus(status))) => {
            Err(CallFailure::Provider(AiSuggestError::ProviderError {
                status: Some(status),
            }))
        }
        Ok(Err(ProviderFailure::ErrorPayload(status))) => {
            Err(CallFailure::Provider(AiSuggestError::ProviderError {
                status: Some(status),
            }))
        }
        Ok(Err(ProviderFailure::Transport(_))) => {
            Err(CallFailure::Provider(AiSuggestError::ProviderError {
                status: None,
            }))
        }
        Ok(Err(ProviderFailure::EmptyBody)) => Err(CallFailure::Empty),
        Ok(Ok(text)) if text.trim().is_empty() => Err(CallFailure::Empty),
        Ok(Ok(text)) => Ok(text),
    }
}

/// One attempt with the requested shape, mapping an empty answer to `None` so
/// the caller can decide whether another shape is worth trying.
async fn attempt(
    provider: &dyn SuggestionProvider,
    prompt: &super::provider::Prompt,
    shape: CompletionShape,
    remaining: Duration,
    budget: Duration,
) -> Result<Option<String>, AiSuggestError> {
    match call(provider, prompt, shape, remaining, budget).await {
        Ok(text) => Ok(Some(text)),
        Err(CallFailure::Empty) => Ok(None),
        Err(CallFailure::Provider(error)) => Err(error),
    }
}

/// Fetches the model answer and interprets it inside one shared deadline.
///
/// The first shape is the one [`ShapeMemory`] learned for this model
/// (structured by default). An empty answer is retried once in the other shape;
/// a contract rejection uses the repair retry, also in plain shape. Only "no
/// text after both shapes" is `empty_response`.
async fn fetch(
    provider: &dyn SuggestionProvider,
    context: &PromptContext<'_>,
    shapes: &ShapeMemory,
    budget: Duration,
    limit: usize,
) -> Result<(String, Interpreted), AiSuggestError> {
    let deadline = Deadline::new(budget);
    let prompt = build_prompt(context);
    let model = provider.model_id().to_string();
    let preferred = shapes.preferred(&model);

    let first = match attempt(provider, &prompt, preferred, deadline.remaining()?, budget).await? {
        Some(text) => text,
        None => match preferred {
            CompletionShape::Structured => {
                log::info!(
                    "goals ai suggest: structured completion empty; retrying without response_format"
                );
                match attempt(
                    provider,
                    &prompt,
                    CompletionShape::Plain,
                    deadline.remaining()?,
                    budget,
                )
                .await?
                {
                    Some(text) => {
                        shapes.remember(&model, CompletionShape::Plain);
                        text
                    }
                    None => return Err(empty_response()),
                }
            }
            CompletionShape::Plain => {
                // The remembered shape produced nothing: the gateway may have
                // changed, so probe the structured mode once more.
                log::info!(
                    "goals ai suggest: remembered plain shape empty; retrying with response_format"
                );
                match attempt(
                    provider,
                    &prompt,
                    CompletionShape::Structured,
                    deadline.remaining()?,
                    budget,
                )
                .await?
                {
                    Some(text) => {
                        shapes.remember(&model, CompletionShape::Structured);
                        text
                    }
                    None => return Err(empty_response()),
                }
            }
        },
    };

    match interpret(&first, context.existing, provider.model_id(), limit) {
        Ok(interpreted) => Ok((first, interpreted)),
        Err(rejected) => {
            log::info!(
                "goals ai suggest: answer rejected reason={} attempts=1 retrying",
                rejected.reason()
            );
            let repair = repair_prompt(&prompt, &first, rejected.reason());
            let second = attempt(
                provider,
                &repair,
                CompletionShape::Plain,
                deadline.remaining()?,
                budget,
            )
            .await?;
            let second = match second {
                Some(text) => text,
                None => return Err(empty_response()),
            };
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
    shapes: &ShapeMemory,
    user_id: uuid::Uuid,
    context: &PromptContext<'_>,
    budget: Duration,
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

    let (raw, interpreted) = fetch(provider, context, shapes, budget, limit).await?;
    cache.put(key, &raw, now);
    Ok(SuggestOutcome {
        suggestions: interpreted.suggestions,
        duplicates_filtered: interpreted.duplicates_filtered,
        cached: false,
    })
}
