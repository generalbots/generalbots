//! Offline locale-catalogue parity contracts for epic #4204 (#4211-#4216).
//!
//! Verifies every pivot key used by the shipped Sheet modules exists in the
//! English catalogue, that the new chart-editor keys exist in every locale, and
//! that all ten locales mirror the English key/placeholder set.

use std::env;
use std::fs;
use std::path::PathBuf;

const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

const CHART_KEYS: [&str; 17] = [
    "sheet-charting-error-create",
    "sheet-charting-error-update",
    "sheet-charting-series-number",
    "sheet-charting-item-number",
    "sheet-charting-default-title",
    "sheet-charting-edit-title",
    "sheet-charting-editor-title",
    "sheet-charting-editor-type",
    "sheet-charting-editor-data-range",
    "sheet-charting-editor-category-range",
    "sheet-charting-edit-hint-basic",
    "sheet-charting-type-bar",
    "sheet-charting-type-column",
    "sheet-charting-type-line",
    "sheet-charting-type-area",
    "sheet-charting-type-pie",
    "sheet-charting-type-scatter",
];

fn repo_file(relative: &str) -> String {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::read_to_string(root.join(relative))
        .unwrap_or_else(|error| panic!("cannot read {relative}: {error}"))
}

fn suite_file(name: &str) -> String {
    repo_file(&format!(
        "botui/ui/suite/sheet/js/modules-sheet-advanced/{name}"
    ))
}

fn catalog_entries(source: &str) -> Vec<(String, String)> {
    source
        .lines()
        .filter_map(|line| {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                return None;
            }
            let (key, value) = trimmed.split_once('=')?;
            let key = key.trim();
            if key.is_empty() {
                return None;
            }
            Some((key.to_string(), value.trim().to_string()))
        })
        .collect()
}

fn catalog_value<'a>(entries: &'a [(String, String)], key: &str) -> Option<&'a str> {
    entries
        .iter()
        .find(|(candidate, _)| candidate.as_str() == key)
        .map(|(_, value)| value.as_str())
}

fn placeholders(value: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut rest = value;
    while let Some(open) = rest.find('{') {
        let after = &rest[open + 1..];
        let close = match after.find('}') {
            Some(index) => index,
            None => break,
        };
        let name = &after[..close];
        if !name.is_empty() && !names.iter().any(|existing: &String| existing.as_str() == name) {
            names.push(name.to_string());
        }
        rest = &after[close + 1..];
    }
    names
}

fn used_prefixed_keys(sources: &[String], prefix: &str) -> Vec<String> {
    let needle = format!("\"{prefix}");
    let mut keys = Vec::new();
    for source in sources {
        let mut offset = 0;
        while let Some(relative) = source[offset..].find(&needle) {
            let start = offset + relative + needle.len();
            let end_relative = match source[start..].find('"') {
                Some(value) => value,
                None => break,
            };
            let suffix = &source[start..start + end_relative];
            let valid_suffix = !suffix.is_empty()
                && !suffix.ends_with('_')
                && !suffix.ends_with('-')
                && suffix.chars().all(|ch| {
                    ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_' || ch == '.'
                });
            if valid_suffix {
                let key = format!("{prefix}{suffix}");
                if !keys.contains(&key) {
                    keys.push(key);
                }
            }
            offset = start + end_relative + 1;
            if offset >= source.len() {
                break;
            }
        }
    }
    keys
}

