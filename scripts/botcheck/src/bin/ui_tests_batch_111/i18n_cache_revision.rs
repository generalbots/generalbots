use super::support::{count_matches, read, require_text, span};
use regex::Regex;
use std::collections::BTreeSet;

const I18N: &str = "botui/ui/suite/js/i18n.js";
const RUNNER: &str = "botui/ui/suite/tests/webtest-office-fidelity.js";
const CACHE_KEY_EXPECTED: &str =
    "gb-i18n-cache-${locale}-${cacheBuild}-${CATALOG_REVISION}";

const PINNED_SENTENCE_LITERALS: &[&str] = &[
    " (English fallback has no entry either)",
    "HTTP ${response.status}",
    "[gb-i18n] Locale persistence failed:",
    "i18n: Already initialized, skipping",
    "i18n: Cache check for ${locale}: age=${Math.round(age/1000)}s, valid=${age < CACHE_TTL_MS}, keys=${Object.keys(data || {}).length}",
    "i18n: Cache miss, fetching from API for ${locale}",
    "i18n: Cleared all translation caches",
    "i18n: Detected locale: ${locale}",
    "i18n: Failed to fetch available locales",
    "i18n: Failed to fetch translations for ${locale}",
    "i18n: Failed to read cache",
    "i18n: Failed to write cache",
    "i18n: Falling back to ${DEFAULT_LOCALE}",
    "i18n: Fetching translations for locale: ${locale}",
    "i18n: Initialization complete, current locale: ${currentLocale}",
    "i18n: Initialization failed",
    "i18n: Initialization started",
    "i18n: Loaded ${Object.keys(result.translations || {}).length} translations for ${locale}",
    "i18n: Missing translation key: ${key} in ${currentLocale}",
    "i18n: No translations found, using minimal fallback",
    "i18n: Using cached translations for ${locale}",
    "i18n: loadTranslations called for locale: ${locale}",
    "use strict",
];

fn strip_line_comments(src: &str) -> String {
    src.split('\n')
        .map(|line| match line.find("//") {
            Some(at) => &line[..at],
            None => line,
        })
        .collect::<Vec<&str>>()
        .join("\n")
}

fn extract_string_literals(src: &str) -> Vec<String> {
    let chars: Vec<char> = src.chars().collect();
    let mut found: BTreeSet<String> = BTreeSet::new();
    let mut i = 0usize;
    while i < chars.len() {
        let quote = chars[i];
        if quote != '"' && quote != '\'' && quote != '`' {
            i += 1;
            continue;
        }
        let mut body = String::new();
        let mut j = i + 1;
        let mut closed = false;
        while j < chars.len() {
            let ch = chars[j];
            if ch == '\\' {
                body.push(ch);
                if j + 1 < chars.len() {
                    body.push(chars[j + 1]);
                    j += 2;
                } else {
                    j += 1;
                }
                continue;
            }
            if ch == quote {
                closed = true;
                j += 1;
                break;
            }
            body.push(ch);
            j += 1;
        }
        if closed {
            let has_space = body.chars().any(|ch| ch.is_whitespace());
            let has_letter = body.chars().any(|ch| ch.is_ascii_alphabetic());
            if has_space && has_letter {
                found.insert(body);
            }
            i = j;
        } else {
            i += 1;
        }
    }
    found.into_iter().collect()
}

#[test]
fn i18n_cache_key_pins_locale_version_and_revision() {
    let src = read(I18N);
    let body = span(
        &src,
        "function getCacheKey(locale) {",
        "function getCachedTranslations(locale) {",
    );
    assert!(
        body.len() > 60,
        "non-vacuity: getCacheKey body must be substantial, got {}",
        body.len()
    );
    require_text(&body, CACHE_KEY_EXPECTED, "cache key locale + version + revision");
    let build = body.find("${cacheBuild}");
    let revision = body.find("${CATALOG_REVISION}");
    assert!(build.is_some(), "the product-version segment must survive");
    assert!(revision.is_some(), "the catalogue-revision segment must be present");
    assert!(
        build < revision,
        "revision suffix must come after the version segment"
    );
}

