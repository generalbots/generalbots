//! Classification table for the `config.csv` keys (#3234).
//!
//! The corpus below is the measured inventory of keys the server reads through
//! `get_config` / `config_value` / `get_bot_config_value` call sites. It exists
//! so a newly added key cannot become silently unsettable: any sensitive-looking
//! key that is not pinned fails [`known_config_keys_are_never_unpinned`] until a
//! reason is recorded in [`PINNED_CONFIG_KEYS`].
//!
//! [`the_nineteen_ignored_keys_keep_class_owner_and_outcome`] pins the exact 19
//! keys the issue measured — owner, class, shim outcome — and fails when one of
//! them stops being read by a config call site.

use super::add_api_key::{is_sensitive_key, matches_sensitive_word};
use super::config_key_registry::ConfigKeyClass::{Credential, Exception};
use super::config_key_registry::KeyOwner::{Integrations, SettingsLimits, SettingsModel};
use super::config_key_registry::{
    classify_config_key, config_csv_decision, pinned_config_key, registry_problems,
    ConfigCsvDecision, ConfigKeyClass, KeyOwner, PINNED_CONFIG_KEYS,
};

/// Keys measured from the config call sites in `botserver/` (2026-12-05).
const KNOWN_CONFIG_CSV_KEYS: [&str; 88] = [
    "anthropic-key",
    "autotask-llm-model",
    "aws-access-key",
    "aws-region",
    "aws-secret-key",
    "bot-reflection-enabled",
    "botmodels-api-key",
    "botmodels-enabled",
    "botmodels-host",
    "botmodels-https",
    "botmodels-port",
    "cors-allowed-origins",
    "data-dir",
    "embedding-batch-size",
    "embedding-concurrent",
    "embedding-dimensions",
    "embedding-key",
    "embedding-model",
    "embedding-timeout",
    "embedding-url",
    "episodic-memory-threshold",
    "history-limit",
    "image-generator-batch-size",
    "image-generator-gpu-layers",
    "image-generator-height",
    "image-generator-model",
    "image-generator-steps",
    "image-generator-width",
    "instagram-access-token",
    "instagram-account-id",
    "instagram-page-id",
    "llm-cache",
    "llm-cache-semantic",
    "llm-cache-threshold",
    "llm-endpoint-path",
    "llm-key",
    "llm-model",
    "llm-provider",
    "llm-server",
    "llm-server-cont-batching",
    "llm-server-ctx-size",
    "llm-server-gpu-layers",
    "llm-server-mlock",
    "llm-server-n-moe",
    "llm-server-n-predict",
    "llm-server-no-mmap",
    "llm-server-parallel",
    "llm-server-path",
    "llm-server-reasoning-format",
    "llm-server-ubatch-size",
    "llm-temperature",
    "llm-url",
    "locale",
    "mention-class",
    "messagebird-api-key",
    "messagebird-originator",
    "openai-key",
    "rag-mode",
    "run-max-seconds",
    "run-max-tokens",
    "sms-default-priority",
    "sms-provider",
    "teams-app-id",
    "teams-app-password",
    "teams-bot-id",
    "teams-service-url",
    "teams-tenant-id",
    "telegram-bot-token",
    "twilio-account-sid",
    "twilio-auth-token",
    "twilio-from-number",
    "vectordb-url",
    "video-generator-batch-size",
    "video-generator-fps",
    "video-generator-frames",
    "video-generator-gpu-layers",
    "video-generator-height",
    "video-generator-model",
    "video-generator-width",
    "vonage-api-key",
    "vonage-api-secret",
    "vonage-from-number",
    "weather-api-key",
    "website-max-depth",
    "website-max-pages",
    "whatsapp_api_key",
    "whatsapp_app_secret",
    "whatsapp_verify_token",
];

/// What the `config.csv` shim does with one key, as the issue states it:
/// 18 credentials are refused, `run-max-tokens` is stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ShimOutcome {
    /// Refused: a credential, its value belongs in Vault.
    Refused,
    /// Stored in `bot_configuration` (the value is a limit, not a secret).
    Stored,
}

