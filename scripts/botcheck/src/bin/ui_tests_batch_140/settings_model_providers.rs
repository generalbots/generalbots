//! Source/locale/hygiene port of `issue_4174_settings_model_providers_offline.js`.

use super::support::{
    forbid_match, line_count, locale_catalog, read, require_match, require_text, LOCALES,
};
use regex::Regex;
use std::collections::BTreeSet;

const PROVIDERS_JS: &str = "botui/ui/suite/settings/settings-model-providers.js";
const KEY_MODELS_JS: &str = "botui/ui/suite/settings/settings-model-key-models.js";
const MODEL_JS: &str = "botui/ui/suite/settings/settings-model.js";
const JS_TEST: &str = "botui/ui/suite/tests/issue_4174_settings_model_providers_offline.js";
const MODEL_CONFIG_RS: &str = "botserver/crates/botsettings/src/model_config/mod.rs";
const ACCOUNTS_RS: &str = "botserver/crates/botsettings/src/model_config/accounts.rs";
const TEST_ENDPOINT_RS: &str = "botserver/crates/botsettings/src/model_config/test_endpoint.rs";

fn collect_localizable_keys(source: &str) -> BTreeSet<String> {
    let mut used = BTreeSet::new();
    let t_rx = match Regex::new(r#"\bt\("([a-z0-9-]+)""#) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad t() key regex: {error}");
            return used;
        }
    };
    let desc_rx = match Regex::new(r#"dk:\s*"([a-z0-9-]+)""#) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad desc key regex: {error}");
            return used;
        }
    };
    for caps in t_rx.captures_iter(source) {
        if let Some(key) = caps.get(1) {
            used.insert(key.as_str().to_string());
        }
    }
    for caps in desc_rx.captures_iter(source) {
        if let Some(key) = caps.get(1) {
            used.insert(key.as_str().to_string());
        }
    }
    used
}

fn captured_value(pattern: &str, text: &str) -> String {
    let rx = match Regex::new(pattern) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad regex {pattern}: {error}");
            return String::new();
        }
    };
    match rx.captures(text).and_then(|caps| caps.get(1)) {
        Some(capture) => capture.as_str().to_string(),
        None => String::new(),
    }
}

#[test]
fn settings_provider_sources_and_server_contracts_match() {
    let providers = read(PROVIDERS_JS);
    let key_models = read(KEY_MODELS_JS);
    let model = read(MODEL_JS);
    let model_config = read(MODEL_CONFIG_RS);
    let accounts = read(ACCOUNTS_RS);
    let test_endpoint = read(TEST_ENDPOINT_RS);

    require_text(
        &providers,
        "C.json(\"/api/llm/accounts/models\", { method: \"POST\"",
        "own-key picker posts /api/llm/accounts/models",
    );
    require_text(
        &providers,
        "cfg.endpoint || cfg.endpoint_host",
        "saved endpoint is prefilled from GET /api/llm/config endpoint",
    );
    require_match(
        &model_config,
        r#""endpoint":\s*url"#,
        "GET /api/llm/config returns the saved endpoint URL",
    );
    require_text(
        &accounts,
        ".route(\"/api/llm/accounts/models\", routing::post(handle_models))",
        "server registers POST /api/llm/accounts/models",
    );
    require_text(
        &accounts,
        "select_key(&load().await, &req.url, Some(&req.id))",
        "custom-provider model lookup uses the saved account key",
    );
    require_text(
        &test_endpoint,
        "key_for_host_or_provider",
        "connection test falls back to a saved account key",
    );
    require_text(&key_models, "ctx.storedKey", "per-key discovery accepts stored key");
    require_text(&key_models, "account.has_key", "per-key discovery reads account key state");
    require_text(
        &model,
        "cfg.endpoint || cfg.endpoint_host",
        "legacy own-key fallback shows the saved endpoint URL",
    );
    require_text(&providers, "gb-prov-row", "provider row class");
    require_text(&providers, "gb-prov-org", "organization provider row");
    require_text(&providers, " is-on", "active provider row state");
    require_text(&providers, "Other model…", "manual fallback option");
}

#[test]
fn settings_provider_keys_exist_in_all_ten_locale_catalogs() {
    let providers = read(PROVIDERS_JS);
    let key_models = read(KEY_MODELS_JS);
    let mut used = BTreeSet::new();
    for source in [&providers, &key_models] {
        used.extend(collect_localizable_keys(source));
    }
    let keys: Vec<String> = used.into_iter().collect();
    assert!(
        keys.len() > 40,
        "provider picker has localizable keys: {}",
        keys.len()
    );
    let en_catalog = locale_catalog("en", "ui-settings.ftl");
    let en_intro = captured_value(r"(?m)^mdl-prov-intro = (.+)$", &en_catalog);
    for locale in LOCALES {
        let catalog = locale_catalog(locale, "ui-settings.ftl");
        let missing: Vec<&String> = keys
            .iter()
            .filter(|key| {
                let pattern = format!("(?m)^{key} = .+");
                match Regex::new(&pattern) {
                    Ok(rx) => !rx.is_match(&catalog),
                    Err(_) => true,
                }
            })
            .collect();
        assert!(
            missing.is_empty(),
            "provider strings missing in {locale}: {missing:?}"
        );
        if locale != &"en" {
            let intro = captured_value(r"(?m)^mdl-prov-intro = (.+)$", &catalog);
            assert!(
                !intro.is_empty() && intro != en_intro,
                "provider intro not translated in {locale}: {intro:?}"
            );
        }
    }
    assert!(!en_intro.is_empty(), "English provider intro exists");
}

#[test]
fn settings_provider_files_stay_under_450_lines_and_load_no_cdn() {
    for file in [PROVIDERS_JS, KEY_MODELS_JS, JS_TEST] {
        let text = read(file);
        let lines = line_count(&text);
        assert!(lines < 450, "{file} has {lines} lines (limit 450)");
    }
    let test_source = read(JS_TEST);
    forbid_match(
        &test_source,
        r"(?i)(https?:)?//(cdn|unpkg|jsdelivr)",
        "test loads no CDN",
    );
}
