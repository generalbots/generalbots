use super::settings::ProductFetch;
use super::support::{contains, interpolate, order, suite};
use serde_json::json;

struct AboutVm {
    version_text: String,
    has_i18n_attr: bool,
    invoke_calls: Vec<String>,
    state_version: String,
    version_error: bool,
    build_error: bool,
    loaded: bool,
    build_text: String,
    build_hidden: bool,
}

fn usable(value: &Option<String>) -> Option<String> {
    let raw = value.as_deref()?.trim();
    if raw.is_empty() || raw.eq_ignore_ascii_case("unknown") {
        None
    } else {
        Some(raw.to_string())
    }
}

fn resolve_version(
    config_version: &Option<String>,
    meta: &Option<String>,
    update_version: &Option<String>,
    plugin_result: &Option<Option<String>>,
    invoke_calls: &mut Vec<String>,
) -> Option<String> {
    if let Some(version) = usable(config_version) {
        return Some(version);
    }
    if let Some(version) = usable(meta) {
        return Some(version);
    }
    if let Some(version) = usable(update_version) {
        return Some(version);
    }
    if let Some(result) = plugin_result {
        invoke_calls.push("plugin:app|version".into());
        return usable(result);
    }
    None
}

fn about_scenario(
    fetch: ProductFetch,
    meta: Option<&str>,
    update_version: Option<&str>,
    plugin_result: Option<Option<&str>>,
) -> AboutVm {
    let (config, build_error) = match fetch {
        ProductFetch::Ok(value) => (Some(value), false),
        ProductFetch::Fail(_) => (None, true),
    };
    let config_version = config
        .as_ref()
        .and_then(|value| value.get("version"))
        .and_then(|value| value.as_str())
        .map(|value| value.to_string());
    let plugin_owned = plugin_result.map(|value| value.map(|text| text.to_string()));
    let mut invoke_calls = Vec::new();
    let version = resolve_version(
        &config_version,
        &meta.map(|value| value.to_string()),
        &update_version.map(|value| value.to_string()),
        &plugin_owned,
        &mut invoke_calls,
    );
    let version_text = match &version {
        Some(value) => value.clone(),
        None => "Version unavailable — the service did not report one.".to_string(),
    };
    let version_error = version.is_none();
    let mut build_text = String::new();
    let mut build_hidden = true;
    if let Some(cfg) = &config {
        let mut details = Vec::new();
        if let Some(date) = usable(&cfg.get("build_date").and_then(|v| v.as_str()).map(str::to_string)) {
            details.push(interpolate(
                "Built {date}",
                &[("date", date)],
            ));
        }
        if let Some(commit) = usable(&cfg.get("commit").and_then(|v| v.as_str()).map(str::to_string)) {
            details.push(interpolate("commit {hash}", &[("hash", commit)]));
        }
        if !details.is_empty() {
            build_text = details.join(" · ");
            build_hidden = false;
        }
    }
    AboutVm {
        version_text,
        has_i18n_attr: version.is_none(),
        invoke_calls,
        state_version: version.unwrap_or_default(),
        version_error,
        build_error,
        loaded: true,
        build_text,
        build_hidden,
    }
}

#[test]
fn about_version_resolution_and_build_line_reimplemented() {
    let src = suite("about/about-inline.js");
    order(&src, "if (config && usable(config.version))", "document.querySelector('meta[name=\"gb-version\"]')", "config precedes meta");
    order(&src, "document.querySelector('meta[name=\"gb-version\"]')", "if (window.GBUpdate && usable(window.GBUpdate.version))", "meta precedes update module");
    order(&src, "if (window.GBUpdate && usable(window.GBUpdate.version))", "var internals = window.__TAURI_INTERNALS__", "update module precedes plugin");
    contains(&src, "internals.invoke('plugin:app|version')", "plugin version command");
    contains(&src, "Version unavailable — the service did not report one.", "unavailable fallback");
    contains(&src, "versionEl.removeAttribute('data-i18n')", "resolved version releases i18n placeholder");
    contains(&src, "versionError = !version", "version error recorded");
    contains(&src, "buildError = buildError", "build error recorded");
    contains(&src, "about-built-date', 'Built {date}'", "build date label");
    contains(&src, "about-commit', 'commit {hash}'", "commit label");
    contains(&src, "details.join(' · ')", "build details joined");
    contains(&src, "buildEl.hidden = false", "build line unhidden");
    contains(&src, "GBAboutState.loaded = true", "loaded state recorded");

    // meta beats update and plugin, and the plugin is not consulted.
    let meta = about_scenario(
        ProductFetch::Ok(json!({})),
        Some("7.7.7"),
        Some("3.2.1"),
        Some(Some("2.5.0")),
    );
    assert_eq!(meta.version_text, "7.7.7");
    assert!(meta.invoke_calls.is_empty(), "plugin not consulted when meta exists");
    assert!(!meta.has_i18n_attr);

    let from_update = about_scenario(
        ProductFetch::Ok(json!({})),
        None,
        Some("3.2.1"),
        Some(Some("2.5.0")),
    );
    assert_eq!(from_update.version_text, "3.2.1");
    assert!(from_update.invoke_calls.is_empty());

    let from_plugin = about_scenario(
        ProductFetch::Ok(json!({})),
        None,
        None,
        Some(Some("2.5.0")),
    );
    assert_eq!(from_plugin.version_text, "2.5.0");
    assert_eq!(from_plugin.invoke_calls, vec!["plugin:app|version".to_string()]);

    let server_manifest = about_scenario(
        ProductFetch::Ok(json!({"version": "1.4.0"})),
        Some("9.9.9"),
        Some("8.8.8"),
        None,
    );
    assert_eq!(server_manifest.version_text, "1.4.0");

    let unknown_manifest = about_scenario(
        ProductFetch::Ok(json!({"version": "unknown"})),
        Some("9.9.9"),
        None,
        None,
    );
    assert_eq!(unknown_manifest.version_text, "9.9.9");

    let unknown = about_scenario(ProductFetch::Ok(json!({})), None, None, None);
    assert_eq!(unknown.version_text, "Version unavailable — the service did not report one.");
    assert_eq!(unknown.state_version, "");
    assert_eq!(
        unknown.version_error,
        unknown.state_version.is_empty(),
        "unknown version is recorded as an error"
    );
    assert!(unknown.loaded);

    let offline = about_scenario(ProductFetch::Fail(503), Some("6.6.6"), None, None);
    assert_eq!(offline.version_text, "6.6.6");
    assert!(offline.build_error, "failed product request is recorded as build error");

    let build = about_scenario(
        ProductFetch::Ok(json!({
            "name": "General Bots",
            "build_date": "2026-01-02",
            "commit": "abc1234"
        })),
        None,
        None,
        None,
    );
    assert_eq!(build.build_text, "Built 2026-01-02 · commit abc1234");
    assert!(!build.build_hidden);

    let date_only = about_scenario(
        ProductFetch::Ok(json!({"build_date": "2026-01-02"})),
        Some("5.5.5"),
        None,
        None,
    );
    assert_eq!(date_only.build_text, "Built 2026-01-02");
}
