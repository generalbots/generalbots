use super::docs_layout_model::{margin_limit, DocsEnv, Geometry};
use super::support::{require_text, suite};

fn equal_geometry(left: &Geometry, right: &Geometry, label: &str) {
    assert_eq!(left.width, right.width, "{label} width");
    assert_eq!(left.height, right.height, "{label} height");
    assert_eq!(left.padding, right.padding, "{label} padding");
}

fn boot_docs(doc_id: &str) -> (DocsEnv, usize) {
    let mut env = DocsEnv::new();
    let article = env.make_article(None, doc_id);
    env.open(article);
    (env, article)
}

#[test]
fn docs_layout_modules_use_page_aware_margin_limit() {
    let settings = suite("docs/modules/04_ui_a_page_settings.js");
    require_text(settings.as_str(), "function docsPageMarginLimit(settings)", "margin limit");
    require_text(
        settings.as_str(),
        "Math.floor((Math.min(frame.width, frame.height) - 1) / 2)",
        "shorter-side limit",
    );
    require_text(settings.as_str(), "DOCS_PAGE_MARGIN_MIN = 0", "zero is a valid margin");
    let layout = suite("docs/modules/04_ui_a_layout.js");
    require_text(layout.as_str(), "marginLimit", "field advertises limit");
    require_text(layout.as_str(), "max=", "max attribute");
    require_text(layout.as_str(), "docs-layout-margin-too-wide", "too-wide validation key");
    require_text(
        layout.as_str(),
        "fields.marginPx > marginLimit",
        "margin limit enforced before apply",
    );
    require_text(layout.as_str(), "field.setAttribute(\"aria-invalid\"", "invalid field marker");
}

#[test]
fn zero_margin_is_preserved_through_apply_reopen_and_reload() {
    let (mut env, article) = boot_docs("doc-3898");
    env.open_dialog();
    assert_eq!(env.pl_margins, "96", "fresh document opens at 96 px");
    env.set_fields("a4", "portrait", "0");
    assert!(env.pl_error_hidden, "zero raises no validation error");
    env.apply_page_layout();
    assert_eq!(env.style(article).2, "0px", "zero stays zero on article");
    assert_eq!(
        env.dataset_value(article, "pageMarginPx").as_deref(),
        Some("0"),
        "zero stored in dataset"
    );
    assert_eq!(env.saves.len(), 1, "zero is a real change and saves once");
    let saved = env.save_body(0);
    assert!(
        saved.contains("data-page-margin=\"0\""),
        "saved marker carries margin 0"
    );
    env.open_dialog();
    assert_eq!(env.pl_margins, "0", "reopening dialog keeps 0");
    let reloaded = env.make_article(Some(&saved), "doc-3898");
    env.open(reloaded);
    env.docs_after_content_load(reloaded);
    assert_eq!(env.style(reloaded).2, "0px", "reload restores zero margin");
    assert_eq!(
        env.dataset_value(reloaded, "pageMarginPx").as_deref(),
        Some("0"),
        "reload keeps stored 0"
    );
    env.open_dialog();
    assert_eq!(env.pl_margins, "0", "reloaded dialog still reads 0");
}

#[test]
fn page_width_overflow_is_rejected_before_any_style_change() {
    let (mut env, article) = boot_docs("doc-3898");
    env.open_dialog();
    let before = env.geometry(article);
    let limit = margin_limit("a4", "portrait");
    assert_eq!(limit, 396, "A4 portrait allows at most 396 px");
    assert_eq!(env.pl_margins_max, "396", "field advertises page-aware ceiling");
    for margin in ["397", "408", "500", "1000"] {
        env.set_fields("a4", "portrait", margin);
        env.apply_page_layout();
        assert!(!env.pl_error_hidden, "margin {margin} shows visible reason");
        assert!(!env.pl_error_text.is_empty(), "margin {margin} has explanation");
        assert_eq!(
            env.pl_margins_aria_invalid, "true",
            "margin {margin} marks field invalid"
        );
        assert_eq!(env.saves.len(), 0, "margin {margin} queues no save");
        equal_geometry(&env.geometry(article), &before, "overflow geometry");
        assert!(env.modal_open, "margin {margin} keeps dialog open");
    }
    env.set_fields("a4", "portrait", "397");
    env.apply_page_layout();
    assert!(
        env.pl_error_text.contains("396"),
        "reason names page-aware maximum: {}",
        env.pl_error_text
    );
    env.set_fields("letter", "portrait", "408");
    env.apply_page_layout();
    assert!(
        env.pl_error_text.contains("407"),
        "Letter portrait refuses 408 and names 407: {}",
        env.pl_error_text
    );
    env.set_fields("a4", "portrait", "396");
    env.apply_page_layout();
    assert_eq!(env.saves.len(), 1, "page-aware limit 396 is accepted");
    assert_eq!(env.style(article).2, "396px", "accepted limit reaches article");
}

#[test]
fn blank_negative_and_fractional_entries_are_refused() {
    let (mut env, article) = boot_docs("doc-3898");
    env.open_dialog();
    let before = env.geometry(article);
    for margin in ["", "-5", "24.5"] {
        env.set_fields("letter", "landscape", margin);
        env.apply_page_layout();
        assert!(!env.pl_error_hidden, "margin {margin:?} shows error region");
        assert_eq!(
            env.pl_margins_aria_invalid, "true",
            "margin {margin:?} marks field"
        );
        assert_eq!(env.saves.len(), 0, "margin {margin:?} saves nothing");
        assert_eq!(
            env.style(article).2,
            before.padding,
            "margin {margin:?} keeps previous padding"
        );
    }
}

#[test]
fn normal_margin_applies_saves_once_and_survives_reload() {
    let (mut env, article) = boot_docs("doc-3898");
    env.open_dialog();
    env.set_fields("letter", "landscape", "40");
    env.apply_page_layout();
    let (width, height, padding) = env.style(article);
    assert_eq!(padding, "40px", "normal margin applied");
    assert_eq!(width, "1056px", "Letter landscape keeps width");
    assert_eq!(height, "816px", "Letter landscape keeps height");
    assert_eq!(env.saves.len(), 1, "normal change saves once");
    let saved = env.save_body(0);
    let reloaded = env.make_article(Some(&saved), "doc-3898");
    env.open(reloaded);
    env.docs_after_content_load(reloaded);
    assert_eq!(env.style(reloaded).2, "40px", "reload restores margin");
    assert_eq!(
        env.dataset_value(reloaded, "pageMarginPx").as_deref(),
        Some("40"),
        "reload keeps stored margin"
    );
    env.open_dialog();
    assert_eq!(env.pl_margins, "40", "dialog reads restored margin");
    let saves = env.saves.len();
    env.apply_page_layout();
    assert_eq!(env.saves.len(), saves, "unchanged Apply after reload is not edit");
}
