//! Offline regression contracts for #4171 (security bulletin i18n, fallback
//! metadata and read-only CI validation).
//!
//! Reads the shipped public pages, the ten synthetic/public catalogue fixtures
//! and the checker/workflow sources only. No browser, network or server is
//! started; the DOM assertions below model the loader contract deterministically.

use serde_json::Value;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

const LOCALES: [&str; 10] = [
    "pt-BR", "en", "es", "fr", "de", "it", "ru", "ja", "ko", "zh-CN",
];
const PAGES: [&str; 4] = [
    "security/pages/security/index.html",
    "security/pages/security/advisory.html",
    "security/pages/security/status.html",
    "security/pages/security/hall-of-fame.html",
];
const PAGE_HEADINGS: [(&str, &str, &str, &str); 4] = [
    (
        "security/pages/security/index.html",
        "page-title",
        "Bollettino di sicurezza",
        "Бюллетень безопасности",
    ),
    (
        "security/pages/security/advisory.html",
        "detail-title",
        "GBSA-2026-0001 — Iniezione HTML nella modifica di documenti e fogli di calcolo",
        "GBSA-2026-0001 — Внедрение HTML при редактировании документов и таблиц",
    ),
    (
        "security/pages/security/status.html",
        "status-title",
        "Stato e cronologia di sicurezza",
        "Состояние и история безопасности",
    ),
    (
        "security/pages/security/hall-of-fame.html",
        "hof-title",
        "Hall of fame",
        "Доска почёта",
    ),
];
const INLINE_REPORT_PT_BR: &str =
    "Enviar relatório confidencial por email para a equipe de segurança (security@generalbots.org)";

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(relative: &str) -> String {
    let path = root().join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn catalog(locale: &str) -> Value {
    let source = read(&format!("security/pages/lang/{locale}.json"));
    serde_json::from_str(&source)
        .unwrap_or_else(|error| panic!("{locale}.json is not valid JSON: {error}"))
}

fn catalog_text<'a>(catalog: &'a Value, locale: &str, key: &str) -> &'a str {
    catalog
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("{locale}.json: missing string key {key}"))
}

fn switcher_region<'a>(html: &'a str, page: &str) -> &'a str {
    let nav = html
        .find("class=\"language-switcher\"")
        .unwrap_or_else(|| panic!("{page}: language switcher is missing"));
    let rest = &html[nav..];
    let end = rest
        .find("</nav>")
        .unwrap_or_else(|| panic!("{page}: language switcher is not closed"));
    &rest[..end]
}

#[test]
fn catalogs_cover_all_ten_locales_with_reviewed_it_and_ru_content() {
    let pt = catalog("pt-BR");
    let reference: BTreeSet<String> = pt
        .as_object()
        .unwrap_or_else(|| panic!("pt-BR.json must be an object"))
        .keys()
        .cloned()
        .collect();
    assert!(!reference.is_empty(), "pt-BR.json must have keys");

    for locale in LOCALES {
        let data = catalog(locale);
        let map = data
            .as_object()
            .unwrap_or_else(|| panic!("{locale}.json must be an object"));
        let keys: BTreeSet<String> = map.keys().cloned().collect();
        assert_eq!(keys, reference, "{locale}.json key set differs from pt-BR");
        assert!(
            map.values().all(Value::is_string),
            "{locale}.json must be a flat string map"
        );
    }

    let en = catalog("en");
    let it = catalog("it");
    let ru = catalog("ru");
    assert_ne!(it, pt, "it.json must not duplicate authoritative pt-BR.json");
    assert_ne!(it, en, "it.json must not duplicate en fallback");
    assert_ne!(ru, pt, "ru.json must not duplicate authoritative pt-BR.json");
    assert_ne!(ru, en, "ru.json must not duplicate en fallback");

    for locale_data in [&pt, &en, &it, &ru] {
        assert_eq!(
            locale_data
                .get("locale-name-it")
                .and_then(Value::as_str),
            Some("Italiano")
        );
        assert_eq!(
            locale_data
                .get("locale-name-ru")
                .and_then(Value::as_str),
            Some("Русский")
        );
    }
    assert_eq!(catalog_text(&it, "it", "language-label"), "Lingua");
    assert_eq!(catalog_text(&ru, "ru", "language-label"), "Язык");
    assert_eq!(
        catalog_text(&it, "it", "report-link"),
        "Invia una segnalazione confidenziale via email al team di sicurezza (security@generalbots.org)"
    );
    assert_eq!(
        catalog_text(&ru, "ru", "report-link"),
        "Отправить конфиденциальное сообщение по электронной почте команде безопасности (security@generalbots.org)"
    );
}

