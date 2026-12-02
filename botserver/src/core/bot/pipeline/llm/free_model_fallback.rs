//! Self-healing fallback for the free model tier.
//!
//! When the free-tier gateway returns a 404 / "requested model not found",
//! or a free model stalls, this module fetches the gateway's public model
//! list, picks a replacement from the same company as the default model and
//! updates the Vault config so the next attempt (and all future turns) use
//! the new model.

use std::sync::Arc;
use std::time::Duration;

use botcore::shared::state::AppState;

use botsettings::free_model_health::{mark_bad, recently_bad, FREE_MODEL_PREFERRED};
use botsettings::model_config::{FREE_ENDPOINT, FREE_MODEL, FREE_PROVIDER};

/// Returns `true` when the error detail looks like a free-model 404.
pub fn is_free_model_404(detail: &str) -> bool {
    let lower = detail.to_lowercase();
    (lower.contains("404") || lower.contains("requested model") || lower.contains("not found"))
        && lower.contains(":free")
}

/// Returns `true` when the error detail is a free-model first-output stall.
pub fn is_free_model_stall(detail: &str) -> bool {
    detail.starts_with(super::free_stall::STALL_MARKER)
}

/// Outcome of a free-model fallback attempt.
pub enum FallbackResult {
    /// The configured model now differs from the one that failed (a
    /// replacement was persisted, here or by another turn); the caller
    /// should retry, which reads the configured model again.
    Replaced,
    /// No replacement found; the caller should send the refusal.
    Unavailable,
    /// The error is not a free-model 404; the caller continues normally.
    NotApplicable,
}

/// Process-wide record of the last replacement time, used to prevent
/// infinite replacement loops (e.g. when the picked model also 404s).
static LAST_REPLACEMENT: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);

/// Sessions that retried with the configured model recently: one such retry
/// per session within the cooldown, so a turn whose own choice keeps
/// stalling cannot loop.
static CONFIGURED_RETRIES: std::sync::Mutex<Vec<(String, std::time::Instant)>> =
    std::sync::Mutex::new(Vec::new());

/// Minimum interval between two replacements (seconds).
const REPLACEMENT_COOLDOWN_SECS: u64 = 60;

/// Vault path of the central LLM configuration.
const CENTRAL_LLM_PATH: &str = "gbo/llm";

/// The company part of a model id (`nvidia` in `nvidia/model:free`).
pub fn vendor_of(id: &str) -> &str {
    id.split_once('/').map_or("", |(vendor, _)| vendor)
}

/// True when `id` comes from the same company as the default free model,
/// which the free-model notice names.
pub fn same_vendor_as_default(id: &str) -> bool {
    let vendor = vendor_of(id);
    !vendor.is_empty() && vendor.eq_ignore_ascii_case(vendor_of(FREE_MODEL))
}

/// Pure decision: should we attempt a replacement?
/// Returns `false` when the picked model equals the one that just failed,
/// or when a replacement happened less than `cooldown_secs` ago.
pub fn should_replace(
    current_model: &str,
    picked_model: &str,
    secs_since_last: Option<u64>,
    cooldown_secs: u64,
) -> bool {
    if current_model == picked_model {
        return false;
    }
    match secs_since_last {
        Some(s) if s < cooldown_secs => false,
        _ => true,
    }
}

/// Pure decision: retry with the model configured now instead of picking
/// one? Only when it differs from the model that failed, has not failed
/// recently, comes from the default company, and this session has not
/// already retried this way within the cooldown.
pub fn retry_configured(
    current_model: &str,
    configured: Option<&str>,
    excluded: &[String],
    session_retried_recently: bool,
) -> bool {
    match configured.map(str::trim) {
        Some(c) if !c.is_empty() => {
            c != current_model
                && !excluded.iter().any(|bad| bad.as_str() == c)
                && same_vendor_as_default(c)
                && !session_retried_recently
        }
        _ => false,
    }
}

