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
    /// The provider answered, but without assistant text.
    EmptyBody,
}

impl std::fmt::Display for ProviderFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Transport(reason) => write!(formatter, "transport error ({reason})"),
            Self::HttpStatus(status) => write!(formatter, "provider status {status}"),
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

    /// One non-streaming completion.
    async fn complete(&self, prompt: &Prompt) -> Result<String, ProviderFailure>;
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

#[async_trait]
impl SuggestionProvider for OpenAiCompatibleProvider {
    fn model_id(&self) -> &str {
        &self.endpoint.model
    }

    fn provider_id(&self) -> &str {
        "openai-compatible"
    }

    async fn complete(&self, prompt: &Prompt) -> Result<String, ProviderFailure> {
        let body = serde_json::json!({
            "model": self.endpoint.model,
            "messages": [
                { "role": "system", "content": prompt.system },
                { "role": "user", "content": prompt.user },
            ],
            "temperature": 0.2,
            "max_tokens": super::prompt::MAX_OUTPUT_TOKENS,
        });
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
        if !status.is_success() {
            log::warn!(
                "goals ai suggest: provider answered status {}",
                status.as_u16()
            );
            return Err(ProviderFailure::HttpStatus(status.as_u16()));
        }
        let payload: serde_json::Value = response.json().await.map_err(|error| {
            log::warn!("goals ai suggest: provider payload unreadable: {error}");
            ProviderFailure::EmptyBody
        })?;
        let text = payload["choices"][0]["message"]["content"]
            .as_str()
            .unwrap_or_default()
            .trim();
        if text.is_empty() {
            return Err(ProviderFailure::EmptyBody);
        }
        Ok(text.to_string())
    }
}