#[test]
fn all_four_pages_have_complete_switchers_and_no_js_pt_br_contact() {
    let it = catalog("it");
    let ru = catalog("ru");
    for (page, heading_key, it_heading, ru_heading) in PAGE_HEADINGS {
        let html = read(page);
        assert!(
            html.contains("<html lang=\"pt-BR\">"),
            "{page}: default document language must stay pt-BR"
        );
        assert!(
            html.contains("data-i18n-loader") && html.contains("../i18n.js"),
            "{page}: shared catalogue loader is missing"
        );
        assert!(
            html.contains("data-authoritative-locale=\"pt-BR\""),
            "{page}: authoritative PT-BR marker is missing"
        );
        assert!(
            html.contains("data-i18n-aria-label=\"language-label\""),
            "{page}: accessible switcher label key is missing"
        );
        assert_eq!(
            catalog_text(&it, "it", "language-label"),
            "Lingua",
            "{page}: Italian accessible label"
        );
        assert_eq!(
            catalog_text(&ru, "ru", "language-label"),
            "Язык",
            "{page}: Russian accessible label"
        );

        let switcher = switcher_region(&html, page);
        assert_eq!(
            switcher.matches("data-locale=\"").count(),
            LOCALES.len(),
            "{page}: switcher must expose exactly the ten supported locales"
        );
        let mut cursor = 0usize;
        for locale in LOCALES {
            let anchor = format!(
                "<a href=\"?lang={locale}\" hreflang=\"{locale}\" lang=\"{locale}\" data-locale=\"{locale}\" data-i18n=\"locale-name-{key}\"",
                key = locale.to_ascii_lowercase()
            );
            let position = switcher[cursor..]
                .find(&anchor)
                .map(|offset| cursor + offset)
                .unwrap_or_else(|| panic!("{page}: switcher link missing for {locale}"));
            assert!(
                position >= cursor,
                "{page}: switcher link order drifted at {locale}"
            );
            cursor = position + anchor.len();
        }
        assert!(
            switcher.contains("data-locale=\"pt-BR\" data-i18n=\"locale-name-pt-br\" aria-current=\"true\""),
            "{page}: default PT-BR switcher link must be current before JavaScript runs"
        );

        assert!(
            html.contains(&format!("data-i18n=\"{heading_key}\"")),
            "{page}: page heading key {heading_key} is missing"
        );
        assert_eq!(
            catalog_text(&it, "it", heading_key),
            it_heading,
            "{page}: Italian heading"
        );
        assert_eq!(
            catalog_text(&ru, "ru", heading_key),
            ru_heading,
            "{page}: Russian heading"
        );

        assert!(
            html.contains("href=\"mailto:security@generalbots.org\""),
            "{page}: reporting contact is missing"
        );
        assert!(
            html.contains(INLINE_REPORT_PT_BR),
            "{page}: inline PT-BR no-JavaScript reporting instructions are missing"
        );
        assert!(
            html.contains("href=\"/.well-known/security.txt\"") && html.contains("href=\"/SECURITY.md\""),
            "{page}: contact policy navigation is missing"
        );
    }
}

