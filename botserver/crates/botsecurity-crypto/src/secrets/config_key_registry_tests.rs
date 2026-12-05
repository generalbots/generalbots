//! Classification table for the `config.csv` keys (#3234).
//!
//! The corpus below is the measured inventory of keys the server reads through
//! `get_config` / `config_value` / `get_bot_config_value` call sites. It exists
//! so a newly added key cannot become silently unsettable: any sensitive-looking
//! key that is not pinned fails [`known_config_keys_are_never_unpinned`] until a
//! reason is recorded in [`PINNED_CONFIG_KEYS`].

use super::add_api_key::{is_sensitive_key, matches_sensitive_word};
use super::config_key_registry::{
    classify_config_key, pinned_config_key, registry_problems, ConfigKeyClass, KeyOwner,
    PinnedConfigKey, RegistryProblem, PINNED_CONFIG_KEYS,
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

/// The exact table required by the issue: 18 credentials rejected, 1 accepted.
#[test]
fn every_named_key_has_the_documented_class() {
    const TABLE: [(&str, ConfigKeyClass, bool); 19] = [
        ("anthropic-key", ConfigKeyClass::Credential, true),
        ("aws-access-key", ConfigKeyClass::Credential, true),
        ("aws-secret-key", ConfigKeyClass::Credential, true),
        ("botmodels-api-key", ConfigKeyClass::Credential, true),
        ("embedding-key", ConfigKeyClass::Credential, true),
        ("instagram-access-token", ConfigKeyClass::Credential, true),
        ("llm-key", ConfigKeyClass::Credential, true),
        ("messagebird-api-key", ConfigKeyClass::Credential, true),
        ("openai-key", ConfigKeyClass::Credential, true),
        ("run-max-tokens", ConfigKeyClass::Exception, false),
        ("teams-app-password", ConfigKeyClass::Credential, true),
        ("telegram-bot-token", ConfigKeyClass::Credential, true),
        ("twilio-auth-token", ConfigKeyClass::Credential, true),
        ("vonage-api-key", ConfigKeyClass::Credential, true),
        ("vonage-api-secret", ConfigKeyClass::Credential, true),
        ("weather-api-key", ConfigKeyClass::Credential, true),
        ("whatsapp_api_key", ConfigKeyClass::Credential, true),
        ("whatsapp_app_secret", ConfigKeyClass::Credential, true),
        ("whatsapp_verify_token", ConfigKeyClass::Credential, true),
    ];

    for (key, class, sensitive) in TABLE {
        assert_eq!(
            classify_config_key(key),
            class,
            "{key} must be classified as {class:?}"
        );
        assert_eq!(
            is_sensitive_key(key),
            sensitive,
            "is_sensitive_key({key}) must be {sensitive}"
        );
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

#[test]
fn run_limit_keys_are_plain_or_exception_only() {
    assert_eq!(
        classify_config_key("run-max-tokens"),
        ConfigKeyClass::Exception
    );
    assert_eq!(
        classify_config_key("run-max-seconds"),
        ConfigKeyClass::Plain
    );
    assert!(!is_sensitive_key("run-max-tokens"));
    assert!(!is_sensitive_key("run-max-seconds"));
}

#[test]
fn exception_is_exact_not_a_substring_rule() {
    // Only the pinned key is exempt: a neighbouring key that carries a real
    // token is still sensitive and unpinned until it gets a reason.
    assert_eq!(
        classify_config_key("run-max-tokens-v2"),
        ConfigKeyClass::Unpinned
    );
    assert!(is_sensitive_key("run-max-tokens-v2"));
}

#[test]
fn unknown_sensitive_key_is_reported_not_ignored() {
    let class = classify_config_key("brand-new-provider-token");
    assert_eq!(class, ConfigKeyClass::Unpinned);
    assert_ne!(class, ConfigKeyClass::Plain);
    assert!(matches_sensitive_word("brand-new-provider-token"));
}

#[test]
fn plain_key_is_classified_plain() {
    assert_eq!(classify_config_key("llm-model"), ConfigKeyClass::Plain);
    assert_eq!(classify_config_key("history-limit"), ConfigKeyClass::Plain);
}

#[test]
fn lookup_is_case_insensitive() {
    let entry = pinned_config_key("LLM-KEY");
    assert_eq!(entry.map(|found| found.key), Some("llm-key"));
}

#[test]
fn key_listed_in_both_is_refused() {
    let duplicated = [
        PinnedConfigKey {
            key: "llm-key",
            class: ConfigKeyClass::Credential,
            owner: KeyOwner::SettingsModel,
            reason: "credential",
        },
        PinnedConfigKey {
            key: "llm-key",
            class: ConfigKeyClass::Exception,
            owner: KeyOwner::SettingsLimits,
            reason: "also exempt",
        },
    ];
    assert_eq!(
        registry_problems(&duplicated),
        Err(RegistryProblem::ListedInBoth("llm-key".to_string()))
    );
}

#[test]
fn stale_class_is_refused() {
    let wrong = [PinnedConfigKey {
        key: "history-limit",
        class: ConfigKeyClass::Credential,
        owner: KeyOwner::SettingsLimits,
        reason: "not a credential",
    }];
    assert_eq!(
        registry_problems(&wrong),
        Err(RegistryProblem::StaleClass("history-limit".to_string()))
    );
}

#[test]
fn non_lowercase_key_is_refused() {
    let wrong = [PinnedConfigKey {
        key: "LLM-KEY",
        class: ConfigKeyClass::Credential,
        owner: KeyOwner::SettingsModel,
        reason: "credential",
    }];
    assert_eq!(
        registry_problems(&wrong),
        Err(RegistryProblem::NotLowercase("LLM-KEY".to_string()))
    );
}
