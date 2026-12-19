//! Offline Rust botcheck contract/regression for #4376: Settings — Display
//! Language selection, active state, in-place translation and persistence.
//!
//! Reads the shipped browser sources, server route and locale catalogues only;
//! no Node, Python, browser, server or build step is started.

use std::fs;
use std::path::{Path, PathBuf};

const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

const SHIPPED_LOCALES: [&str; 10] = [
    "en", "pt-BR", "es", "zh-CN", "fr", "de", "it", "ru", "ja", "ko",
];

const LANGUAGE_LABEL_KEYS: [&str; 9] = [
    "language-portuguese-brazil",
    "language-spanish",
    "language-chinese-simplified",
    "language-french",
    "language-german",
    "language-italian",
    "language-russian",
    "language-japanese",
    "language-korean",
];

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

fn read(relative: &str) -> String {
    let path = repo_root().join(relative);
    fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()))
}

fn slice_between<'a>(source: &'a str, start: &str, end: &str, label: &str) -> &'a str {
    let start_at = source
        .find(start)
        .unwrap_or_else(|| panic!("missing {label} start: {start}"));
    let rest = &source[start_at..];
    let end_at = rest
        .find(end)
        .unwrap_or_else(|| panic!("missing {label} end: {end}"));
    &rest[..end_at]
}

fn contains(source: &str, needle: &str, label: &str) {
    assert!(
        source.contains(needle),
        "{label}: missing `{needle}`"
    );
}

fn absent(source: &str, needle: &str, label: &str) {
    assert!(
        !source.contains(needle),
        "{label}: unexpected `{needle}`"
    );
}

fn data_locale_values(html: &str) -> Vec<String> {
    let marker = "data-locale=\"";
    let mut values = Vec::new();
    let mut rest = html;
    while let Some(at) = rest.find(marker) {
        let after = &rest[at + marker.len()..];
        let end = after
            .find('"')
            .unwrap_or_else(|| panic!("unterminated data-locale attribute"));
        values.push(after[..end].to_string());
        rest = &after[end + 1..];
    }
    values
}

#[test]
fn settings_language_offers_exactly_the_shipped_ten_locales() {
    let partial = read("botui/ui/suite/settings/partials/02_language.html");
    let expected: Vec<String> = SHIPPED_LOCALES.iter().map(|code| code.to_string()).collect();
    assert_eq!(
        data_locale_values(&partial),
        expected,
        "Language options must be the exact shipped locale list, in order"
    );
    for code in SHIPPED_LOCALES {
        contains(
            &partial,
            &format!("selectLanguage('{code}', this)"),
            "language option wiring",
        );
    }

    // The active choice is rendered by `.active` + CSS. Inline border,
    // background or check opacity would override that class and leave the
    // previous choice visually selected after a switch.
    absent(
        &partial,
        "style=\"opacity: 0;\"",
        "check mark hidden inline instead of by active state",
    );
    absent(
        &partial,
        "background: var(--id-paper); border: 2px solid var(--id-line);",
        "button inline border/background masking the active class",
    );

    let css = read("botui/ui/suite/settings/settings-panels.css");
    contains(
        &css,
        ".language-option.active {",
        "shared active-option styling exists",
    );
    contains(
        &css,
        ".language-option.active .lang-check {",
        "active check mark is driven by the active class",
    );
}

#[test]
fn language_switch_uses_one_active_class_and_aria_state() {
    let partial = read("botui/ui/suite/settings/partials/02_language.html");
    let inline_script = slice_between(&partial, "<script>", "</script>", "language script");
    contains(
        &inline_script,
        "btn.classList.toggle('active', isActive);",
        "inline initializer marks exactly one option active",
    );
    contains(
        &inline_script,
        "btn.setAttribute('aria-pressed', isActive ? 'true' : 'false');",
        "inline initializer exposes pressed state",
    );
    contains(
        &inline_script,
        "window.addEventListener('localeChanged', syncFromLocaleEvent);",
        "inline initializer follows runtime locale changes",
    );
    contains(
        &inline_script,
        "window.addEventListener('i18n:localeChanged', syncFromLocaleEvent);",
        "inline initializer follows canonical i18n locale changes",
    );
    contains(
        &inline_script,
        "localStorage.setItem('gb-locale', locale);",
        "selecting a language persists gb-locale",
    );
    contains(
        &inline_script,
        "window.i18n.setLocale(locale)",
        "selecting a language uses the translation service in place",
    );
    absent(
        &inline_script,
        ".style.borderColor",
        "inline style border override",
    );
    absent(
        &inline_script,
        ".style.background",
        "inline style background override",
    );
    absent(
        &inline_script,
        ".style.opacity",
        "inline style check opacity override",
    );

    let appearance = read("botui/ui/suite/settings/main/07_appearance.js");
    contains(
        &appearance,
        "function markLanguage(locale) {",
        "main settings module owns active-state marking",
    );
    contains(
        &appearance,
        "opt.classList.toggle(\"active\", active);",
        "main settings module toggles the active class",
    );
    contains(
        &appearance,
        "opt.setAttribute(\"aria-pressed\", active ? \"true\" : \"false\");",
        "main settings module updates pressed state",
    );
    contains(
        &appearance,
        "window.selectLanguage = function",
        "language switch stays wired",
    );
    contains(
        &appearance,
        "window.i18n.setLocale(locale)",
        "main selectLanguage translates in place",
    );

    let bindings = read("botui/ui/suite/settings/main/05_ui_bindings.js");
    contains(
        &bindings,
        "function initLanguageSettings() {",
        "settings boot restores the language choice",
    );
    contains(
        &bindings,
        "window.i18n.getLocale()",
        "settings boot falls back to the active interface locale",
    );
    contains(
        &bindings,
        "opt.classList.toggle(\"active\", active);",
        "settings boot toggles one active option",
    );
    contains(
        &bindings,
        "opt.setAttribute(\"aria-pressed\", active ? \"true\" : \"false\");",
        "settings boot updates pressed state",
    );
}

