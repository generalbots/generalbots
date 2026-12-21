//! `POST /api/goals/ai/suggest` — real AI suggestions (#3252).
//!
//! Before this module the endpoint answered with one hard-coded template and
//! never called a model, which made the "AI Suggestions" button a lie. It now:
//!
//! * builds a bounded prompt from the caller's branch (period, existing
//!   objectives/key results, free-text focus) — never another tenant's data;
//! * calls the deployment's configured provider through [`provider`];
//! * validates the JSON contract, retries a rejection once, and refuses with a
//!   machine code when no provider is configured or the model stays unusable;
//! * returns a **dry-run draft**: one [`AISuggestion`] per proposal, stamped
//!   with its model id and a deterministic rank score. Applying a suggestion is
//!   the caller's explicit `POST /api/goals/objectives` (+ key results) — this
//!   endpoint writes nothing.
//!
//! Cost guards: one shared 60 s request budget (structured attempt, plain
//! fallback and repair retry all spend from it), five calls per user per
//! minute, and a ten-minute in-process cache keyed by intent + context. A model
//! observed answering reasoning-only is remembered and starts in plain shape on
//! the next request, so the common path is a single call. The prompt budget is
//! documented in [`prompt`].

mod budget;
mod context;
mod contract;
mod engine;
mod errors;
mod extract;
mod prompt;
mod provider;
mod validate;

use std::time::Instant;

use axum::body::Bytes;
use axum::http::header::CONTENT_TYPE;

use self::budget::{
    RateLimiter, ShapeMemory, SuggestionCache, CACHE_CAPACITY, CACHE_TTL, RATE_LIMIT_CALLS,
    RATE_LIMIT_WINDOW, REQUEST_TIMEOUT, SHAPE_MEMORY_CAPACITY,
};
use self::context::{load_existing, ExistingGoals};
use self::errors::AiSuggestError;
use self::prompt::{
    MAX_CONTEXT_CHARS, MAX_INTENT_CHARS, MAX_OUTPUT_TOKENS, MAX_PROMPT_CHARS, MAX_SUGGESTIONS,
};
use self::provider::{
    resolve_endpoint, ConfigGap, OpenAiCompatibleProvider, SuggestionProvider, VaultConfig,
};
use super::period_resolve::PeriodResolver;
use super::*;

/// The dry-run answer of the endpoint.
#[derive(Debug, Clone, Serialize)]
pub struct AISuggestResponse {
    /// Always `true`: the endpoint never creates an objective or key result.
    pub dry_run: bool,
    /// Whether this answer came from the short-lived cache.
    pub cached: bool,
    /// Model id that produced every suggestion (`source` repeats it per item).
    pub source: String,
    /// Provider family that answered.
    pub provider: String,
    /// Model identifier of the configured endpoint.
    pub model: String,
    /// Period the suggestions were generated for (resolved key).
    pub period: String,
    /// Suggestions dropped because the workspace already tracks them.
    pub duplicates_filtered: usize,
    /// The prompt/completion budget this call honoured.
    pub token_budget: AiTokenBudget,
    /// Ranked suggestions, highest confidence first.
    pub suggestions: Vec<AISuggestion>,
}

/// The budgets published with every answer, so a client can explain cost.
#[derive(Debug, Clone, Serialize)]
pub struct AiTokenBudget {
    /// Maximum characters of the free-text intent.
    pub intent_chars: usize,
    /// Maximum characters of the existing-goals summary.
    pub context_chars: usize,
    /// Hard cap of the user message.
    pub max_prompt_chars: usize,
    /// Completion tokens requested from the provider.
    pub max_output_tokens: u32,
}

/// The process-wide limiter (5 calls/minute/user).
fn rate_limiter() -> &'static RateLimiter {
    static LIMITER: std::sync::OnceLock<RateLimiter> = std::sync::OnceLock::new();
    LIMITER.get_or_init(|| RateLimiter::new(RATE_LIMIT_CALLS, RATE_LIMIT_WINDOW))
}

/// The process-wide answer cache (10 minutes, 32 entries).
fn suggestion_cache() -> &'static SuggestionCache {
    static CACHE: std::sync::OnceLock<SuggestionCache> = std::sync::OnceLock::new();
    CACHE.get_or_init(|| SuggestionCache::new(CACHE_TTL, CACHE_CAPACITY))
}

/// The process-wide learned completion shapes (32 models).
fn shape_memory() -> &'static ShapeMemory {
    static MEMORY: std::sync::OnceLock<ShapeMemory> = std::sync::OnceLock::new();
    MEMORY.get_or_init(|| ShapeMemory::new(SHAPE_MEMORY_CAPACITY))
}

fn is_json(headers: &axum::http::HeaderMap) -> bool {
    headers
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .map(|value| value.to_ascii_lowercase().contains("json"))
        .unwrap_or(false)
}

/// Reads the body, tolerating the empty POST the sidebar button sends.
fn decode_request(
    headers: &axum::http::HeaderMap,
    body: &[u8],
) -> Result<AISuggestRequest, AiSuggestError> {
    if body.iter().all(u8::is_ascii_whitespace) {
        return Ok(AISuggestRequest::default());
    }
    if is_json(headers) || body.first() == Some(&b'{') {
        return serde_json::from_slice(body).map_err(|_| AiSuggestError::InvalidRequest {
            reason: "invalid_json",
        });
    }
    // A plain HTMX form post carries no content type we trust; the only field
    // that matters (`context`) is accepted from a form body too.
    let pairs: Vec<(String, String)> =
        serde_urlencoded::from_bytes(body).map_err(|_| AiSuggestError::InvalidRequest {
            reason: "invalid_form",
        })?;
    let mut request = AISuggestRequest::default();
    for (key, value) in pairs {
        match key.as_str() {
            "context" | "intent" | "prompt" => request.context = value,
            "period" => request.period = Some(value),
            "role" => request.role = Some(value),
            "department" => request.department = Some(value),
            "limit" => request.limit = value.parse().ok(),
            _ => {}
        }
    }
    Ok(request)
}

