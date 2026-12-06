//! Pinned classification of the `config.csv` keys that contain a sensitive word.
//!
//! [`is_sensitive_key`](super::is_sensitive_key) matches substrings
//! (`key`, `token`, `secret`, `auth`, `cert`, …). The breadth is deliberate, but
//! it also catches names that are not credentials: `run-max-tokens` is a run
//! budget, not a token. The one-release `config.csv` importer (the `botdrive`
//! module `drive_monitor::types::config_import`, #3240) refuses every
//! "sensitive" key, so a false positive means the value can never be set
//! through that file — issue #3234.
//!
//! Every key the broad rule catches is pinned here with an explicit reason.
//! [`classify_config_key`] returns [`ConfigKeyClass::Unpinned`] — reported, never
//! ignored — for a sensitive-looking key that has no entry, so adding a
//! `*-token` setting cannot silently become unsettable. The importer asks
//! [`config_csv_decision`] for the one rule it applies, and the pinned table is
//! validated by [`registry_problems`]: a key listed twice is refused.

/// What the config compatibility shim must do with a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigKeyClass {
    /// A credential: Vault owns the value, the shim must refuse the key.
    Credential,
    /// Matches a sensitive word but is not a credential: the shim accepts it.
    Exception,
    /// Does not match a sensitive word: stored in `bot_configuration`.
    Plain,
    /// Matches a sensitive word and has no pinned reason: report, never ignore.
    Unpinned,
}

/// Which surface owns the value. `config.csv` is retired (#3233); the owner is
/// where the key is expected to move.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyOwner {
    /// Provider credentials read from Vault by the Integrations page.
    Integrations,
    /// Settings › Model.
    SettingsModel,
    /// Settings › Limits.
    SettingsLimits,
}

impl KeyOwner {
    pub fn label(self) -> &'static str {
        match self {
            KeyOwner::Integrations => "Integrations",
            KeyOwner::SettingsModel => "Settings > Model",
            KeyOwner::SettingsLimits => "Settings > Limits",
        }
    }
}

/// One pinned key: what it is, why, and who owns it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PinnedConfigKey {
    /// Lower-case key exactly as it appears in `config.csv`.
    pub key: &'static str,
    pub class: ConfigKeyClass,
    pub owner: KeyOwner,
    /// Why this classification is correct, in one sentence.
    pub reason: &'static str,
}

/// Why a registry cannot be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegistryProblem {
    /// The same key appears more than once, so one entry wins silently.
    ListedInBoth(String),
    /// The declared class contradicts the sensitive-word rule.
    StaleClass(String),
    /// Keys must be lower-case, otherwise lookups miss the entry.
    NotLowercase(String),
}

/// The 19 `config.csv` keys the broad sensitive-key rule catches (#3234).
///
/// Eighteen are credentials; `run-max-tokens` is the documented false positive
/// the shim must accept.
pub const PINNED_CONFIG_KEYS: [PinnedConfigKey; 19] = [
    PinnedConfigKey {
        key: "anthropic-key",
        class: ConfigKeyClass::Credential,
        owner: KeyOwner::Integrations,
        reason: "Anthropic API key: a credential, its value belongs in Vault.",
    },
    PinnedConfigKey {
        key: "aws-access-key",
        class: ConfigKeyClass::Credential,
        owner: KeyOwner::Integrations,
        reason: "AWS access key id used to sign SNS requests: a credential.",
    },
    PinnedConfigKey {
        key: "aws-secret-key",
        class: ConfigKeyClass::Credential,
        owner: KeyOwner::Integrations,
        reason: "AWS secret access key used to sign SNS requests: a credential.",
    },
    PinnedConfigKey {
        key: "botmodels-api-key",
        class: ConfigKeyClass::Credential,
        owner: KeyOwner::Integrations,
        reason: "BotModels service token: a credential, its value belongs in Vault.",
    },
    PinnedConfigKey {
        key: "embedding-key",
        class: ConfigKeyClass::Credential,
        owner: KeyOwner::SettingsModel,
        reason: "API key for the embedding endpoint: a credential.",
    },
    PinnedConfigKey {
        key: "instagram-access-token",
        class: ConfigKeyClass::Credential,
        owner: KeyOwner::Integrations,
        reason: "Instagram Graph API access token: a credential.",
    },
    PinnedConfigKey {
        key: "llm-key",
        class: ConfigKeyClass::Credential,
        owner: KeyOwner::SettingsModel,
        reason: "LLM provider API key: a credential, its value belongs in Vault.",
    },
    PinnedConfigKey {
        key: "messagebird-api-key",
        class: ConfigKeyClass::Credential,
        owner: KeyOwner::Integrations,
        reason: "MessageBird API key: a credential.",
    },
    PinnedConfigKey {
        key: "openai-key",
        class: ConfigKeyClass::Credential,
        owner: KeyOwner::Integrations,
        reason: "OpenAI API key: a credential, its value belongs in Vault.",
    },
    PinnedConfigKey {
        key: "run-max-tokens",
        class: ConfigKeyClass::Exception,
        owner: KeyOwner::SettingsLimits,
        reason: "Run token budget (a cap, not a token): false positive of the \
                 'token' match, so the shim must accept it.",
    },
    PinnedConfigKey {
        key: "teams-app-password",
        class: ConfigKeyClass::Credential,
        owner: KeyOwner::Integrations,
        reason: "Microsoft Teams app client secret: a credential.",
    },
    PinnedConfigKey {
        key: "telegram-bot-token",
        class: ConfigKeyClass::Credential,
        owner: KeyOwner::Integrations,
        reason: "Telegram bot token: a credential.",
    },
    PinnedConfigKey {
        key: "twilio-auth-token",
        class: ConfigKeyClass::Credential,
        owner: KeyOwner::Integrations,
        reason: "Twilio auth token used to sign REST calls: a credential.",
    },
    PinnedConfigKey {
        key: "vonage-api-key",
        class: ConfigKeyClass::Credential,
        owner: KeyOwner::Integrations,
        reason: "Vonage (Nexmo) API key: a credential.",
    },
    PinnedConfigKey {
        key: "vonage-api-secret",
        class: ConfigKeyClass::Credential,
        owner: KeyOwner::Integrations,
        reason: "Vonage (Nexmo) API secret: a credential.",
    },
    PinnedConfigKey {
        key: "weather-api-key",
        class: ConfigKeyClass::Credential,
        owner: KeyOwner::Integrations,
        reason: "Weather provider API key: a credential.",
    },
    PinnedConfigKey {
        key: "whatsapp_api_key",
        class: ConfigKeyClass::Credential,
        owner: KeyOwner::Integrations,
        reason: "WhatsApp Cloud API token, stored with underscores: a credential.",
    },
    PinnedConfigKey {
        key: "whatsapp_app_secret",
        class: ConfigKeyClass::Credential,
        owner: KeyOwner::Integrations,
        reason: "WhatsApp app secret used to verify webhook HMAC: a credential.",
    },
    PinnedConfigKey {
        key: "whatsapp_verify_token",
        class: ConfigKeyClass::Credential,
        owner: KeyOwner::Integrations,
        reason: "WhatsApp webhook verification token: a credential.",
    },
];