#[test]
fn i18n_switches_in_place_and_persists_the_resolved_locale() {
    let i18n = read("botui/ui/suite/js/i18n.js");
    let set_locale = slice_between(
        &i18n,
        "async function setLocale(locale) {",
        "function setupBodyListeners() {",
        "setLocale",
    );
    contains(
        &set_locale,
        "localStorage.setItem(STORAGE_KEY, locale);",
        "setLocale persists the browser profile choice",
    );
    contains(
        &set_locale,
        "await loadTranslations(locale);",
        "setLocale reloads the catalogue for the new locale",
    );
    contains(
        &set_locale,
        "window.__gbI18nShared.translatePage();",
        "setLocale retranslates settings labels without a reload",
    );
    contains(
        &set_locale,
        "document.documentElement.setAttribute(\"lang\", locale);",
        "setLocale updates the page language",
    );
    contains(
        &set_locale,
        "new CustomEvent(\"localeChanged\"",
        "setLocale notifies the launcher and windows",
    );
    contains(
        &set_locale,
        "new CustomEvent(\"i18n:localeChanged\"",
        "setLocale notifies i18n listeners",
    );
    contains(
        &set_locale,
        "fetch(\"/api/i18n/preference\"",
        "setLocale persists the user preference",
    );

    let init_persist = slice_between(
        &i18n,
        "gbLog.debug(`i18n: Detected locale: ${locale}`);",
        "const lang = currentLocale.split(\"-\")[0];",
        "init locale persistence",
    );
    contains(
        &init_persist,
        "if (!localStorage.getItem(STORAGE_KEY) && currentLocale === locale)",
        "boot persists only a resolved locale when no profile choice existed",
    );
    contains(
        &init_persist,
        "localStorage.setItem(STORAGE_KEY, currentLocale);",
        "boot writes the resolved locale so Settings matches the interface",
    );
    contains(
        &i18n,
        "getLocale: getCurrentLocale,",
        "active locale is readable by the settings surface",
    );
}

#[test]
fn language_switch_keeps_regional_formats_and_workspace_data_untouched() {
    let partial = read("botui/ui/suite/settings/partials/02_language.html");
    let inline_script = slice_between(&partial, "<script>", "</script>", "language script");
    contains(&partial, "id=\"date-format-select\"", "date format select");
    contains(&partial, "id=\"time-format-select\"", "time format select");
    contains(
        &partial,
        "onchange=\"changeDateFormat(this.value)\"",
        "date format wiring",
    );
    contains(
        &partial,
        "onchange=\"changeTimeFormat(this.value)\"",
        "time format wiring",
    );
    absent(
        &inline_script,
        "gb-date-format",
        "language switch must not rewrite date format",
    );
    absent(
        &inline_script,
        "gb-time-format",
        "language switch must not rewrite time format",
    );
    absent(
        &inline_script,
        "/api/files",
        "language switch must not touch workspace files",
    );
    absent(
        &inline_script,
        "/api/workspace",
        "language switch must not touch workspace data",
    );
    absent(
        &inline_script,
        "localStorage.removeItem",
        "language switch must not clear user settings",
    );

    let actions = read("botui/ui/suite/settings/settings-actions.js");
    contains(
        &actions,
        "'date-format-select': 'gb-date-format'",
        "date format is restored from its own key",
    );
    contains(
        &actions,
        "'time-format-select': 'gb-time-format'",
        "time format is restored from its own key",
    );
    contains(
        &actions,
        "if (select && saved) select.value = saved;",
        "saved date/time selections are restored into the controls",
    );

    let i18n = read("botui/ui/suite/js/i18n.js");
    let set_locale = slice_between(
        &i18n,
        "async function setLocale(locale) {",
        "function setupBodyListeners() {",
        "setLocale",
    );
    absent(
        &set_locale,
        "gb-date-format",
        "i18n switch must not rewrite date format",
    );
    absent(
        &set_locale,
        "gb-time-format",
        "i18n switch must not rewrite time format",
    );
    absent(
        &set_locale,
        "/api/files",
        "i18n switch must not call workspace file APIs",
    );
    absent(
        &set_locale,
        "/api/workspace",
        "i18n switch must not call workspace APIs",
    );

    let routes = read("botserver/crates/botcore/src/i18n/routes.rs");
    contains(
        &routes,
        "/api/i18n/preference",
        "preference route is registered",
    );
    contains(
        &routes,
        "preference_key = 'locale'",
        "preference lookup is scoped to the locale key",
    );
    contains(
        &routes,
        "INSERT INTO user_preferences",
        "language persistence is a user preference",
    );
    absent(&routes, "UPDATE bots", "language persistence must not update bots");
    absent(
        &routes,
        "UPDATE cloud_workspaces",
        "language persistence must not update workspaces",
    );
}

#[test]
fn every_locale_catalog_has_language_labels_and_changed_toast() {
    for locale in LOCALES {
        let settings = read(&format!("botlib/locales/{locale}/ui-settings.ftl"));
        for key in [
            "settings-language",
            "settings-language-desc",
            "settings-language-changed",
        ] {
            contains(
                &settings,
                &format!("{key} = "),
                &format!("{locale} settings language key {key}"),
            );
        }

        let labels = read(&format!("botlib/locales/{locale}/apps.ftl"));
        for key in LANGUAGE_LABEL_KEYS {
            contains(
                &labels,
                &format!("{key} = "),
                &format!("{locale} language label key {key}"),
            );
        }
    }
}
