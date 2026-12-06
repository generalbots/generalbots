//! The LLM seam of the AI suggestion endpoint (#3252).
//!
//! Two pieces live here:
//!
//! * [`resolve_endpoint`] reads the deployment's LLM settings through the same
//!   secret-store chain the chat pipeline uses — the tenant-wide Vault path
//!   `gbo/llm` (`url` / `model` / `openai_key`, the platform's single source of
//!   truth), then the per-tenant path `gbo/{org}/{branch}/{bot}`
//!   (`llm-url` / `llm-model` / `llm-key`), then the documented environment
//!   override (`LLM_URL` / `LLM_MODEL` / `LLM_KEY`).
//! * [`SuggestionProvider`] is the call the generator makes. The production
//!   implementation speaks the OpenAI-compatible `POST <url>` chat-completions
//!   wire contract — the dialect every OpenAI-compatible provider tier of the
//!   chat pipeline (OpenAI, DeepInfra, Cerebras, Fireworks, Together,
//!   OpenRouter, Requesty and a local llama.cpp) speaks. Tests pass a fake
//!   implementation, so no test ever spends a real model call.
//!
//! Completion shapes: the first call asks for structured JSON
//! (`response_format: {"type":"json_object"}`). Some gateways either reject
//! that mode or answer with an empty `content` while the text sits in
//! `reasoning_content`; [`read_completion`] accepts both fields, and the engine
//! retries once with [`CompletionShape::Plain`] when the structured answer is
//! genuinely empty. `empty_response` therefore means "nothing usable after both
//! shapes", not "this gateway does not know response_format".

use std::collections::HashMap;
use std::time::Duration;

use async_trait::async_trait;

use super::errors::AiSuggestError;

/// The two-message prompt a provider call carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prompt {
    pub system: String,
    pub user: String,
}

/// How the completion is requested.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompletionShape {
    /// Structured JSON mode: sends `response_format: {"type":"json_object"}`.
    Structured,
    /// Plain completion: no `response_format`, the prompt carries the schema.
    Plain,
}

/// Why a provider call produced no text.
///
/// The variants deliberately carry no body: a provider body can echo the
/// prompt, and the prompt holds the tenant's intent text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProviderFailure {
    /// The request never completed (DNS, TLS, connection reset, ...).
    Transport(&'static str),
    /// The provider answered with a non-success status.
    HttpStatus(u16),
    /// The provider answered `2xx` with an error envelope (`{"error": ...}`),
    /// as some gateways do instead of a non-2xx status.
    ErrorPayload(u16),
    /// The provider answered `2xx`, but with no assistant text in any field.
    EmptyBody,
}

impl std::fmt::Display for ProviderFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Transport(reason) => write!(formatter, "transport error ({reason})"),
            Self::HttpStatus(status) => write!(formatter, "provider status {status}"),
            Self::ErrorPayload(status) => write!(formatter, "provider error payload ({status})"),
            Self::EmptyBody => formatter.write_str("empty assistant body"),
        }
    }
}

/// The text-completion seam.
#[async_trait]
pub trait SuggestionProvider: Send + Sync + std::fmt::Debug {
    /// Model id stamped on every suggestion (`source`).
    fn model_id(&self) -> &str;

    /// Provider family, published with the response so a client can explain
    /// which backend answered.
    fn provider_id(&self) -> &str;

    /// One non-streaming completion in the requested shape.
    async fn complete(
        &self,
        prompt: &Prompt,
        shape: CompletionShape,
    ) -> Result<String, ProviderFailure>;
}

/// Resolved LLM endpoint. `Debug` is manual so the key never reaches a log.
#[derive(Clone, PartialEq, Eq)]
pub struct LlmEndpoint {
    pub url: String,
    pub model: String,
    pub key: String,
}

impl std::fmt::Debug for LlmEndpoint {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("LlmEndpoint")
            .field("url", &self.url)
            .field("model", &self.model)
            .field("key", &if self.key.is_empty() { "unset" } else { "set" })
            .finish()
    }
}

/// The field that prevents a call, named as a machine label.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigGap {
    Url,
    Model,
    Key,
}

impl ConfigGap {
    /// Label published in the `ai_not_configured` refusal.
    pub(crate) fn reason(self) -> &'static str {
        match self {
            Self::Url => "url_missing",
            Self::Model => "model_missing",
            Self::Key => "key_missing",
        }
    }
}

/// Where the LLM settings come from. Production reads environment + Vault;
/// tests inject an in-memory source so neither is touched.
pub(crate) trait LlmConfigSource {
    /// Read one environment variable, trimmed, empty as `None`.
    fn env(&self, name: &str) -> Option<String>;
    /// Read all fields of one Vault path, `None` when Vault is unavailable.
    fn vault(&self, path: &str) -> Option<HashMap<String, String>>;
}

