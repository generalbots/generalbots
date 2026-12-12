//! The attendant switches are read from the settings store (#3239).

use std::collections::HashMap;

use super::LlmAssistConfig;

fn store(pairs: &[(&str, &str)]) -> HashMap<String, String> {
    pairs
        .iter()
        .map(|(key, value)| ((*key).to_string(), (*value).to_string()))
        .collect()
}

fn from(pairs: &[(&str, &str)]) -> LlmAssistConfig {
    let values = store(pairs);
    LlmAssistConfig::from_lookup(|key| values.get(key).cloned())
}

#[test]
fn an_empty_store_turns_every_switch_off() {
    let config = from(&[]);
    assert!(!config.any_enabled());
}

#[test]
fn every_attendant_key_maps_to_its_switch() {
    let config = from(&[
        ("attendant-llm-tips", "true"),
        ("attendant-polish-message", "true"),
        ("attendant-smart-replies", "true"),
        ("attendant-auto-summary", "true"),
        ("attendant-sentiment-analysis", "true"),
    ]);
    assert!(config.tips_enabled);
    assert!(config.polish_enabled);
    assert!(config.smart_replies_enabled);
    assert!(config.auto_summary_enabled);
    assert!(config.sentiment_enabled);
    assert!(config.any_enabled());
}

#[test]
fn a_switch_off_value_keeps_its_feature_disabled() {
    let config = from(&[
        ("attendant-llm-tips", "false"),
        ("attendant-polish-message", "0"),
        ("attendant-smart-replies", "no"),
        ("attendant-auto-summary", "off"),
        ("attendant-sentiment-analysis", ""),
    ]);
    assert!(!config.any_enabled());
}

#[test]
fn a_settings_screen_style_value_is_accepted() {
    // Settings writes booleans as `true`/`false`, but an imported or hand-typed
    // row may come as `1`, `yes`, `on` — all of them mean the switch is on.
    for value in ["true", "TRUE", " 1 ", "yes", "On"] {
        let config = from(&[("attendant-llm-tips", value)]);
        assert!(config.tips_enabled, "'{value}' must enable the switch");
    }
    for value in ["false", "0", "", "maybe"] {
        let config = from(&[("attendant-llm-tips", value)]);
        assert!(!config.tips_enabled, "'{value}' must not enable the switch");
    }
}

#[test]
fn an_identity_key_in_the_store_is_not_a_switch() {
    // #3239 — identity moved to `.gbot` / the bot record. A leftover
    // `bot-system-prompt` row cannot turn a feature on or off.
    let config = from(&[
        ("bot-system-prompt", "You are a clerk."),
        ("bot-name", "Attendance XRM Bot"),
        ("bot-description", "Hybrid support"),
    ]);
    assert!(!config.any_enabled());
}
