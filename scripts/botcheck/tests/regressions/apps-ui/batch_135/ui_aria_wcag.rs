use super::support::{read, require_text, suite};
use std::collections::BTreeSet;

const SHEET_A11Y: &str = "sheet/js/constants/03a_grid_a11y.js";
const LOCALES: &[&str] = &["en", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

fn has(text: &str, needle: &str, message: &str) {
    require_text(text, needle, message);
}

fn ftl_keys(text: &str) -> Vec<String> {
    let mut keys = BTreeSet::new();
    for line in text.lines() {
        let bytes = line.as_bytes();
        if bytes.is_empty() || !bytes[0].is_ascii_alphanumeric() {
            continue;
        }
        let mut key_end = 1;
        while key_end < bytes.len()
            && (bytes[key_end].is_ascii_alphanumeric()
                || matches!(bytes[key_end], b'.' | b'_' | b'-'))
        {
            key_end += 1;
        }
        let mut cursor = key_end;
        while cursor < bytes.len() && (bytes[cursor] as char).is_whitespace() {
            cursor += 1;
        }
        if cursor < bytes.len() && bytes[cursor] == b'=' {
            keys.insert(line[..key_end].to_string());
        }
    }
    keys.into_iter().collect()
}

fn same_keys(a: &[String], b: &[String]) -> bool {
    a == b
}

#[test]
fn wcag_focus_visible_outline_is_shipped() {
    let css = suite("css/app/06_focus_visible.css");
    has(&css, "*:focus-visible", "no global focus-visible rule");
    has(&css, "outline: 2px solid", "focus indicator has no visible outline");
    has(&css, "outline-offset", "focus indicator has no outline offset");
    has(&css, "prefers-reduced-motion", "no reduced-motion accommodation");
}

#[test]
fn wcag_coarse_pointer_has_44px_target_floor() {
    let css = suite("css/touch-targets.css");
    has(&css, "@media (pointer: coarse)", "no coarse-pointer media query");
    has(&css, "min-width: 44px", "no 44px minimum width");
    has(&css, "min-height: 44px", "no 44px minimum height");
    has(&css, "#gb-skip-nav", "skip link is not covered by the target floor");
    has(&css, "[role=\"button\"]", "role=button controls are not covered");
}

#[test]
fn wcag_sheets_grid_exposes_names_roles_and_states() {
    let js = suite(SHEET_A11Y);
    has(&js, "setAttribute(\"role\", \"grid\")", "grid role missing");
    has(
        &js,
        "setAttribute(\"aria-multiselectable\", \"true\")",
        "multiselect state missing",
    );
    has(
        &js,
        "setAttribute(\"aria-label\", t(\"sheet-a11y-grid-label\"",
        "grid has no accessible name",
    );
    has(
        &js,
        "setAttribute(\"aria-selected\"",
        "cell selected state missing",
    );
    has(
        &js,
        "setAttribute(\"aria-readonly\"",
        "readonly state missing",
    );
    has(
        &js,
        "node.tabIndex = isActive ? 0 : -1",
        "roving tab stop missing",
    );
    has(
        &js,
        "setAttribute(\"aria-controls\", gridId)",
        "formula bar is not associated with the grid",
    );
    has(
        &js,
        "setAttribute(\"aria-label\", t(\"sheet-a11y-name-box-label\"",
        "name box has no accessible name",
    );
    has(
        &js,
        "setAttribute(\"aria-label\", t(\"sheet-a11y-formula-bar-label\"",
        "formula bar has no accessible name",
    );
}

#[test]
fn wcag_sheets_grid_declares_localized_polite_status_region() {
    let js = suite(SHEET_A11Y);
    has(
        &js,
        "this.a11yLive.className = \"sheet-a11y-live\"",
        "live region node missing",
    );
    has(
        &js,
        "setAttribute(\"role\", \"status\")",
        "no status role on the live region",
    );
    has(
        &js,
        "setAttribute(\"aria-live\", \"polite\")",
        "no polite live value",
    );
    has(
        &js,
        "setAttribute(\"aria-atomic\", \"true\")",
        "live region is not atomic",
    );
    has(
        &js,
        "t(\"sheet-a11y-live-selection\"",
        "selection is not announced via a catalog key",
    );
    has(
        &js,
        "t(\"sheet-a11y-live-edited\"",
        "edits are not announced via a catalog key",
    );
}

#[test]
fn wcag_a11y_catalog_keys_are_present_in_all_eight_locales() {
    for catalog in ["sheet-a11y", "forms-a11y"] {
        let base = ftl_keys(&read(&format!("botlib/locales/en/{catalog}.ftl")));
        assert!(
            !base.is_empty(),
            "source catalog {catalog} has no keys"
        );
        for locale in LOCALES {
            let actual = ftl_keys(&read(&format!(
                "botlib/locales/{locale}/{catalog}.ftl"
            )));
            assert!(
                same_keys(&base, &actual),
                "{locale}/{catalog}.ftl key set differs from en ({} vs {})",
                base.len(),
                actual.len()
            );
        }
    }
}