/// The tenant-wide LLM secret (`url` / `model` / `openai_key`).
const CENTRAL_LLM_PATH: &str = "gbo/llm";

fn pick(
    source: &dyn LlmConfigSource,
    env_name: &str,
    central: Option<&HashMap<String, String>>,
    central_field: &str,
    tenant: Option<&HashMap<String, String>>,
    tenant_field: &str,
) -> Option<String> {
    let non_empty = |value: &str| {
        let trimmed = value.trim();
        (!trimmed.is_empty()).then(|| trimmed.to_string())
    };
    source
        .env(env_name)
        .and_then(|value| non_empty(&value))
        .or_else(|| {
            central
                .and_then(|fields| fields.get(central_field))
                .and_then(|value| non_empty(value))
        })
        .or_else(|| {
            tenant
                .and_then(|fields| fields.get(tenant_field))
                .and_then(|value| non_empty(value))
        })
}

/// Resolves the endpoint for one tenant.
///
/// `org_id`/`branch_id`/`bot_id` only build the Vault path; they never travel
/// in the prompt as anything but opaque ids.
pub(crate) fn resolve_endpoint(
    source: &dyn LlmConfigSource,
    org_id: uuid::Uuid,
    branch_id: uuid::Uuid,
    bot_id: uuid::Uuid,
) -> Result<LlmEndpoint, ConfigGap> {
    let tenant_path = format!("gbo/{org_id}/{branch_id}/{bot_id}");
    let central = source.vault(CENTRAL_LLM_PATH);
    let tenant = if tenant_path == CENTRAL_LLM_PATH {
        None
    } else {
        source.vault(&tenant_path)
    };

    let url = pick(
        source,
        "LLM_URL",
        central.as_ref(),
        "url",
        tenant.as_ref(),
        "llm-url",
    )
    .ok_or(ConfigGap::Url)?;
    let model = pick(
        source,
        "LLM_MODEL",
        central.as_ref(),
        "model",
        tenant.as_ref(),
        "llm-model",
    )
    .ok_or(ConfigGap::Model)?;
    let key = pick(
        source,
        "LLM_KEY",
        central.as_ref(),
        "openai_key",
        tenant.as_ref(),
        "llm-key",
    )
    .unwrap_or_default();

    // A loopback endpoint (local llama.cpp, an on-device runtime) needs no key;
    // every remote endpoint does. Refusing here keeps "no key configured" a
    // typed answer instead of a 401 from the provider.
    if key.is_empty() && !keyless_endpoint(&url) {
        return Err(ConfigGap::Key);
    }

    Ok(LlmEndpoint { url, model, key })
}

/// Whether an endpoint is local enough to accept a keyless request.
fn keyless_endpoint(url: &str) -> bool {
    let Ok(parsed) = reqwest::Url::parse(url) else {
        return false;
    };
    let Some(host) = parsed.host_str() else {
        return false;
    };
    let host = host.trim_matches(['[', ']']).to_ascii_lowercase();
    host == "localhost"
        || host == "::1"
        || host == "0.0.0.0"
        || host.starts_with("127.")
        || host.ends_with(".localhost")
}

/// Production source: environment plus `botcoresecrets::SecretsManager`.
pub(crate) struct VaultConfig;

impl LlmConfigSource for VaultConfig {
    fn env(&self, name: &str) -> Option<String> {
        std::env::var(name).ok()
    }

    fn vault(&self, path: &str) -> Option<HashMap<String, String>> {
        read_vault_path(path)
    }
}

/// Reads one Vault path synchronously, mirroring the spawn-bridge pattern the
/// other synchronous Vault readers use (`botvibe/src/llm_client.rs`).
fn read_vault_path(path: &str) -> Option<HashMap<String, String>> {
    let manager = match botcoresecrets::SecretsManager::get_clone() {
        Ok(manager) => manager,
        Err(error) => {
            log::debug!("goals ai suggest: vault unavailable for {path}: {error}");
            return None;
        }
    };
    if !manager.is_enabled() {
        return None;
    }
    let owned_path = path.to_string();
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build();
        let result = match runtime {
            Ok(runtime) => {
                runtime.block_on(async move { manager.get_secret(&owned_path).await.ok() })
            }
            Err(error) => {
                log::warn!("goals ai suggest: vault runtime unavailable: {error}");
                None
            }
        };
        if let Err(error) = sender.send(result) {
            log::warn!("goals ai suggest: vault reader channel closed: {error}");
        }
    });
    receiver.recv_timeout(Duration::from_secs(5)).ok().flatten()
}

