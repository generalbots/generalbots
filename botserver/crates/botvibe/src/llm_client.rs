//! Shared plain chat-completion helper for the Vibe AI-OS modules
//! (#1171 planner, #1172 agent API, #1173 mixture-of-agents, #1175
//! browser memory, #1185 proactivity). Performs non-streaming completions
//! against any OpenAI-compatible endpoint so every module speaks the same
//! LLM dialect instead of re-implementing HTTP calls.

use serde_json::Value;

#[derive(Debug, Clone)]
pub struct LlmSettings {
    pub url: String,
    pub model: String,
    pub key: String,
}

/// Resolve LLM settings: explicit request overrides first, then **Settings →
/// Model** (`gbo/llm`: `url` / `model` / `openai_key`). #3243 — the
/// `LLM_URL`/`LLM_MODEL`/`LLM_KEY` environment fallbacks are gone, so a
/// production run without env vars still gets the stored choice.
pub fn resolve_llm(
    override_url: Option<&str>,
    override_model: Option<&str>,
    override_key: Option<&str>,
) -> LlmSettings {
    let settings = botcore::config::ModelSettings::load();
    let url = non_empty(override_url).unwrap_or(settings.url);
    let model = non_empty(override_model)
        .or_else(|| non_empty(Some(settings.model.as_str())))
        .unwrap_or_else(|| "gpt-5.6-sol".to_string());
    let key = non_empty(override_key).unwrap_or(settings.key);
    LlmSettings { url, model, key }
}

fn non_empty(value: Option<&str>) -> Option<String> {
    value
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

/// Non-streaming completion text plus provider-reported token usage when
/// present.
pub struct ChatCompletion {
    pub content: String,
    pub usage: Option<(u32, u32)>,
}

/// Runs a single non-streaming chat completion and returns the assistant
/// text. Errors are strings so callers can surface them in API responses
/// without panicking (security directive: no unwrap in production paths).
pub async fn chat_completion(
    settings: &LlmSettings,
    system: &str,
    prompt: &str,
) -> Result<String, String> {
    chat_completion_with_usage(settings, system, prompt)
        .await
        .map(|completion| completion.content)
}

/// Same completion as [`chat_completion`], preserving provider usage so a
/// caller that meters budget (Vibe planner, #4515) can account for it.
pub async fn chat_completion_with_usage(
    settings: &LlmSettings,
    system: &str,
    prompt: &str,
) -> Result<ChatCompletion, String> {
    if settings.url.is_empty() {
        return Err("no LLM URL configured in Settings > Model".to_string());
    }
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(120))
        .user_agent("VibeAgent/1.0")
        .build()
        .map_err(|e| format!("http client: {e}"))?;
    let body = serde_json::json!({
        "model": settings.model,
        "messages": [
            {"role": "system", "content": system},
            {"role": "user", "content": prompt}
        ],
        "temperature": 0.3,
        // Reasoning models (e.g. nvidia/nemotron-3-*) spend tokens on an
        // internal `reasoning_content` field BEFORE producing `content`; a
        // small budget leaves content empty/truncated and the reasoning pass
        // alone can exceed any sane scaffold timeout. Structured extraction
        // does not need the reasoning pass — disable it (no-op for models
        // that do not know the flag).
        "max_tokens": 16384,
        "chat_template_kwargs": { "thinking": false },
    });
    let resp = client
        .post(&settings.url)
        .header("Authorization", format!("Bearer {}", settings.key))
        .header("Content-Type", "application/json")
        // Some OpenAI-compatible gateways route by a session id and reject
        // requests without it; other providers ignore the header.
        .header("x-opencode-session", uuid::Uuid::new_v4().to_string())
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("HTTP request failed: {e}"))?;
    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_else(|e| {
            log::warn!("LLM response body unreadable: {e}");
            String::new()
        });
        return Err(format!("LLM HTTP {status}: {text}"));
    }
    let json: Value = resp
        .json()
        .await
        .map_err(|e| format!("response json: {e}"))?;
    let usage = json.get("usage").map(|usage| {
        (
            usage
                .get("prompt_tokens")
                .and_then(Value::as_u64)
                .unwrap_or(0) as u32,
            usage
                .get("completion_tokens")
                .and_then(Value::as_u64)
                .unwrap_or(0) as u32,
        )
    });
    let message = &json["choices"][0]["message"];
    let mut content = message["content"].as_str().unwrap_or("").trim().to_string();
    if content.is_empty() {
        // Reasoning models can return the whole answer inside
        // `reasoning_content` (with the final result at the end); fall back
        // to it so extract_json can still find the payload.
        if let Some(reasoning) = message["reasoning_content"].as_str() {
            content = reasoning.trim().to_string();
        }
    }
    if content.is_empty() {
        return Err("LLM returned empty content".to_string());
    }
    Ok(ChatCompletion { content, usage })
}

/// Strips markdown fences and extracts the first `{...}` or `[...]` block
/// from an LLM answer so `serde_json` can parse it even when the model
/// wraps JSON in prose.
pub fn extract_json(raw: &str) -> String {
    let trimmed = raw.trim();
    for open in ['{', '['] {
        if let Some(start) = trimmed.find(open) {
            let rest = &trimmed[start..];
            if let Some(end) = rest.rfind(if open == '{' { '}' } else { ']' }) {
                let candidate = rest[..=end].to_string();
                if serde_json::from_str::<Value>(&candidate).is_ok() {
                    return candidate;
                }
            }
        }
    }
    trimmed.to_string()
}
