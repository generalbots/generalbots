use super::support::{find_index, forbid_match, locale_catalog, read};

const PPTX_EXPORT: &str = "botserver/crates/botslides/src/pptx/export.rs";
const PPTX_TABLE: &str = "botserver/crates/botslides/src/pptx/table.rs";
const PPTX_CHART: &str = "botserver/crates/botslides/src/pptx/chart.rs";
const DOCS_TRANSLATE: &str = "botui/ui/suite/docs/modules/17_translate.js";
const DOCS_NAV: &str = "botui/ui/suite/docs/modules/20_nav_pane.js";
const I18N_KEY: &str = "docs-nav-no-results";
const I18N_FILE: &str = "docs-nav.ftl";
const LOCALES: &[&str] = &["en", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

fn contains(rel_path: &str, needle: &str, message: &str) {
    let source = read(rel_path);
    assert!(
        source.contains(needle),
        "{message} <{needle}> in {rel_path}"
    );
}

#[test]
fn pptx_export_writes_native_table_and_chart_xml() {
    contains(
        PPTX_EXPORT,
        "table::table_shape_xml(element, id)",
        "native table writer dispatch",
    );
    contains(
        PPTX_EXPORT,
        "chart::chart_frame_xml(element, id, charts)",
        "native chart writer dispatch",
    );
    contains(PPTX_TABLE, "<a:tbl>", "native a:tbl table body");
    contains(
        PPTX_TABLE,
        "<p:graphicFrame>",
        "table graphicFrame wrapper",
    );
    contains(PPTX_CHART, "<c:chartSpace", "native chart part");
    contains(PPTX_CHART, "<c:ser>", "cached chart series");
    contains(PPTX_EXPORT, "ppt/charts/", "chart part package path");
}

#[test]
fn docs_translate_surfaces_llm_failure_instead_of_faking_success() {
    contains(
        DOCS_TRANSLATE,
        "j.result === \"unavailable\" || j.error",
        "backend failure detected",
    );
    contains(
        DOCS_TRANSLATE,
        "j.result === \"success\"",
        "only genuine success accepted",
    );
    contains(
        DOCS_TRANSLATE,
        "setSaveStatus(\"Translation unavailable\", true)",
        "failure surfaced in status",
    );
    let source = read(DOCS_TRANSLATE);
    let failure = find_index(
        &source,
        "setSaveStatus(\"Translation unavailable\", true)",
        "failure status",
    );
    let success = find_index(
        &source,
        "setSaveStatus(\"Translated to \" + lang, false)",
        "success status",
    );
    assert!(
        failure < success,
        "failure status must be set before any success status"
    );
}

#[test]
fn docs_nav_renders_real_search_snippets_and_click_to_navigation() {
    contains(
        DOCS_NAV,
        "function renderResults(section)",
        "search results renderer",
    );
    contains(
        DOCS_NAV,
        "blockText.slice(0, 120)",
        "context snippet from matched block text",
    );
    contains(DOCS_NAV, "data-nav-match", "match-index row attribute");
    contains(
        DOCS_NAV,
        "searchMatches = []",
        "stale matches cleared on render",
    );
    contains(
        DOCS_NAV,
        "event.target.closest(\"[data-nav-jump]\")",
        "jump-row click target",
    );
    contains(
        DOCS_NAV,
        "NS.jumpTo(resolveJump(jump))",
        "jump handler invoked",
    );
    contains(
        DOCS_NAV,
        "searchMatches[matchIndex]",
        "match index resolved to a target node",
    );
}

#[test]
fn docs_nav_key_exists_in_representative_locales() {
    contains(
        DOCS_NAV,
        "\"docs-nav-no-results\"",
        "key used by shipped JS",
    );
    for locale in LOCALES {
        let catalog = locale_catalog(locale, I18N_FILE);
        let expected = format!("{I18N_KEY} =");
        assert!(
            catalog.contains(&expected),
            "{locale} catalog missing {expected}"
        );
    }
}

#[test]
fn changed_suite_js_modules_have_no_cdn_links() {
    for rel_path in [DOCS_TRANSLATE, DOCS_NAV] {
        let source = read(rel_path);
        forbid_match(
            &source,
            r"(?i)\bhttps?://",
            &format!("{rel_path} must not reference an external URL"),
        );
        forbid_match(
            &source,
            r"(?i)\b(?:cdn|unpkg|jsdelivr|cdnjs)\b",
            &format!("{rel_path} must not reference an external CDN"),
        );
    }
}
