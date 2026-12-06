//! Rules the pinned `config.csv` registry must obey (#3234).
//!
//! These tests cover the classification rules themselves — the exact exception,
//! unpinned reporting, plain keys, case-insensitive lookup — and the guards that
//! refuse a malformed pinned table. The measured 19-key inventory lives in
//! [`super::config_key_registry_tests`].

use super::add_api_key::{is_sensitive_key, matches_sensitive_word};
use super::config_key_registry::{
    classify_config_key, pinned_config_key, registry_problems, ConfigKeyClass, KeyOwner,
    PinnedConfigKey, RegistryProblem,
};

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
