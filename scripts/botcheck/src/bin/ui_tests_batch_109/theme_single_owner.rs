use super::support::{
    captures_all, count_regex, exists, forbid_match, line_count, ordered_all, read,
    require_match, require_text, span, suite,
};
use regex::Regex;
use std::collections::HashSet;

const RESOLVER: &str = "identity/theme.js";
const MANAGER: &str = "js/theme-manager.js";
const SHELLS: [&str; 2] = ["desktop.html", "assistant/assistant.html"];
const CONSUMERS: [&str; 12] = [
    MANAGER,
    "desktop.html",
    "assistant/assistant.html",
    "desktop-inline/04_auth_fullscreen_a.js",
    "js/base/01_product_config.js",
    "js/base/02_theme.js",
    "js/control-center.js",
    "settings/main/05_ui_bindings.js",
    "settings/main/07_appearance.js",
    "settings/settings-preferences.js",
    "settings/settings-preview.js",
    "assistant/modules/09b_patterns.js",
];

const THEME_WRITE: &str = r#"setAttribute\(\s*["']data-theme["']"#;
const SCHEME_WRITE: &str = r#"setAttribute\(\s*["']data-color-scheme["']"#;
const ROOT_DATASET_WRITE: &str =
    r#"(?:document\.documentElement|root)\.dataset\.(?:theme|colorScheme)\s*=(?:[^=]|$)"#;

fn css_rule<'a>(source: &'a str, selector: &str) -> &'a str {
    let marker = format!("{selector} {{");
    span(source, &marker, "}", "css rule")
}

#[test]
fn one_shipped_appearance_owner_sets_accent_and_resolved_scheme() {
    let owner = suite(RESOLVER);
    assert_eq!(
        count_regex(&owner, THEME_WRITE, "accent writes"),
        1,
        "exactly one root accent writer"
    );
    assert_eq!(
        count_regex(&owner, SCHEME_WRITE, "scheme writes"),
        2,
        "resolver writes scheme in applyAttributes and login refresh"
    );
    let apply = span(
        &owner,
        "function applyAttributes(",
        "function stylesheet(",
        "applyAttributes",
    );
    assert_eq!(
        count_regex(apply, THEME_WRITE, "apply accent"),
        1,
        "shared painter writes root accent"
    );
    assert_eq!(
        count_regex(apply, SCHEME_WRITE, "apply scheme"),
        1,
        "shared painter writes resolved scheme"
    );
    require_text(
        apply,
        "root.style.colorScheme = state.resolvedScheme",
        "native controls use resolved scheme",
    );
    require_text(
        apply,
        "window.GBIdentity?.applyChoice(root, state.custom, state.resolvedScheme)",
        "same painter applies custom accents",
    );

    for file in CONSUMERS {
        let source = suite(file);
        assert_eq!(
            count_regex(&source, THEME_WRITE, "consumer theme write"),
            0,
            "{file} delegates accent writes"
        );
        assert_eq!(
            count_regex(&source, SCHEME_WRITE, "consumer scheme write"),
            0,
            "{file} delegates scheme writes"
        );
        forbid_match(
            &source,
            ROOT_DATASET_WRITE,
            &format!("{file} delegates root dataset writes"),
        );
    }

    for file in SHELLS {
        let source = suite(file);
        let head = span(&source, "<head>", "</head>", "shell head");
        require_match(
            head,
            r#"<script\s+src="/suite/identity/theme\.js[^"]*"\s+data-suite-appearance></script>"#,
            &format!("{file} loads shared appearance"),
        );
        let load = match head.find("/suite/identity/theme.js") {
            Some(at) => at,
            None => {
                assert!(false, "{file}: missing theme script load");
                0
            }
        };
        let boot = match head.find("window.GBThemeState.boot()") {
            Some(at) => at,
            None => {
                assert!(false, "{file}: missing theme boot");
                0
            }
        };
        assert!(boot > load, "{file} boots shared resolver after loading it");
        assert!(
            !head.contains("/suite/js/theme-scheme.js"),
            "{file} does not mount a second scheme owner"
        );
    }

    for file in [RESOLVER, MANAGER] {
        let lines = line_count(&suite(file));
        assert!(lines < 450, "{file} stays under 450 lines, got {lines}");
    }
}

#[test]
fn one_versioned_write_path_and_ordered_legacy_migration() {
    let owner = suite(RESOLVER);
    let read_fn = span(&owner, "function read()", "function sameChoice(", "read()");
    let write_fn = span(&owner, "function write(", "function resolve(", "write()");
    let sources = [
        "localStorage.getItem(STORAGE_KEY)",
        "state?.version === VERSION",
        "localStorage.getItem(\"gb-theme\")",
        "localStorage.getItem(\"gb-theme-\" + bot)",
        "localStorage.getItem(\"gb-theme-data-\" + bot)",
        "localStorage.getItem(\"gb-accent\")",
        "write(migrated)",
    ];
    ordered_all(read_fn, &sources, "legacy migration sequence");

    require_text(
        &owner,
        "const STORAGE_KEY = \"gb-appearance\"",
        "single appearance storage record",
    );
    require_text(
        write_fn,
        "JSON.stringify({ version: VERSION, ...choice })",
        "versioned preference",
    );
    assert_eq!(
        count_regex(&owner, r"localStorage\.setItem\(", "appearance writes"),
        1,
        "resolver writes one key"
    );
    require_text(
        write_fn,
        "localStorage.setItem(STORAGE_KEY, value)",
        "canonical storage key",
    );
    for file in CONSUMERS {
        forbid_match(
            &suite(file),
            r#"localStorage\s*\.\s*setItem\(\s*["'`]gb-(?:theme|accent|appearance)\b"#,
            &format!("{file} cannot bypass appearance persistence"),
        );
    }

    let resolve_fn = span(&owner, "function resolve(", "function hasSheet(", "resolve()");
    require_text(resolve_fn, "scheme, accent", "scheme and accent independent");
    require_text(resolve_fn, "scheme === \"system\"", "only System uses OS polarity");
    assert_eq!(
        count_regex(
            &owner,
            r#"matchMedia\("\(prefers-color-scheme: dark\)"\)"#,
            "media query"
        ),
        1,
        "one media query per owner"
    );
}

