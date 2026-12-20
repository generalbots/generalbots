//! Offline Rust contracts for #4412 (Calculator expression and Browser Find keyboard focus).
//! Reads shipped sources only; no node, python, browser or server is started.

use std::env;
use std::fs;
use std::path::PathBuf;

const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

fn repo_file(relative: &str) -> String {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::read_to_string(root.join(relative))
        .unwrap_or_else(|error| panic!("cannot read {relative}: {error}"))
}

fn assert_contains(source: &str, needle: &str, label: &str) {
    assert!(source.contains(needle), "{label}: missing `{needle}`");
}

fn assert_not_contains(source: &str, needle: &str, label: &str) {
    assert!(!source.contains(needle), "{label}: forbidden `{needle}`");
}

#[test]
fn calculator_expression_focus_applies_in_both_modes() {
    let css = repo_file("botui/ui/suite/calculator/calculator.css");
    let html = repo_file("botui/ui/suite/calculator/calculator.html");

    assert_contains(
        &html,
        "/suite/calculator/calculator.css?v=6",
        "calculator loads the updated focus stylesheet",
    );
    assert_contains(&html, "id=\"gb-calc-expr\" class=\"gb-calc-expr\"", "expression input");
    assert_contains(
        &html,
        "data-i18n-aria-label=\"calculator-aria-expression\"",
        "expression accessible name uses existing locale key",
    );

    let selector = ".gb-calc :is(.gb-calc-tab, .gb-calc-tool, .gb-calc-key, .gb-calc-expr):focus-visible";
    let rule = format!("{selector} {{ outline: none; box-shadow: var(--id-focus); }}");
    assert_contains(&css, &rule, "calculator focus ring uses the shared token in both modes");

    assert_contains(
        &css,
        &format!(
            "@media (forced-colors: active) {{\n  {selector} {{ outline: 2px solid Highlight; outline-offset: 2px; box-shadow: none; }}"
        ),
        "calculator focus has a forced-colors fallback",
    );
    assert_not_contains(
        &css,
        ".is-scientific :is(.gb-calc-tab, .gb-calc-tool, .gb-calc-key, .gb-calc-expr):focus-visible",
        "expression focus is not limited to Scientific mode",
    );
    assert_not_contains(&css, "outline: var(--id-focus)", "focus token is a box-shadow");
    assert_not_contains(&css, "*:focus", "no global outline reset");

    for locale in LOCALES {
        let catalog = repo_file(&format!("botlib/locales/{locale}/apps.ftl"));
        assert_contains(&catalog, "calculator-aria-expression =", &format!("{locale} expression label"));
        assert_contains(
            &catalog,
            "calculator-placeholder-expression =",
            &format!("{locale} expression placeholder"),
        );
    }
}

#[test]
fn browser_findbar_focus_targets_current_controls_with_fallback() {
    let css = repo_file("botui/ui/suite/browser/browser-chrome.css");
    let html = repo_file("botui/ui/suite/browser/browser.html");
    let find = repo_file("botui/ui/suite/browser/browser-find.js");

    assert_contains(
        &html,
        "/suite/browser/browser-chrome.css?v=3",
        "browser loads the updated focus stylesheet",
    );
    assert_contains(
        &css,
        ":root .browser-findbar :focus-visible {\n    outline: none;\n    box-shadow: var(--id-focus);\n}",
        "Find bar focus ring uses the shared token",
    );
    assert_contains(
        &css,
        "@media (forced-colors: active) {\n    :root .browser-findbar :focus-visible {\n        outline: 2px solid Highlight;\n        outline-offset: 2px;\n        box-shadow: none;\n    }\n}",
        "Find bar focus has a forced-colors fallback",
    );
    assert_not_contains(&css, ".browser-find[", "obsolete Find selector removed");
    assert_not_contains(&css, ".browser-find ", "obsolete Find selector removed");
    assert_not_contains(&css, ".browser-find :focus-visible", "obsolete Find focus selector removed");
    assert_not_contains(&css, "outline: var(--id-focus)", "focus token is a box-shadow");
    assert_not_contains(&css, "*:focus", "no global outline reset");

    assert_contains(
        &html,
        "class=\"browser-findbar\" id=\"browser-findbar\" hidden role=\"search\" aria-label=\"Find in page\" data-i18n-aria-label=\"browser-find-in-page\"",
        "Find bar accessible name uses the translated panel key",
    );
    assert_contains(
        &html,
        "<label for=\"browser-find-input\" data-i18n=\"browser-find-in-page\">",
        "Find input stays associated with its translated label",
    );
    assert_contains(&html, "data-i18n-placeholder=\"browser-find-placeholder\"", "Find input placeholder key");
    assert_contains(&html, "id=\"browser-find-prev\" data-i18n=\"browser-find-previous\"", "Previous control key");
    assert_contains(&html, "id=\"browser-find-next\" data-i18n=\"browser-find-next\"", "Next control key");
    assert_contains(&html, "id=\"browser-find-close\" data-i18n=\"action-close\"", "Close control key");
    assert_contains(&html, "id=\"browser-find-count\" role=\"status\" aria-live=\"polite\"", "Find status region");

    assert_contains(&find, "panel.hidden = false;", "Find open keeps the existing command");
    assert_contains(&find, "input.focus();", "Find open focuses the input");
    assert_contains(&find, "api.focusAddress();", "Find close returns focus to the Browser destination");
    assert_contains(&find, "#browser-find-prev", "Find previous control remains wired");
    assert_contains(&find, "#browser-find-next", "Find next control remains wired");
    assert_contains(&find, "#browser-find-close", "Find close control remains wired");

    for locale in LOCALES {
        let browser = repo_file(&format!("botlib/locales/{locale}/suite-browser.ftl"));
        let common = repo_file(&format!("botlib/locales/{locale}/common.ftl"));
        for key in [
            "browser-find-in-page =",
            "browser-find-placeholder =",
            "browser-find-previous =",
            "browser-find-next =",
            "browser-find-count =",
        ] {
            assert_contains(&browser, key, &format!("{locale} browser catalog has {key}"));
        }
        assert_contains(&common, "action-close =", &format!("{locale} common catalog has action-close"));
    }
}