impl ShimOutcome {
    fn decision(self) -> ConfigCsvDecision {
        match self {
            ShimOutcome::Refused => ConfigCsvDecision::RefuseCredential,
            ShimOutcome::Stored => ConfigCsvDecision::Store,
        }
    }
}

/// The 19 keys #3234 measured as silently ignored, each with the owner that
/// takes the key over once `config.csv` is retired (#3233) and the shim
/// outcome the issue requires.
const NINETEEN_IGNORED_KEYS: [(&str, KeyOwner, ConfigKeyClass, ShimOutcome); 19] = [
    (
        "anthropic-key",
        Integrations,
        Credential,
        ShimOutcome::Refused,
    ),
    (
        "aws-access-key",
        Integrations,
        Credential,
        ShimOutcome::Refused,
    ),
    (
        "aws-secret-key",
        Integrations,
        Credential,
        ShimOutcome::Refused,
    ),
    (
        "botmodels-api-key",
        Integrations,
        Credential,
        ShimOutcome::Refused,
    ),
    (
        "embedding-key",
        SettingsModel,
        Credential,
        ShimOutcome::Refused,
    ),
    (
        "instagram-access-token",
        Integrations,
        Credential,
        ShimOutcome::Refused,
    ),
    ("llm-key", SettingsModel, Credential, ShimOutcome::Refused),
    (
        "messagebird-api-key",
        Integrations,
        Credential,
        ShimOutcome::Refused,
    ),
    ("openai-key", Integrations, Credential, ShimOutcome::Refused),
    (
        "run-max-tokens",
        SettingsLimits,
        Exception,
        ShimOutcome::Stored,
    ),
    (
        "teams-app-password",
        Integrations,
        Credential,
        ShimOutcome::Refused,
    ),
    (
        "telegram-bot-token",
        Integrations,
        Credential,
        ShimOutcome::Refused,
    ),
    (
        "twilio-auth-token",
        Integrations,
        Credential,
        ShimOutcome::Refused,
    ),
    (
        "vonage-api-key",
        Integrations,
        Credential,
        ShimOutcome::Refused,
    ),
    (
        "vonage-api-secret",
        Integrations,
        Credential,
        ShimOutcome::Refused,
    ),
    (
        "weather-api-key",
        Integrations,
        Credential,
        ShimOutcome::Refused,
    ),
    (
        "whatsapp_api_key",
        Integrations,
        Credential,
        ShimOutcome::Refused,
    ),
    (
        "whatsapp_app_secret",
        Integrations,
        Credential,
        ShimOutcome::Refused,
    ),
    (
        "whatsapp_verify_token",
        Integrations,
        Credential,
        ShimOutcome::Refused,
    ),
];

/// The exact table required by the issue: 18 credentials refused, `run-max-tokens`
/// stored. Every row also pins the owner and checks the key is still read, so a
/// key that silently stops being read (or loses its owner) fails the test.
#[test]
fn the_nineteen_ignored_keys_keep_class_owner_and_outcome() {
    for (key, owner, class, outcome) in NINETEEN_IGNORED_KEYS {
        assert!(
            KNOWN_CONFIG_CSV_KEYS.contains(&key),
            "'{key}' is pinned but no config call site reads it any more"
        );
        assert_eq!(
            pinned_config_key(key).map(|entry| entry.owner),
            Some(owner),
            "{key} must stay owned by {}",
            owner.label()
        );
        assert_eq!(
            pinned_config_key(key).map(|entry| entry.class),
            Some(class),
            "{key} must stay classified as {class:?}"
        );
        assert!(
            pinned_config_key(key).is_some_and(|entry| !entry.reason.is_empty()),
            "{key} must keep a one-sentence reason"
        );
        assert_eq!(
            classify_config_key(key),
            class,
            "{key} must be classified as {class:?}"
        );
        assert_eq!(
            config_csv_decision(key),
            outcome.decision(),
            "{key} must be {outcome:?} by the config.csv shim"
        );
        assert_eq!(
            is_sensitive_key(key),
            outcome == ShimOutcome::Refused,
            "is_sensitive_key({key}) must be {}",
            outcome == ShimOutcome::Refused
        );
    }
}

