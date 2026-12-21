//! Rules the pinned `config.csv` registry must obey (#3234).
//!
//! These tests cover the matching rule itself — whole-word matching, the plain
//! false positive, unpinned reporting, plain keys, case-insensitive lookup — and
//! the guards that refuse a malformed pinned table. The measured 19-key
//! inventory lives in [`super::config_key_registry_tests`].

use super::add_api_key::{is_sensitive_key, matches_sensitive_word};
use super::config_key_registry::{
    classify_config_key, config_csv_decision, is_security_policy_key, pinned_config_key,
    registry_problems, ConfigCsvDecision, ConfigKeyClass, KeyOwner, PinnedConfigKey,
    RegistryProblem,
};

#[test]
fn run_token_budget_is_plain_without_an_exception() {
    // #3234 — whole-word matching is what accepts this key: `tokens` is a
    // quantity, the credential word is `token`. No exception list is involved.
    assert_eq!(classify_config_key("run-max-tokens"), ConfigKeyClass::Plain);
    assert_eq!(
        config_csv_decision("run-max-tokens"),
        ConfigCsvDecision::Store
    );
    assert_eq!(
        classify_config_key("run-max-seconds"),
        ConfigKeyClass::Plain
    );
    assert!(!is_sensitive_key("run-max-tokens"));
    assert!(!is_sensitive_key("run-max-seconds"));
    assert!(
        is_sensitive_key("run-max-token"),
        "the singular word is still a credential"
    );
}

#[test]
fn matching_splits_separators_and_camel_case() {
    for key in [
        "llm-key", "llm_key", "LLM_KEY", "llmKey", "APIKey", "apikey",
    ] {
        assert!(
            matches_sensitive_word(key),
            "{key} carries a credential word"
        );
        assert!(is_sensitive_key(key), "{key} must route to Vault");
    }
    for key in ["keyboard-layout", "tokenizer", "keywords", "max-tokens"] {
        assert!(
            !matches_sensitive_word(key),
            "{key} contains no credential word"
        );
    }
}

#[test]
fn unknown_sensitive_key_is_reported_not_ignored() {
    let class = classify_config_key("brand-new-provider-token");
    assert_eq!(class, ConfigKeyClass::Unpinned);
    assert_ne!(class, ConfigKeyClass::Plain);
    assert!(matches_sensitive_word("brand-new-provider-token"));
    assert_eq!(
        config_csv_decision("brand-new-provider-token"),
        ConfigCsvDecision::RefuseUnpinned
    );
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
            class: ConfigKeyClass::Plain,
            owner: KeyOwner::SettingsLimits,
            reason: "also plain",
        },
    ];
    assert_eq!(
        registry_problems(&duplicated),
        Err(RegistryProblem::ListedInBoth("llm-key".to_string()))
    );
}

#[test]
fn pinning_the_false_positive_as_a_credential_is_refused() {
    // A matching-rule regression that starts catching `run-max-tokens` can no
    // longer be hidden by editing one table row: the guard refuses it.
    let wrong = [PinnedConfigKey {
        key: "run-max-tokens",
        class: ConfigKeyClass::Credential,
        owner: KeyOwner::SettingsLimits,
        reason: "claims a run budget is a credential",
    }];
    assert_eq!(
        registry_problems(&wrong),
        Err(RegistryProblem::StaleClass("run-max-tokens".to_string()))
    );
}

#[test]
fn pinning_a_credential_as_plain_is_refused() {
    let wrong = [PinnedConfigKey {
        key: "llm-key",
        class: ConfigKeyClass::Plain,
        owner: KeyOwner::SettingsModel,
        reason: "claims a credential is plain",
    }];
    assert_eq!(
        registry_problems(&wrong),
        Err(RegistryProblem::StaleClass("llm-key".to_string()))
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

#[test]
fn security_policy_keys_and_aliases_are_recognized() {
    for key in [
        "Require Authentication",
        "require_2fa",
        "session-timeout",
        "Encryption At Rest",
        "Audit Log Retention Days",
        "Consent Required",
        "cors-allowed-origins",
        "PII Detection Enabled",
    ] {
        assert!(is_security_policy_key(key), "{key} must be a security policy key");
    }
    for key in ["run-max-tokens", "llm-model", "history-limit", "max-tokens", "locale"] {
        assert!(!is_security_policy_key(key), "{key} is an ordinary preference");
    }
}