#[test]
fn named_accents_inherit_shared_neutral_roles() {
    let tokens = suite("css/identity-tokens.css");
    let light = css_rule(&tokens, ":root");
    let dark = css_rule(&tokens, ":root[data-color-scheme=\"dark\"]");
    require_text(light, "color-scheme: light", "light tokens style native controls");
    require_text(dark, "color-scheme: dark", "dark tokens style native controls");
    for role in ["--id-paper:", "--id-ink:", "--id-line:"] {
        assert!(light.contains(role), "{role} in light scheme");
        assert!(dark.contains(role), "{role} in dark scheme");
    }
    require_text(
        light,
        "--id-accent: #F28C28;",
        "Default keeps design system accent",
    );
    require_text(
        light,
        "--id-focus: 0 0 0 2px var(--id-accent-text);",
        "focus tracks accent text",
    );

    let default_css = suite("public/themes/default.css");
    let defaults = css_rule(
        &default_css,
        ":root[data-theme][data-color-scheme]",
    );
    for alias in [
        "--background: var(--id-paper);",
        "--bg: var(--id-paper);",
        "--foreground: var(--id-ink);",
        "--text: var(--id-ink);",
        "--border-color: var(--id-line);",
    ] {
        require_text(defaults, alias, "legacy role tied to identity tokens");
    }

    for id in ["light", "carbon", "high-contrast", "3dbevel"] {
        let css = suite(&format!("public/themes/{id}.css"));
        let selector = format!(":root[data-theme=\"{id}\"]");
        let dark_selector = format!("{selector}[data-color-scheme=\"dark\"]");
        for rule in [css_rule(&css, &selector), css_rule(&css, &dark_selector)] {
            assert!(
                rule.contains("--id-accent:"),
                "{id} retains scheme-aware accent"
            );
            assert!(
                rule.contains("--id-accent-text:"),
                "{id} retains accessible accent text"
            );
            forbid_match(
                rule,
                r"--id-(?:paper|ink|line|surface|focus|radius)[\w-]*\s*:",
                &format!("{id} inherits neutral and layout tokens"),
            );
        }
    }
}

#[test]
fn selector_catalog_and_public_apis_match_resolver() {
    let owner = suite(RESOLVER);
    let manager = suite(MANAGER);
    let catalog = span(&manager, "const themes = [", "];", "theme catalog");
    let ids = captures_all(catalog, r#"\bid:\s*"([^"]+)""#, "theme ids");
    let allowed_section = span(&owner, "const ACCENTS = new Set([", "]);", "accents");
    let allowed = captures_all(allowed_section, r#""([^"]+)""#, "allowed accents");
    assert!(ids.len() >= 30, "shipped theme catalog survives");
    let unique: HashSet<&String> = ids.iter().collect();
    assert_eq!(unique.len(), ids.len(), "selector IDs are unique");
    let mut sorted_ids = ids.clone();
    sorted_ids.sort();
    let mut sorted_allowed = allowed.clone();
    sorted_allowed.sort();
    assert_eq!(
        sorted_ids.join(","),
        sorted_allowed.join(","),
        "every selector ID accepted by resolver"
    );
    for id in &ids {
        let rel = format!("botui/ui/suite/public/themes/{id}.css");
        assert!(exists(&rel), "missing theme asset {id}");
    }

    let api = span(
        &manager,
        "const api = {",
        "window.ThemeManager = api;",
        "ThemeManager api",
    );
    for name in [
        "init",
        "loadTheme",
        "setThemeFromServer",
        "loadSavedTheme",
        "applyCustomizations",
        "subscribe",
        "getAvailableThemes",
    ] {
        let pattern = format!(r"\b{}[(),:]", name);
        let rx = match Regex::new(&pattern) {
            Ok(rx) => rx,
            Err(error) => {
                assert!(false, "bad regex {pattern}: {error}");
                continue;
            }
        };
        assert!(rx.is_match(api), "preserve ThemeManager.{name}");
    }
    for binding in [
        "get: state.get",
        "current: state.current",
        "currentScheme: state.currentScheme",
    ] {
        require_text(api, binding, "adapter delegates state getter");
    }
    require_text(
        &owner,
        "window.GBThemeState = window.GBTheme = api;",
        "shared and legacy globals",
    );
    require_text(
        &owner,
        "new CustomEvent(\"gb:themechange\"",
        "shared change event",
    );
    require_text(
        &manager,
        "translate(\"theme-high-contrast\", theme.name)",
        "translated high-contrast label",
    );
}