/// Top-level entry point called from the stream loop on any error.
/// Checks whether this is a free-model 404 or stall and, if so, tries to heal
/// it with a model that has not failed recently.
pub async fn try_replace_if_free(
    state: &Arc<AppState>,
    engine_type: Option<&str>,
    detail: &str,
    current_model: &str,
    session_id: &str,
) -> FallbackResult {
    if engine_type != Some(botsettings::usage_engine::ENGINE_FREE)
        || !(is_free_model_404(detail) || is_free_model_stall(detail))
    {
        return FallbackResult::NotApplicable;
    }
    mark_bad(current_model);
    let excluded = recently_bad();
    let configured = configured_model().await;
    if retry_configured(
        current_model,
        configured.as_deref(),
        &excluded,
        session_retried_recently(session_id),
    ) {
        log::info!("[free_fallback] retrying with the configured model");
        note_configured_retry(session_id);
        return FallbackResult::Replaced;
    }
    // Cooldown: prevent replacement loops.
    let secs_since = LAST_REPLACEMENT
        .lock()
        .ok()
        .and_then(|g| g.map(|t| t.elapsed().as_secs()));
    match pick_free_model(&excluded).await {
        Some(replacement) => {
            if !should_replace(
                current_model,
                &replacement,
                secs_since,
                REPLACEMENT_COOLDOWN_SECS,
            ) {
                log::warn!("[free_fallback] replacement blocked (same model or cooldown)");
                return FallbackResult::Unavailable;
            }
            log::info!("[free_fallback] replacing model with {replacement}");
            if let Ok(mut g) = LAST_REPLACEMENT.lock() {
                *g = Some(std::time::Instant::now());
            }
            apply_replacement(state, &replacement).await;
            FallbackResult::Replaced
        }
        None => FallbackResult::Unavailable,
    }
}

/// The model stored in the central Vault configuration now.
async fn configured_model() -> Option<String> {
    let secrets = botcoresecrets::SecretsManager::get_clone().ok()?;
    let central: std::collections::HashMap<String, String> =
        match secrets.get_secret(CENTRAL_LLM_PATH).await {
            Ok(map) => map,
            Err(e) => {
                log::debug!("[free_fallback] configured model not readable: {e}");
                return None;
            }
        };
    central.get("model").cloned()
}

fn session_retried_recently(session_id: &str) -> bool {
    match CONFIGURED_RETRIES.lock() {
        Ok(mut list) => {
            list.retain(|(_, at)| at.elapsed().as_secs() < REPLACEMENT_COOLDOWN_SECS);
            list.iter().any(|(id, _)| id.as_str() == session_id)
        }
        Err(e) => {
            log::warn!("[free_fallback] retry record unavailable: {e}");
            true
        }
    }
}

fn note_configured_retry(session_id: &str) {
    match CONFIGURED_RETRIES.lock() {
        Ok(mut list) => list.push((session_id.to_string(), std::time::Instant::now())),
        Err(e) => log::warn!("[free_fallback] retry record unavailable: {e}"),
    }
}

/// Fetches the gateway model list (no key, no user data), picks a free
/// general-purpose model and returns its id.  Returns `None` when the
/// list cannot be read or has no suitable free model outside `excluded`.
pub async fn pick_free_model(excluded: &[String]) -> Option<String> {
    let models_url = format!(
        "{}/models",
        FREE_ENDPOINT.trim_end_matches("/chat/completions")
    );
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(20))
        .build()
        .ok()?;
    let resp = client.get(&models_url).send().await.ok()?;
    if !resp.status().is_success() {
        log::warn!("[free_fallback] model list HTTP {}", resp.status());
        return None;
    }
    let body: serde_json::Value = resp.json().await.ok()?;
    let data = body.get("data")?.as_array()?;
    pick_from_list(data, excluded)
}

