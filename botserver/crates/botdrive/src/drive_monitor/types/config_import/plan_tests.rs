//! Reading a retired `config.csv` into an import plan (#3240).
//!
//! The documented file shape is the one shipped in templates: a `name,value`
//! header, one `key,value` per line and `#` comments.

use super::mapping::KeyTarget;
use super::plan::{plan_from_content, DropReason};

const DOCUMENTED_FILE: &str = "\
name,value
# a comment
llm-model,gpt-5
llm-provider,openai
history-limit,6
run-max-tokens,20000
locale,pt-BR
";

#[test]
fn one_import_maps_every_documented_key() {
    let plan = plan_from_content(DOCUMENTED_FILE);
    let imported: Vec<&str> = plan
        .imported
        .iter()
        .map(|setting| setting.entry.key.as_str())
        .collect();
    assert_eq!(
        imported,
        ["llm-model", "llm-provider", "history-limit", "run-max-tokens", "locale"]
    );
    assert!(plan.dropped.is_empty(), "no documented key may be dropped");
    assert_eq!(plan.digest.len(), 64, "digest is lower-case SHA-256 hex");

    let model = plan
        .imported
        .iter()
        .find(|setting| setting.entry.key == "llm-model")
        .map(|setting| (&setting.entry.value, setting.target));
    assert_eq!(
        model.map(|(value, target)| (value.as_str(), target)),
        Some(("gpt-5", KeyTarget::Settings(super::mapping::SettingsSurface::Model)))
    );
}

#[test]
fn a_credential_a_derived_value_and_an_identity_key_are_reported() {
    let content = "\
key,value
openai-key,sk-not-a-real-key
llm-server-ctx-size,8192
system-prompt,You are a clerk.
totally-new-setting,1
";
    let plan = plan_from_content(content);
    assert!(
        plan.imported.is_empty(),
        "a credential, a derived value, an identity key and an unknown key are never imported"
    );

    let by_key = |key: &str| {
        plan.dropped
            .iter()
            .find(|dropped| dropped.key == key)
            .unwrap_or_else(|| panic!("{key} must be reported, never dropped silently"))
    };

    assert_eq!(by_key("openai-key").reason, DropReason::CredentialInFile);
    assert_eq!(by_key("openai-key").owner, "Integrations > OpenAI");
    assert_eq!(by_key("llm-server-ctx-size").reason, DropReason::DerivedFromStack);
    assert_eq!(by_key("system-prompt").reason, DropReason::PromptFileOwned);
    assert_eq!(by_key("system-prompt").owner, ".gbot prompt files");
    // A key with no owner is reported with its reason, not guessed at.
    assert_eq!(by_key("totally-new-setting").reason, DropReason::UnknownKey);
    assert!(by_key("totally-new-setting").owner.contains("Settings"));
}

#[test]
fn a_sensitive_looking_key_without_a_pinned_rule_is_reported() {
    // #3234 — the classification table is the single rule: an unknown
    // `*-token` key is refused *and* reported instead of being silently stored.
    let plan = plan_from_content("custom-token,abc\nhistory-limit,4\n");
    assert_eq!(plan.imported.len(), 1);
    assert_eq!(plan.imported[0].entry.key, "history-limit");
    assert_eq!(plan.dropped.len(), 1);
    assert_eq!(plan.dropped[0].key, "custom-token");
    assert_eq!(plan.dropped[0].reason, DropReason::UnpinnedSensitiveKey);
    assert!(plan.dropped[0].owner.contains("PINNED_CONFIG_KEYS"));
}

#[test]
fn quoted_spreadsheet_rows_and_duplicates_are_handled() {
    let content = "\"key\",\"value\"\n\"llm-model\",\"first\"\n\"llm-model\",\"second\"\n";
    let plan = plan_from_content(content);
    assert_eq!(plan.imported.len(), 1, "the header is not a setting");
    assert_eq!(plan.imported[0].entry.value, "second", "the last row wins");
}

#[test]
fn an_empty_value_is_reported_and_never_written() {
    let plan = plan_from_content("llm-model,\nhistory-limit,4\n");
    assert_eq!(plan.imported.len(), 1);
    assert_eq!(plan.imported[0].entry.key, "history-limit");
    assert_eq!(plan.dropped.len(), 1);
    assert_eq!(plan.dropped[0].reason, DropReason::EmptyValue);
}

#[test]
fn the_summary_mentions_both_counts() {
    let plan = plan_from_content("llm-model,gpt-5\nopenai-key,x\n");
    let summary = plan.summary();
    assert!(summary.contains("1 key(s) imported"), "{summary}");
    assert!(summary.contains("1 reported"), "{summary}");
}

#[test]
fn the_same_document_plans_identically_twice() {
    let first = plan_from_content(DOCUMENTED_FILE);
    let second = plan_from_content(DOCUMENTED_FILE);
    assert_eq!(first, second, "planning is pure, so a re-run cannot drift");
}