/// The pinned entry for `key`, case-insensitive.
pub fn pinned_config_key(key: &str) -> Option<&'static PinnedConfigKey> {
    PINNED_CONFIG_KEYS
        .iter()
        .find(|entry| entry.key.eq_ignore_ascii_case(key.trim()))
}

/// How the `config.csv` shim must treat `key`.
///
/// A sensitive-looking key with no pinned reason is [`ConfigKeyClass::Unpinned`]:
/// callers report it instead of ignoring it.
pub fn classify_config_key(key: &str) -> ConfigKeyClass {
    match pinned_config_key(key) {
        Some(entry) => entry.class,
        None if super::add_api_key::matches_sensitive_word(key) => ConfigKeyClass::Unpinned,
        None => ConfigKeyClass::Plain,
    }
}

/// The decision the `config.csv` compatibility shim applies to one key.
///
/// The shim cannot store a credential (it is a versioned file, not Vault) and
/// must never drop a key without a trace: an unpinned sensitive-looking key is
/// refused *and* reported, so a new `*-token` setting is visible in the log
/// instead of silently doing nothing (#3234, #3233).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigCsvDecision {
    /// A credential: refuse the line, Vault owns the value.
    RefuseCredential,
    /// Looks sensitive but has no pinned reason: refuse it and report it.
    RefuseUnpinned,
    /// Not a credential (pinned exception or plain setting): store the value.
    Store,
}

/// The shim decision for `key`, one of [`ConfigCsvDecision`].
///
/// This is the single rule the importer uses; keeping it here means the shim
/// cannot drift from [`classify_config_key`] and the pinned table.
pub fn config_csv_decision(key: &str) -> ConfigCsvDecision {
    match classify_config_key(key) {
        ConfigKeyClass::Credential => ConfigCsvDecision::RefuseCredential,
        ConfigKeyClass::Unpinned => ConfigCsvDecision::RefuseUnpinned,
        ConfigKeyClass::Exception | ConfigKeyClass::Plain => ConfigCsvDecision::Store,
    }
}

/// A pinned key that matches a sensitive word but is not a credential.
pub(crate) fn is_non_credential_exception(key: &str) -> bool {
    matches!(
        pinned_config_key(key),
        Some(entry) if entry.class == ConfigKeyClass::Exception
    )
}

/// Check a pinned table before it is used.
///
/// Refuses a key listed twice (it would be both credential and exception), a
/// class that contradicts the sensitive-word rule, and a key that is not
/// lower-case (a lookup would miss it).
pub fn registry_problems(entries: &[PinnedConfigKey]) -> Result<(), RegistryProblem> {
    for (index, entry) in entries.iter().enumerate() {
        if entry.key != entry.key.to_lowercase() {
            return Err(RegistryProblem::NotLowercase(entry.key.to_string()));
        }
        if entries[..index]
            .iter()
            .any(|earlier| earlier.key == entry.key)
        {
            return Err(RegistryProblem::ListedInBoth(entry.key.to_string()));
        }
        let matches_word = super::add_api_key::matches_sensitive_word(entry.key);
        let expected = match entry.class {
            ConfigKeyClass::Credential | ConfigKeyClass::Exception => true,
            ConfigKeyClass::Plain | ConfigKeyClass::Unpinned => false,
        };
        if matches_word != expected {
            return Err(RegistryProblem::StaleClass(entry.key.to_string()));
        }
    }
    Ok(())
}
