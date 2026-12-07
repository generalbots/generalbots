//! The `config.csv` key table must stay complete and consistent (#3240).

use super::mapping::{
    key_mapping, mapping_problems, KeyTarget, MappingProblem, SettingsSurface, KEY_ROWS,
};

/// The inventory of keys the server read through `get_config` /
/// `get_config_value` / `get_all_config` call sites (measured 2026-12-05 in
/// `botsecurity-crypto/src/secrets/config_key_registry_tests.rs`). The importer
/// table must cover every one of them, because the file is no longer read.
const MEASURED_CONFIG_KEYS: [&str; 88] = [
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

#[test]
fn table_has_no_duplicate_lowercase_or_reasonless_row() {
    assert_eq!(mapping_problems(&KEY_ROWS), Ok(()));
    assert!(
        KEY_ROWS.len() >= 88,
        "the table must cover the measured keys"
    );
}

#[test]
fn every_measured_key_has_an_owner() {
    for key in MEASURED_CONFIG_KEYS {
        let mapping = key_mapping(key)
            .unwrap_or_else(|| panic!("'{key}' is read by the server but has no owner"));
        assert!(!mapping.note.trim().is_empty(), "{key} has no reason");
    }
}

#[test]
fn lookup_is_case_and_whitespace_insensitive() {
    assert!(key_mapping("  LLM-MODEL ").is_some());
    assert_eq!(
        key_mapping("llm-model").map(|row| row.key),
        Some("llm-model")
    );
}

#[test]
fn a_sensitive_key_is_never_imported_into_settings() {
    for key in [
        "llm-key",
        "openai-key",
        "whatsapp_api_key",
        "teams-app-password",
    ] {
        let mapping = key_mapping(key).unwrap_or_else(|| panic!("{key} is not mapped"));
        assert!(
            !matches!(mapping.target, KeyTarget::Settings(_)),
            "{key} is a credential and must go to Vault, not the settings store"
        );
        assert!(matches!(mapping.target, KeyTarget::Credential(_)));
    }
    // #3234 — a false positive of the sensitive-word rule is a limit, not a
    // secret: the shim imports it into Settings > Limits.
    let run_budget = key_mapping("run-max-tokens").unwrap_or_else(|| panic!("not mapped"));
    assert_eq!(
        run_budget.target,
        KeyTarget::Settings(SettingsSurface::Limits)
    );
}

#[test]
fn the_model_panel_owns_the_cache_and_the_engine_flags_are_derived() {
    // #3236 — the five values Settings > Model edits after the model choice.
    // They are settings, so the importer still copies an old CSV row into the
    // store the panel reads.
    for key in [
        "llm-cache",
        "llm-cache-semantic",
        "llm-cache-threshold",
        "llm-cache-ttl",
        "llm-temperature",
    ] {
        let mapping = key_mapping(key).unwrap_or_else(|| panic!("{key} is not mapped"));
        assert_eq!(
            mapping.target,
            KeyTarget::Settings(SettingsSurface::Model),
            "{key} is a Settings > Model value, not a credential or a derived key"
        );
    }
    // …and the twelve `llm-server-*` flags are read-only: the installed engine
    // and this computer own them, so importing a CSV copy would pin a stale
    // value the next engine update never touches.
    for key in [
        "llm-server",
        "llm-server-path",
        "llm-server-ctx-size",
        "llm-server-gpu-layers",
        "llm-server-parallel",
        "llm-server-ubatch-size",
        "llm-server-cont-batching",
        "llm-server-mlock",
        "llm-server-no-mmap",
        "llm-server-reasoning-format",
        "llm-server-n-moe",
        "llm-server-n-predict",
    ] {
        let mapping = key_mapping(key).unwrap_or_else(|| panic!("{key} is not mapped"));
        assert!(
            matches!(mapping.target, KeyTarget::Derived(_)),
            "{key} must be derived from the engine, never imported"
        );
    }
}

#[test]
fn engine_and_installer_values_are_derived_not_imported() {
    for key in [
        "llm-server-ctx-size",
        "llm-server-gpu-layers",
        "botmodels-host",
        "vectordb-url",
        "data-dir",
        "cors-allowed-origins",
    ] {
        let mapping = key_mapping(key).unwrap_or_else(|| panic!("{key} is not mapped"));
        assert!(
            matches!(mapping.target, KeyTarget::Derived(_)),
            "{key} must be derived, importing would pin a stale value"
        );
    }
}

#[test]
fn bot_identity_belongs_to_the_gbot_prompts_and_the_bot_record() {
    // #3239 — the prompt is the `.gbot` file the chat pipeline answers with.
    for key in ["system-prompt", "bot-system-prompt"] {
        let mapping = key_mapping(key).unwrap_or_else(|| panic!("{key} is not mapped"));
        assert_eq!(mapping.target, KeyTarget::PromptFile);
    }
    // The name and the one-line summary are columns of the bot record, written
    // by the bot editor; a CSV copy would be a second, unread owner.
    for key in ["bot-name", "bot-description", "bot_description"] {
        let mapping = key_mapping(key).unwrap_or_else(|| panic!("{key} is not mapped"));
        assert_eq!(mapping.target, KeyTarget::BotRecord);
    }
}

#[test]
fn the_shim_imports_settings_rows_and_nothing_else() {
    // #3240 — the table and the classifier have to agree, row by row: a
    // Settings row the shim refuses would be a key with a screen and no
    // migration path, and a non-Settings row that is imported would put a
    // credential, an identity value or a derived value into the settings store.
    use super::plan::plan_from_content;

    for row in KEY_ROWS {
        let plan = plan_from_content(&format!("{},{}\n", row.key, "value-1"));
        let imported = plan
            .imported
            .iter()
            .any(|setting| setting.entry.key == row.key);
        match row.target {
            KeyTarget::Settings(_) => assert!(
                imported,
                "'{}' is a Settings row but the shim reported it: {:?}",
                row.key,
                plan.dropped
                    .iter()
                    .map(|entry| entry.reason)
                    .collect::<Vec<_>>()
            ),
            other => assert!(
                !imported,
                "'{}' is owned by {} and must never be imported",
                row.key,
                other.owner_label()
            ),
        }
    }
}

#[test]
fn the_validator_rejects_a_duplicate_lowercase_and_reasonless_row() {
    use super::mapping::KeyMapping;
    let row = |key: &'static str, note: &'static str| KeyMapping {
        key,
        target: KeyTarget::PromptFile,
        note,
    };
    assert_eq!(
        mapping_problems(&[row("a", "reason"), row("a", "reason")]),
        Err(MappingProblem::ListedTwice("a".to_string()))
    );
    assert_eq!(
        mapping_problems(&[row("A", "reason")]),
        Err(MappingProblem::NotLowercase("A".to_string()))
    );
    assert_eq!(
        mapping_problems(&[row("a", "  ")]),
        Err(MappingProblem::MissingNote("a".to_string()))
    );
}