#[test]
fn pivot_and_chart_catalog_keys_exist_in_every_locale() {
    let en_pivot_source = repo_file("botlib/locales/en/sheet-pivot.ftl");
    let en_pivot = catalog_entries(&en_pivot_source);
    let en_chart_source = repo_file("botlib/locales/en/sheet-charting.ftl");
    let en_chart = catalog_entries(&en_chart_source);

    let modules = [
        "22a2_pivot_estimate.js",
        "22b_pivot_engine.js",
        "22_panels.js",
        "22c_pivot_dialog.js",
        "22c_pivot_shell.js",
        "22c2_pivot_preview.js",
        "22d_pivot_saved.js",
        "22d2_pivot_commit.js",
        "22e_pivot_saved_ui.js",
    ]
    .map(suite_file);
    let used = used_prefixed_keys(&modules, "pivot.");
    assert!(
        used.len() > 40,
        "expected pivot modules to reference many catalog keys, found {}",
        used.len()
    );
    for key in &used {
        assert!(
            catalog_value(&en_pivot, key).is_some(),
            "en/sheet-pivot.ftl: missing key used by UI `{key}`"
        );
    }

    let required = [
        "sidebar.load_first",
        "pivot.need_value",
        "pivot.page_info",
        "pivot.paged_totals",
        "pivot.estimate",
        "pivot.estimate_max_rows",
        "pivot.estimate_blocked_cells",
        "pivot.estimate_warn_cells",
        "pivot.overwrite_required",
        "pivot.source_missing",
        "pivot.static_help",
        "pivot.rows",
        "pivot.cols",
        "pivot.values",
        "pivot.filters",
        "pivot.type_number",
        "pivot.type_date",
        "pivot.type_boolean",
        "pivot.type_text",
        "pivot.type_empty",
        "pivot.drop_rows",
        "pivot.drop_cols",
        "pivot.drop_values",
        "pivot.drop_filters",
    ];
    for key in required {
        assert!(
            catalog_value(&en_pivot, key).is_some(),
            "en/sheet-pivot.ftl: missing required key `{key}`"
        );
    }
    for key in CHART_KEYS {
        assert!(
            catalog_value(&en_chart, key).is_some(),
            "en/sheet-charting.ftl: missing chart key `{key}`"
        );
    }

    let en_error = catalog_value(&en_chart, "sheet-charting-error-create").unwrap_or("");
    assert!(en_error.contains("{error}"), "chart error key must keep its error placeholder");
    let en_series = catalog_value(&en_chart, "sheet-charting-series-number").unwrap_or("");
    assert!(en_series.contains("{n}"), "series fallback must keep its number placeholder");
    let en_page = catalog_value(&en_pivot, "pivot.page_info").unwrap_or("");
    for placeholder in [
        "{rp}", "{rt}", "{rs}", "{re}", "{rows}", "{cp}", "{ct}", "{cs}", "{ce}", "{cols}",
    ] {
        assert!(
            en_page.contains(placeholder),
            "pivot.page_info must keep {placeholder}"
        );
    }

    for locale in LOCALES {
        let pivot_entries = catalog_entries(&repo_file(&format!(
            "botlib/locales/{locale}/sheet-pivot.ftl"
        )));
        for (key, en_value) in &en_pivot {
            let localized = catalog_value(&pivot_entries, key)
                .unwrap_or_else(|| panic!("{locale}/sheet-pivot.ftl: missing key `{key}`"));
            for placeholder in placeholders(en_value) {
                let token = format!("{{{placeholder}}}");
                assert!(
                    localized.contains(&token),
                    "{locale}/sheet-pivot.ftl: `{key}` must keep placeholder {token}"
                );
            }
        }

        let chart_entries = catalog_entries(&repo_file(&format!(
            "botlib/locales/{locale}/sheet-charting.ftl"
        )));
        for key in CHART_KEYS {
            let en_value = catalog_value(&en_chart, key).unwrap_or("");
            let localized = catalog_value(&chart_entries, key)
                .unwrap_or_else(|| panic!("{locale}/sheet-charting.ftl: missing key `{key}`"));
            for placeholder in placeholders(en_value) {
                let token = format!("{{{placeholder}}}");
                assert!(
                    localized.contains(&token),
                    "{locale}/sheet-charting.ftl: `{key}` must keep placeholder {token}"
                );
            }
        }
    }
}