#[test]
fn i18n_revision_declared_once_with_pinned_value() {
    let src = read(I18N);
    assert_eq!(
        count_matches(&src, "const CATALOG_REVISION"),
        1,
        "exactly one revision declaration"
    );
    let decl = span(&src, "const CATALOG_REVISION", ";");
    require_text(&decl, "= \"r3\"", "pinned catalogue revision value is r3");
}

#[test]
fn i18n_version_keyed_boot_and_dev_invalidation_survive() {
    let src = read(I18N);
    let start = src.find("let productVersion = null;");
    assert!(start.is_some(), "locate the /api/product boot block in i18n.js");
    let start = match start {
        Some(at) => at,
        None => return,
    };
    let end_marker = "const response = await fetch(\"/api/i18n/locales\")";
    let end = match src[start..].find(end_marker) {
        Some(rel) => start + rel,
        None => {
            assert!(false, "locate the fetch locales call after the boot block");
            return;
        }
    };
    assert!(end > start, "locate the /api/product boot block in i18n.js");
    let block = &src[start..end];
    assert!(
        block.len() > 200,
        "non-vacuity: boot block must be substantial, got {}",
        block.len()
    );
    for needle in [
        "if (productVersion)",
        "cacheBuild = productVersion;",
        "cacheBuild = \"dev\";",
        "clearCache();",
    ] {
        require_text(block, needle, "boot block");
    }
    require_text(&src, "const CACHE_TTL_MS = 3600000;", "one-hour cache TTL");
    require_text(&src, "if (age < CACHE_TTL_MS)", "versioned loads read cache");
    let clear = span(&src, "function clearCache() {", "window.i18n = {");
    require_text(
        &clear,
        "key.startsWith(\"gb-i18n-cache-\")",
        "clearCache sweeps every revisioned cache key shape",
    );
}

#[test]
fn i18n_no_new_user_facing_literal_or_gbt_fallback() {
    let src = read(I18N);
    assert!(
        PINNED_SENTENCE_LITERALS.len() > 15,
        "non-vacuity: pinned literal baseline must be populated"
    );
    let actual = extract_string_literals(&src);
    let mut expected: Vec<String> = PINNED_SENTENCE_LITERALS
        .iter()
        .map(|value| (*value).to_string())
        .collect();
    expected.sort();
    assert_eq!(
        actual.len(),
        expected.len(),
        "sentence-like literal count changed (actual: {actual:?})"
    );
    assert_eq!(
        actual, expected,
        "sentence-like literals differ from the pinned baseline"
    );

    let code = strip_line_comments(&src);
    assert_eq!(count_matches(&code, "gbT("), 0, "no inline gbT() fallback call");
    let minimal = span(&src, "const MINIMAL_FALLBACK", "};");
    for literal in [
        "\"label-loading\": \"Loading...\"",
        "\"status-error\": \"Error\"",
        "\"action-retry\": \"Retry\"",
    ] {
        require_text(&minimal, literal, "minimal fallback literal");
    }
}

#[test]
fn i18n_guard_is_registered_in_fidelity_runner() {
    let runner = read(RUNNER);
    require_text(
        &runner,
        "require(\"./webtest-office-fidelity/81_i18n_cache_revision\")",
        "guard 81 wired into runner",
    );
}

#[test]
fn i18n_literal_extractor_matches_quote_semantics() {
    let rx = match Regex::new(r"(?m)^//") {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad regex: {error}");
            return;
        }
    };
    assert!(!rx.is_match("const x = 1;"));
    let found = extract_string_literals("var a = \"hello world\"; var b = 'one line';");
    assert_eq!(found, vec!["hello world".to_string(), "one line".to_string()]);
}
