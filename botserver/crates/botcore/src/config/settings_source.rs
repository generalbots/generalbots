//! Settings are the only source for the values the environment duplicated
//! (#3243, epic #3241).
//!
//! **Settings → Model** writes the `gbo/llm` Vault secret (`url`, `model`,
//! `openai_key`, `provider`, `embedding_key`) and the installer writes the
//! stack layout (`BOTSERVER_STACK_PATH`) plus the BotModels/Qdrant loopback
//! defaults. Nothing in this module reads `LLM_URL`, `LLM_MODEL`, `LLM_KEY`,
//! `LLM_PROVIDER`, `EMBEDDING_KEY`, `BOTMODELS_HOST`, `BOTMODELS_PORT`,
//! `VECTORDB_URL` or `DATA_DIR`: a value either exists in its owner or the code
//! default below applies.
//!
//! Resolution is split in two halves so it can be tested without Vault:
//! [`ModelSettings::from_secret`] is pure, and [`ModelSettings::load`] is the
//! thin runtime wrapper that fetches the secret.

use std::collections::HashMap;
use std::path::PathBuf;

/// Vault path **Settings → Model** writes. `ConfigManager` maps `llm-url`,
/// `llm-model`, `llm-key` and `embedding-key` onto its fields.
pub const LLM_VAULT_PATH: &str = "gbo/llm";
/// Keyless free-tier endpoint used as the default for organizations without a
/// platform-paid LLM entitlement (#4648). Mirrors botsettings' free target.
pub const FREE_LLM_ENDPOINT: &str = "https://api.kilo.ai/api/gateway/chat/completions";
pub const FREE_LLM_MODEL: &str = "nvidia/nemotron-3-ultra-550b-a55b:free";
pub const FREE_LLM_PROVIDER: &str = "kilo";
/// Vault path of the Qdrant endpoint the installer provisions.
pub const VECTORDB_VAULT_PATH: &str = "gbo/vectordb";
/// Loopback endpoint of the BotModels pythonbox (`register_botmodels`). A bot
/// that runs its own instance overrides it in `config.csv`
/// (`botmodels-host` / `botmodels-port`).
pub const BOTMODELS_DEFAULT_URL: &str = "http://127.0.0.1:8085";
/// Loopback port of the same pythonbox, for callers that build the URL from a
/// bare host.
pub const BOTMODELS_DEFAULT_PORT: u16 = 8085;
/// Loopback Qdrant endpoint used when Vault has no `gbo/vectordb` `url`.
pub const VECTORDB_DEFAULT_URL: &str = "http://127.0.0.1:6333";
/// Stack root written by the installer when `BOTSERVER_STACK_PATH` is absent
/// (a RPM/DEB install on the reference layout).
pub const DEFAULT_STACK_PATH: &str = "/opt/gbo";
/// Model choice the installer/wizard stages before Vault exists. It is the
/// installer-owned copy of the selection, read only when Vault is off (a
/// desktop/test stack without a secret store).
pub const STAGED_MODEL_CHOICE: &str = "conf/system/model-choice.json";
/// Rekognition region used when the AWS integration does not set one.
pub const DEFAULT_AWS_REGION: &str = "us-east-1";

/// The LLM / embedding selection as **Settings → Model** stores it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModelSettings {
    pub url: String,
    pub model: String,
    pub key: String,
    pub provider: String,
    pub embedding_key: String,
}

impl ModelSettings {
    /// Resolve the settings from the `gbo/llm` secret. Pure: the process
    /// environment is never consulted, so an `LLM_URL` left in a unit file
    /// cannot change what the bot answers.
    pub fn from_secret(secret: &HashMap<String, String>) -> Self {
        let field = |name: &str| secret.get(name).cloned().unwrap_or_default();
        Self {
            url: field("url"),
            model: field("model"),
            key: field("openai_key"),
            provider: field("provider"),
            embedding_key: field("embedding_key"),
        }
    }