/// `POST /api/goals/ai/suggest` — objective/key-result drafts from the LLM.
pub async fn ai_suggest(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    headers: axum::http::HeaderMap,
    body: Bytes,
) -> Result<Json<AISuggestResponse>, AiSuggestError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let request = decode_request(&headers, &body)?;
    let limit = request
        .limit
        .unwrap_or(MAX_SUGGESTIONS)
        .clamp(1, MAX_SUGGESTIONS);
    let intent = prompt::truncate(request.context.trim(), MAX_INTENT_CHARS);

    // One blocking read for the period and the branch summary. A failure here
    // degrades the prompt (no summary, request period) instead of refusing: the
    // suggestion itself does not depend on the database.
    let period_hint = request.period.clone();
    let context_pool = pool.clone();
    let context_task =
        tokio::task::spawn_blocking(move || -> Result<(String, ExistingGoals), GoalsError> {
            let mut conn = context_pool
                .get()
                .map_err(|error| GoalsError::Database(error.to_string()))?;
            let resolver = PeriodResolver::load(&mut conn, org_id, branch_id, Utc::now())?;
            let period = match period_hint
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
            {
                Some(hint) => resolver
                    .resolve_key(hint)
                    .unwrap_or_else(|| hint.to_string()),
                None => resolver.current().key,
            };
            let existing = load_existing(&mut conn, org_id, branch_id)?;
            Ok((period, existing))
        });
    let fallback_period = request
        .period
        .clone()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| "current".to_string());
    let (period, existing) = match context_task.await {
        Ok(Ok(value)) => value,
        Ok(Err(error)) => {
            log::warn!("goals ai suggest: context unavailable, prompting without summary: {error}");
            (fallback_period, ExistingGoals::default())
        }
        Err(error) => {
            log::warn!("goals ai suggest: context task failed: {error}");
            (fallback_period, ExistingGoals::default())
        }
    };

    // Resolve the deployment provider (Vault `gbo/llm`, tenant path, env). A
    // missing URL/model/key is a typed refusal, never the old fake list.
    let bot_id = bot_for_branch(&pool, branch_id);
    let entitlement_pool = pool.clone();
    let platform_entitled = tokio::task::spawn_blocking(move || {
        #[derive(diesel::QueryableByName)]
        struct EntitlementRow {
            #[diesel(sql_type = diesel::sql_types::Bool)]
            entitled: bool,
        }
        let Ok(mut conn) = entitlement_pool.get() else {
            return false;
        };
        diesel::sql_query(
            "SELECT EXISTS( \
                SELECT 1 FROM billing_recurring br \
                JOIN branches b ON b.id = br.branch_id \
                WHERE b.org_id = $1 \
                  AND br.status IN ('active', 'trialing') \
                  AND (br.end_date IS NULL OR br.end_date >= CURRENT_DATE) \
                  AND (lower(coalesce(br.description, '')) LIKE '%private%' \
                    OR lower(coalesce(br.description, '')) LIKE '%platform%' \
                    OR lower(coalesce(br.description, '')) LIKE '%managed%') \
            ) AS entitled",
        )
        .bind::<diesel::sql_types::Uuid, _>(org_id)
        .get_result::<EntitlementRow>(&mut conn)
        .map(|row| row.entitled)
        .unwrap_or(false)
    })
    .await
    .unwrap_or(false);
    let endpoint = tokio::task::spawn_blocking(move || {
        resolve_endpoint(&VaultConfig, org_id, branch_id, bot_id, platform_entitled)
    })
    .await
    .map_err(|error| {
        log::warn!("goals ai suggest: endpoint resolution failed: {error}");
        AiSuggestError::Internal {
            reason: "config_unavailable",
        }
    })?
    .map_err(|gap: ConfigGap| AiSuggestError::NotConfigured {
        reason: gap.reason(),
    })?;

    let provider = OpenAiCompatibleProvider::new(endpoint)?;
    let model = provider.model_id().to_string();
    let provider_id = provider.provider_id().to_string();

    let context = prompt::PromptContext {
        org_id,
        branch_id,
        period: &period,
        role: request.role.as_deref(),
        department: request.department.as_deref(),
        intent: &intent,
        existing: &existing,
    };
    let outcome = engine::suggest(
        &provider,
        suggestion_cache(),
        rate_limiter(),
        shape_memory(),
        user.user_id,
        &context,
        REQUEST_TIMEOUT,
        limit,
        Instant::now(),
    )
    .await?;

    Ok(Json(AISuggestResponse {
        dry_run: true,
        cached: outcome.cached,
        source: model.clone(),
        provider: provider_id,
        model,
        period,
        duplicates_filtered: outcome.duplicates_filtered,
        token_budget: AiTokenBudget {
            intent_chars: MAX_INTENT_CHARS,
            context_chars: MAX_CONTEXT_CHARS,
            max_prompt_chars: MAX_PROMPT_CHARS,
            max_output_tokens: MAX_OUTPUT_TOKENS,
        },
        suggestions: outcome.suggestions,
    }))
}

#[cfg(test)]
mod test_support;
#[cfg(test)]
mod tests_budget;
#[cfg(test)]
mod tests_contract;
#[cfg(test)]
mod tests_engine;
#[cfg(test)]
mod tests_prompt;
#[cfg(test)]
mod tests_provider;