/// Pure picker: given the `data` array from the gateway, return the best
/// free general-purpose model id.
///
/// Selection rules:
/// 1. `isFree` is true (or the id ends in `:free`).
/// 2. Same company as the default free model (the notice names it).
/// 3. Skip auto-routers (may rotate through unavailable models).
/// 4. Exclude reasoning-only, code-only, vision-only and preview ids while
///    another candidate exists.
/// 5. Prefer `FREE_MODEL_PREFERRED` in order; fall back to the largest
///    `context_length`.
/// 6. Never pick an id in `excluded` (models that failed recently).
pub fn pick_from_list(data: &[serde_json::Value], excluded: &[String]) -> Option<String> {
    let mut candidates: Vec<(&str, i64)> = Vec::new();
    for entry in data {
        let id = entry.get("id")?.as_str()?;
        if excluded.iter().any(|bad| bad.as_str() == id) || !same_vendor_as_default(id) {
            continue;
        }
        let is_free = entry
            .get("isFree")
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
            || id.ends_with(":free")
            || id.contains("/free");
        if !is_free {
            continue;
        }
        // Skip auto-routers (they may rotate through unavailable models).
        if id.contains("auto") {
            continue;
        }
        let ctx = entry
            .get("context_length")
            .and_then(|v| v.as_i64())
            .unwrap_or(0);
        candidates.push((id, ctx));
    }
    if candidates.is_empty() {
        return None;
    }
    // Deprioritise reasoning-only, code-only, vision-specific and preview.
    let dominated = |id: &str| -> bool {
        let lower = id.to_lowercase();
        lower.contains("reasoning")
            || lower.contains("code")
            || lower.contains("preview")
            || lower.contains("experimental")
            || lower.contains("-vl")
            || lower.contains("nano")
    };
    let good: Vec<_> = candidates.iter().filter(|(id, _)| !dominated(id)).collect();
    if good.is_empty() {
        return candidates
            .iter()
            .max_by_key(|(_, ctx)| *ctx)
            .map(|(id, _)| id.to_string());
    }
    for pref in FREE_MODEL_PREFERRED {
        if good.iter().any(|(id, _)| *id == *pref) {
            return Some(pref.to_string());
        }
    }
    good.into_iter()
        .max_by_key(|(_, ctx)| *ctx)
        .map(|(id, _)| id.to_string())
}

/// Updates the Vault config so the next turn (and future turns) use the
/// replacement model.  The endpoint and provider stay the same.
pub async fn apply_replacement(_state: &Arc<AppState>, new_model: &str) {
    use botcoresecrets::SecretsManager;
    let Ok(secrets) = SecretsManager::get_clone() else {
        return;
    };

    // Central map (`gbo/llm`).
    let mut central: std::collections::HashMap<String, String> = secrets
        .get_secret(CENTRAL_LLM_PATH)
        .await
        .unwrap_or_else(|e| { log::debug!("using default for central vault secret: {e}"); Default::default() });
    central.insert("model".into(), new_model.to_string());
    central.insert("provider".into(), FREE_PROVIDER.into());
    if let Err(e) = secrets.put_secret(CENTRAL_LLM_PATH, central).await {
        log::error!("[free_fallback] vault write failed: {e}");
        return;
    }
    // Per-bot mirror.
    let nil = uuid::Uuid::nil();
    let bot_path = format!("gbo/{nil}/{nil}/{nil}");
    let mut per_bot: std::collections::HashMap<String, String> =
        secrets.get_secret(&bot_path).await.unwrap_or_else(|e| {
            log::debug!("using default for per-bot vault secret: {e}");
            Default::default()
        });
    per_bot.insert("llm-model".into(), new_model.to_string());
    per_bot.insert("llm-provider".into(), FREE_PROVIDER.into());
    if let Err(write_err) = secrets.put_secret(&bot_path, per_bot).await {
        log::debug!("per-bot vault write failed: {write_err}");
    }

    log::info!("[free_fallback] model replaced: {new_model}");
}

#[cfg(test)]
#[path = "free_model_fallback_tests.rs"]
mod tests;