    /// Read **Settings → Model** from Vault. An unreachable Vault yields the
    /// installer-staged choice when one exists, and otherwise the empty
    /// selection (`ConfigManager` behaves the same way); never an environment
    /// value.
    pub fn load() -> Self {
        match read_vault_all_cached(LLM_VAULT_PATH) {
            Some(secret) => Self::from_secret(&secret),
            None => Self::load_staged().unwrap_or_default(),
        }
    }

    /// The choice the installer/wizard staged at
    /// `<stack>/conf/system/model-choice.json`, if any.
    pub fn load_staged() -> Option<Self> {
        let path = stack_path().join(STAGED_MODEL_CHOICE);
        match std::fs::read_to_string(&path) {
            Ok(raw) => Self::from_staged_json(&raw),
            Err(err) => {
                log::debug!("no staged model choice at {}: {err}", path.display());
                None
            }
        }
    }

    /// Resolve a staged model choice document (`url`/`model`/`api_key`).
    /// Pure, so the installer format is pinned by a test.
    pub fn from_staged_json(raw: &str) -> Option<Self> {
        let parsed: serde_json::Value = match serde_json::from_str(raw) {
            Ok(value) => value,
            Err(err) => {
                log::warn!("staged model choice is not valid JSON: {err}");
                return None;
            }
        };
        let field = |name: &str| {
            parsed
                .get(name)
                .and_then(|value| value.as_str())
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_string)
        };
        let url = field("url")?;
        let model = field("model")?;
        Some(Self {
            url,
            model,
            key: field("api_key").unwrap_or_default(),
            provider: field("provider").unwrap_or_default(),
            embedding_key: String::new(),
        })
    }

    /// The endpoint the provider is built from; empty when nothing is set.
    pub fn url(&self) -> &str {
        self.url.trim()
    }
}

/// Keyless free-tier defaults for principals with no platform LLM
/// entitlement (#4648). Never contains a secret.
pub fn free_model_settings() -> ModelSettings {
    ModelSettings {
        url: FREE_LLM_ENDPOINT.to_string(),
        model: FREE_LLM_MODEL.to_string(),
        key: String::new(),
        provider: FREE_LLM_PROVIDER.to_string(),
        embedding_key: String::new(),
    }
}

/// Endpoint chosen in **Settings → Model** (`gbo/llm.url`).
pub fn llm_url() -> String {
    ModelSettings::load().url
}

/// Model chosen in **Settings → Model** (`gbo/llm.model`).
pub fn llm_model() -> String {
    ModelSettings::load().model
}

/// Provider API key. Vault-only: never read from the environment.
pub fn llm_key() -> String {
    ModelSettings::load().key
}

/// Provider hint chosen in **Settings → Model** (`gbo/llm.provider`).
pub fn llm_provider() -> String {
    ModelSettings::load().provider
}

/// Optional deployment region recorded next to the model (`gbo/llm.region`).
/// Empty when the provider has no regional selection. The Docs AI consent
/// notice reports it when present (#3720).
pub fn llm_region() -> String {
    read_vault_value_cached(LLM_VAULT_PATH, "region")
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_default()
}

/// Embedding key used by the knowledge-base pipeline (`gbo/llm.embedding_key`).
pub fn embedding_key() -> String {
    ModelSettings::load().embedding_key
}

/// Qdrant endpoint from Vault (`gbo/vectordb.url`), else the installer default.
pub fn vectordb_url() -> String {
    match read_vault_value_cached(VECTORDB_VAULT_PATH, "url") {
        Some(url) if !url.trim().is_empty() => url.trim().to_string(),
        _ => VECTORDB_DEFAULT_URL.to_string(),
    }
}

/// Qdrant API key from Vault (`gbo/vectordb.api_key`); empty when the local
/// Qdrant runs without one.
pub fn vectordb_api_key() -> String {
    read_vault_value_cached(VECTORDB_VAULT_PATH, "api_key").unwrap_or_default()
}

/// BotModels endpoint from the installer defaults. Per-bot overrides live in
/// `config.csv` (`botmodels-host` / `botmodels-port`) and are resolved by the
/// caller that knows the bot id.
pub fn botmodels_base_url() -> String {
    BOTMODELS_DEFAULT_URL.to_string()
}

/// BotModels port from the installer defaults (see [`botmodels_base_url`]).
pub fn botmodels_port() -> u16 {
    BOTMODELS_DEFAULT_PORT
}