/// The production provider: OpenAI-compatible chat completions over reqwest.
#[derive(Debug)]
pub(crate) struct OpenAiCompatibleProvider {
    endpoint: LlmEndpoint,
    client: reqwest::Client,
}

impl OpenAiCompatibleProvider {
    /// Builds the client once; the request timeout is enforced by the engine so
    /// a hung provider is a typed `ai_timeout`, not a transport error.
    pub(crate) fn new(endpoint: LlmEndpoint) -> Result<Self, AiSuggestError> {
        let client = reqwest::Client::builder()
            .user_agent("GeneralBots-Goals/1.0")
            .build()
            .map_err(|error| {
                log::warn!("goals ai suggest: http client unavailable: {error}");
                AiSuggestError::Internal {
                    reason: "http_client",
                }
            })?;
        Ok(Self { endpoint, client })
    }
}

/// Reads the assistant text out of a chat-completions payload.
///
/// Every non-empty field is returned, joined in priority order:
/// `message.content`, `message.reasoning_content`, `message.reasoning`,
/// `choice.reasoning_content`, legacy `choice.text`. Joining rather than
/// picking the first one matters on reasoning gateways: `content` may hold only
/// a fragment while the full JSON sits in `reasoning_content`, and the
/// extractor can only recover what it is given.
///
/// A `2xx` payload carrying an `error` member is a provider failure, not an
/// empty answer: the refusal then says `ai_provider_error`, not
/// `empty_response`. Only a payload with no text in any field is
/// [`ProviderFailure::EmptyBody`].
pub(crate) fn read_completion(
    payload: &serde_json::Value,
    status: u16,
) -> Result<String, ProviderFailure> {
    if payload.get("error").is_some_and(|error| !error.is_null()) {
        return Err(ProviderFailure::ErrorPayload(status));
    }
    let choice = &payload["choices"][0];
    let message = &choice["message"];
    let candidates = [
        &message["content"],
        &message["reasoning_content"],
        &message["reasoning"],
        &choice["reasoning_content"],
        &choice["text"],
    ];
    let mut texts: Vec<&str> = Vec::new();
    for candidate in candidates {
        if let Some(text) = candidate.as_str() {
            let trimmed = text.trim();
            if !trimmed.is_empty() && !texts.contains(&trimmed) {
                texts.push(trimmed);
            }
        }
    }
    if texts.is_empty() {
        return Err(ProviderFailure::EmptyBody);
    }
    Ok(texts.join("\n\n"))
}

#[async_trait]
impl SuggestionProvider for OpenAiCompatibleProvider {
    fn model_id(&self) -> &str {
        &self.endpoint.model
    }

    fn provider_id(&self) -> &str {
        "openai-compatible"
    }

    async fn complete(
        &self,
        prompt: &Prompt,
        shape: CompletionShape,
    ) -> Result<String, ProviderFailure> {
        let mut body = serde_json::json!({
            "model": self.endpoint.model,
            "messages": [
                { "role": "system", "content": prompt.system },
                { "role": "user", "content": prompt.user },
            ],
            "temperature": 0.2,
            // Reasoning models spend this budget on `reasoning_content` before
            // any `content` exists; 900 was enough to end the answer empty on
            // ai-gateway.kilo.ai. The prompt budget documents the larger cap.
            "max_tokens": super::prompt::MAX_OUTPUT_TOKENS,
            // Same trick the chat helper uses: models that know the flag skip
            // the reasoning pass for extraction; others ignore it.
            "chat_template_kwargs": { "thinking": false },
        });
        if shape == CompletionShape::Structured {
            body["response_format"] = serde_json::json!({ "type": "json_object" });
        }
        let mut request = self
            .client
            .post(&self.endpoint.url)
            .header("Content-Type", "application/json")
            .json(&body);
        if !self.endpoint.key.is_empty() {
            request = request.bearer_auth(self.endpoint.key.as_str());
        }
        let response = request.send().await.map_err(|error| {
            log::warn!(
                "goals ai suggest: provider transport failure timeout={}",
                error.is_timeout()
            );
            ProviderFailure::Transport("request")
        })?;
        let status = response.status();
        let status_code = status.as_u16();
        if !status.is_success() {
            log::warn!("goals ai suggest: provider answered status {status_code}");
            return Err(ProviderFailure::HttpStatus(status_code));
        }
        let raw = response.text().await.map_err(|error| {
            log::warn!("goals ai suggest: provider body unreadable: {error}");
            ProviderFailure::EmptyBody
        })?;
        let payload: serde_json::Value = serde_json::from_str(&raw).map_err(|_| {
            log::warn!("goals ai suggest: provider body is not JSON (status {status_code})");
            ProviderFailure::EmptyBody
        })?;
        read_completion(&payload, status_code)
    }
}