#[test]
fn loader_resolves_effective_language_before_applying_document_metadata() {
    let script = read("security/pages/i18n.js");
    for locale in LOCALES {
        assert!(
            script.contains(&format!("\"{locale}\"")),
            "loader supported locales must include {locale}"
        );
    }
    for needle in [
        "var chain = [locale, fallback, authoritative]",
        "var effective = authoritative;",
        "effective = chain[i];",
        "apply(merged, effective);",
        "function hasCatalog(catalog)",
        "Object.prototype.toString.call(catalog) === \"[object Object]\"",
        "keys.every(function (key)",
        "root.lang = locale;",
        "root.setAttribute(\"data-locale\", locale);",
        "root.setAttribute(\"data-authoritative-locale\", authoritative);",
        "hasCatalog(catalogs[i])",
        ".language-switcher [data-locale]",
        "removeAttribute(\"aria-current\")",
    ] {
        assert!(
            script.contains(needle),
            "loader contract missing: {needle}"
        );
    }
    assert!(
        !script.contains("querySelectorAll(\"[data-locale]\")"),
        "markActive must not match unrelated document roots"
    );
    let start = script
        .find("function start()")
        .unwrap_or_else(|| panic!("loader start() is missing"));
    let body = &script[start..];
    let chain = body
        .find("var chain = [locale, fallback, authoritative]")
        .unwrap_or_else(|| panic!("loader fallback chain is missing"));
    let effective = body
        .find("var effective = authoritative;")
        .unwrap_or_else(|| panic!("loader effective-language selection is missing"));
    let apply = body
        .find("apply(merged, effective);")
        .unwrap_or_else(|| panic!("loader must apply the resolved catalogue"));
    assert!(
        chain < effective && effective < apply,
        "loader must resolve the effective language before applying metadata"
    );
}

#[test]
fn read_only_ci_runs_both_validators_when_security_surfaces_change() {
    for (workflow_path, workflow_path_trigger) in [
        (
            ".github/workflows/security-pages.yml",
            "\".github/workflows/security-pages.yml\"",
        ),
        (
            ".forgejo/workflows/security-pages.yml",
            "\".forgejo/workflows/security-pages.yml\"",
        ),
    ] {
        let workflow = read(workflow_path);
        for path in [
            "\"security/pages/**\"",
            "\"security/incidents/**\"",
            "\"botlib/src/security/advisory/data/advisories.json\"",
            "\"scripts/botcheck/src/bin/check-security-pages.rs\"",
            "\"scripts/botcheck/src/bin/check-security-status-pages.rs\"",
            workflow_path_trigger,
        ] {
            assert!(
                workflow.matches(path).count() >= 2,
                "{workflow_path}: workflow must trigger on both push and pull_request changes to {path}"
            );
        }
        let lines: Vec<&str> = workflow.lines().collect();
        for validator in ["check-security-pages", "check-security-status-pages"] {
            assert!(
                lines.iter().any(|line| {
                    line.contains("--bin")
                        && line.contains(validator)
                        && line.trim_end().ends_with("--self-test")
                }),
                "{workflow_path}: workflow must run {validator} --self-test"
            );
            assert!(
                lines.iter().any(|line| {
                    line.contains("--bin")
                        && line.contains(validator)
                        && line.trim_end().ends_with(validator)
                }),
                "{workflow_path}: workflow must run the real {validator} validation"
            );
        }
        assert!(
            workflow.contains("permissions:\n  contents: read"),
            "{workflow_path}: workflow must stay read-only"
        );
        for forbidden in [
            "contents: write",
            "issues: write",
            "pull_request_target",
            "gh release",
            "gh issue",
            "git push",
            "--create-issues",
        ] {
            assert!(
                !workflow.contains(forbidden),
                "{workflow_path}: read-only validator workflow must not contain {forbidden}"
            );
        }
    }
}

#[test]
fn validators_report_actual_catalogue_count_and_precise_key_diagnostics() {
    let status = read("scripts/botcheck/src/bin/check-security-status-pages.rs");
    for needle in [
        "fn key_diff_message(",
        "{locale}.json key set differs from pt-BR: missing={} extra={} (count {} vs {})",
        "format!(\"{locale}.json: missing or unreadable ({error})\")",
        "format!(\"{label}: switcher lacks {locale}\")",
        "\"PASS: {} checks green ({} catalogues, incident history, status page, hall of fame, bulletin links)\"",
        "catalogs.len()",
        "missing=['beta']",
        "extra=['gamma']",
    ] {
        assert!(
            status.contains(needle),
            "status validator missing precise diagnostic contract: {needle}"
        );
    }
    let pages = read("scripts/botcheck/src/bin/check-security-pages.rs");
    for needle in [
        "{locale}.json key set differs: missing={} extra={} (count {} vs {})",
        "missing locale catalogues: {}",
        "\"OK: {} catalogues / {key_count} keys",
        "catalogs.len()",
    ] {
        assert!(
            pages.contains(needle),
            "bulletin validator missing diagnostic contract: {needle}"
        );
    }
}
