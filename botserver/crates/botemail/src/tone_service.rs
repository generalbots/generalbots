//! Application service for the reviewable tone edit (#3485).
//!
//! The model only ever receives the editable prose: quotes, signatures, links,
//! addresses and factual values are placeholders by then. When no model is
//! configured, or the call fails, the deterministic offline rewriter answers so
//! the review card still works — it is never auto-applied.

use std::sync::Arc;

use axum::http::StatusCode;

use crate::models::AppState;
use crate::tone_edit::{
    draft_version, looks_sensitive, mask_protected, offline_rewrite, word_diff, Tone,
};
use crate::types::{RefineDraftRequest, RefineDraftResponse};

/// A tone edit is refused when the organisation switched it off, or when the
/// draft carries sensitive material the sender did not acknowledge.
pub enum Refusal {
    Disabled,
    SensitiveMaterial,
}

impl Refusal {
    pub fn status(&self) -> StatusCode {
        match self {
            Self::Disabled => StatusCode::FORBIDDEN,
            Self::SensitiveMaterial => StatusCode::UNPROCESSABLE_ENTITY,
        }
    }
}

fn tone_edits_enabled(state: &Arc<AppState>) -> bool {
    (state.secrets_provider)("email-tone-edits")
        .map(|value| !value.trim().eq_ignore_ascii_case("false"))
        .unwrap_or(true)
}

fn ai_allowed(state: &Arc<AppState>) -> bool {
    (state.secrets_provider)("email-tone-ai")
        .map(|value| !value.trim().eq_ignore_ascii_case("false"))
        .unwrap_or(true)
}

fn llm_configured() -> bool {
    std::env::var("BOT_EMAIL_LLM_URL")
        .map(|url| !url.trim().is_empty())
        .unwrap_or(false)
}

pub async fn rewrite(
    state: &Arc<AppState>,
    request: RefineDraftRequest,
) -> Result<RefineDraftResponse, Refusal> {
    if !tone_edits_enabled(state) {
        return Err(Refusal::Disabled);
    }
    if looks_sensitive(&request.draft) && !request.confirm_sensitive {
        return Err(Refusal::SensitiveMaterial);
    }
    let tone = Tone::parse(request.tone.as_deref().unwrap_or("neutral"));
    let scope = request.scope.as_deref().unwrap_or("newest").to_string();
    let masked = mask_protected(&request.draft);
    let ai_available = ai_allowed(state) && llm_configured();

    let mut used_ai = false;
    let mut rewritten = String::new();
    if ai_available {
        let instruction = request
            .instruction
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| tone.instruction());
        match call_llm(&masked.masked, tone, instruction).await {
            Ok(candidate) if plausible(&masked.masked, &candidate) => {
                rewritten = candidate;
                used_ai = true;
            }
            Ok(_) => log::warn!("Tone edit candidate rejected: implausible length or content"),
            Err(error) => log::warn!("Tone edit model unavailable, using offline rewrite: {error}"),
        }
    }
    if !used_ai {
        rewritten = offline_rewrite(tone, &masked.masked);
    }

    let after = masked.restore(&rewritten);
    let before = request.draft.clone();
    let diff = word_diff(&before, &after);
    let unchanged = before == after;
    Ok(RefineDraftResponse {
        draft: after.clone(),
        before: before.clone(),
        after,
        tone: tone.as_str().to_string(),
        scope,
        diff,
        protected: masked.summary(),
        sensitive: looks_sensitive(&before),
        used_ai,
        ai_available,
        unchanged,
        draft_version: draft_version(&before),
    })
}

/// A model answer that drops the placeholders or explodes in length is not a
/// rewrite of this draft; the offline path is safer.
fn plausible(source: &str, candidate: &str) -> bool {
    if candidate.trim().is_empty() {
        return false;
    }
    if candidate.len() > source.len().saturating_mul(3).max(400) {
        return false;
    }
    let placeholders: Vec<&str> = source
        .split("[[GB")
        .skip(1)
        .filter_map(|part| part.split("]]").next())
        .collect();
    placeholders
        .iter()
        .all(|marker| candidate.contains(&format!("[[GB{marker}]]")))
}

async fn call_llm(text: &str, tone: Tone, instruction: &str) -> Result<String, String> {
    let llm_url = std::env::var("BOT_EMAIL_LLM_URL")
        .ok()
        .filter(|url| !url.trim().is_empty())
        .ok_or_else(|| "no LLM URL".to_string())?;
    let model = std::env::var("BOT_EMAIL_LLM_MODEL").unwrap_or_else(|_| "default".to_string());
    let system = "You rewrite an e-mail draft. Never infer personality, emotions or mental \
                  health. Never add facts, promises, recipients or links. Keep every \
                  placeholder such as [[GB0]] exactly where it is. Return only the draft.";
    let prompt = format!("Tone: {}.\n{}\nDraft:\n{text}", tone.as_str(), instruction);
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(|error| error.to_string())?;
    let response = client
        .post(&llm_url)
        .header("Content-Type", "application/json")
        .json(&serde_json::json!({
            "model": model,
            "messages": [
                {"role": "system", "content": system},
                {"role": "user", "content": prompt}
            ],
            "max_tokens": 800,
            "temperature": 0.2,
        }))
        .send()
        .await
        .map_err(|error| error.to_string())?;
    let status = response.status();
    let raw = response.text().await.map_err(|error| error.to_string())?;
    if !status.is_success() {
        return Err(format!("model answered {status}"));
    }
    if let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) {
        if let Some(content) = value
            .get("choices")
            .and_then(|choices| choices.get(0))
            .and_then(|choice| choice.get("message"))
            .and_then(|message| message.get("content"))
            .and_then(|content| content.as_str())
        {
            return Ok(content.trim().to_string());
        }
    }
    Ok(raw.trim().to_string())
}