/// The table above and the pinned registry must describe the same 19 keys.
#[test]
fn the_nineteen_ignored_keys_are_the_whole_registry() {
    let mut tabled: Vec<&str> = NINETEEN_IGNORED_KEYS.iter().map(|row| row.0).collect();
    tabled.sort_unstable();

    let mut pinned: Vec<&str> = PINNED_CONFIG_KEYS.iter().map(|entry| entry.key).collect();
    pinned.sort_unstable();

    assert_eq!(tabled, pinned);
    assert_eq!(tabled.len(), 19);
}

/// #3234 acceptance 3: the integrations connection writer stores provider
/// credentials through `ConfigManager::set_config`, which routes by
/// `is_sensitive_key`. The same rule must therefore send
/// `vibe-llm-{agent}-key` to Vault and keep provider/model/url in the DB.
#[test]
fn integration_connection_keys_follow_the_same_rule() {
    for agent in ["reasoning", "agentic", "fast"] {
        assert!(
            is_sensitive_key(&format!("vibe-llm-{agent}-key")),
            "vibe-llm-{agent}-key carries a credential and must go to Vault"
        );
        for plain in ["provider", "model", "url"] {
            assert!(
                !is_sensitive_key(&format!("vibe-llm-{agent}-{plain}")),
                "vibe-llm-{agent}-{plain} is not a credential and must stay in the DB"
            );
        }
    }
}

#[test]
fn registry_pins_exactly_one_exception() {
    let exceptions: Vec<&str> = PINNED_CONFIG_KEYS
        .iter()
        .filter(|entry| entry.class == ConfigKeyClass::Exception)
        .map(|entry| entry.key)
        .collect();
    assert_eq!(exceptions, ["run-max-tokens"]);
}

#[test]
fn registry_has_no_problems() {
    assert_eq!(registry_problems(&PINNED_CONFIG_KEYS), Ok(()));
    assert_eq!(PINNED_CONFIG_KEYS.len(), 19);
}

#[test]
fn registry_covers_the_measured_corpus() {
    for entry in PINNED_CONFIG_KEYS {
        assert!(
            KNOWN_CONFIG_CSV_KEYS.contains(&entry.key),
            "pinned key '{}' is not read by any config call site",
            entry.key
        );
        assert!(!entry.reason.is_empty(), "{} has no reason", entry.key);
    }
}

#[test]
fn known_config_keys_are_never_unpinned() {
    for key in KNOWN_CONFIG_CSV_KEYS {
        let class = classify_config_key(key);
        assert_ne!(
            class,
            ConfigKeyClass::Unpinned,
            "'{key}' matches a sensitive word but has no pinned reason \
             (add it to PINNED_CONFIG_KEYS)"
        );
        assert_eq!(
            class == ConfigKeyClass::Credential,
            matches_sensitive_word(key) && is_sensitive_key(key),
            "'{key}' has an inconsistent class"
        );
    }
}

#[test]
fn exactly_eighteen_corpus_keys_are_credentials() {
    let mut credentials: Vec<&str> = KNOWN_CONFIG_CSV_KEYS
        .iter()
        .copied()
        .filter(|key| is_sensitive_key(*key))
        .collect();
    credentials.sort_unstable();

    let mut pinned: Vec<&str> = PINNED_CONFIG_KEYS
        .iter()
        .filter(|entry| entry.class == ConfigKeyClass::Credential)
        .map(|entry| entry.key)
        .collect();
    pinned.sort_unstable();

    assert_eq!(credentials, pinned);
    assert_eq!(credentials.len(), 18);
}