/// Rekognition region owned by the AWS integration settings, not by a service
/// unit. The stack ships the same default the stub used.
pub fn aws_region() -> String {
    read_vault_value_cached("gbo/cloud", "region")
        .map(|region| region.trim().to_string())
        .filter(|region| !region.is_empty())
        .unwrap_or_else(|| DEFAULT_AWS_REGION.to_string())
}

/// Root of the installed stack: the installer's `BOTSERVER_STACK_PATH`
/// (`GB_STACK_PATH` on installs that predate the rename), else `/opt/gbo`.
pub fn stack_path() -> PathBuf {
    stack_path_from(installed_stack_path().as_deref())
}

/// Resolve the stack root from the installer-owned path (pure).
pub fn stack_path_from(installed: Option<&str>) -> PathBuf {
    match installed {
        Some(value) if !value.trim().is_empty() => PathBuf::from(value.trim()),
        _ => PathBuf::from(DEFAULT_STACK_PATH),
    }
}

/// Data directory of the stack (`<stack>/data`). The installer owns it; the
/// desktop stack passes its own `BOTSERVER_STACK_PATH`.
pub fn data_dir() -> PathBuf {
    data_dir_from(installed_stack_path().as_deref())
}

/// Resolve the data directory from the installer-owned path (pure).
pub fn data_dir_from(installed: Option<&str>) -> PathBuf {
    stack_path_from(installed).join("data")
}

/// The stack root the installer exported, if any. Only the two allowlisted
/// names are read; neither is a setting.
fn installed_stack_path() -> Option<String> {
    resolve_installed_stack_path(
        std::env::var("BOTSERVER_STACK_PATH").ok().as_deref(),
        std::env::var("GB_STACK_PATH").ok().as_deref(),
    )
}

/// Resolve the installer path during the `GB_STACK_PATH` →
/// `BOTSERVER_STACK_PATH` migration.  A conflicting pair is invalid rather
/// than silently selecting one root and potentially reading the wrong data.
pub(crate) fn resolve_installed_stack_path(
    installer: Option<&str>,
    legacy: Option<&str>,
) -> Option<String> {
    let installer = installer.and_then(|value| trimmed(value.to_string()));
    let legacy = legacy.and_then(|value| trimmed(value.to_string()));
    match (installer, legacy) {
        (Some(installer), Some(legacy)) if installer != legacy => {
            log::error!(
                "conflicting stack path variables: BOTSERVER_STACK_PATH and GB_STACK_PATH"
            );
            None
        }
        (Some(installer), _) => Some(installer),
        (_, Some(legacy)) => Some(legacy),
        (None, None) => None,
    }
}

fn trimmed(value: String) -> Option<String> {
    let value = value.trim().to_string();
    (!value.is_empty()).then_some(value)
}

/// Read one field of a Vault secret through `ConfigManager`'s cached client.
/// Returns `None` when Vault is disabled or the field is absent.
fn read_vault_value_cached(path: &str, key: &str) -> Option<String> {
    super::ConfigManager::read_vault_value(path, key)
}

/// Read a whole Vault secret, keeping `ConfigManager::get_all_config`'s
/// decryption rules for sensitive fields (the key was written encrypted when
/// it was migrated into Vault). Returns `None` when Vault is disabled.
fn read_vault_all_cached(path: &str) -> Option<HashMap<String, String>> {
    let mut secret = super::ConfigManager::read_vault_all(path)?;
    let master_key = super::load_master_encryption_key();
    let bot_id = uuid::Uuid::nil();
    for (name, value) in secret.iter_mut() {
        if !super::is_sensitive_key(name) || !value.starts_with("1:") {
            continue;
        }
        let key_bytes = super::derive_scope_key(&master_key, "config", &bot_id);
        match super::decrypt_field(value, &key_bytes) {
            Ok(plain) => *value = plain,
            Err(err) => log::warn!("could not decrypt '{name}' from {path}: {err}"),
        }
    }
    Some(secret)
}

#[cfg(test)]
#[path = "settings_source_tests.rs"]
mod settings_source_tests;
