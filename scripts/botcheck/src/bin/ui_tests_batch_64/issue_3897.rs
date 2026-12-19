use super::docs_layout_model::{DocsEnv, Geometry};
use super::support::{require_match, require_text, read, suite, LOCALES};

#[test]
fn docs_modules_keep_page_setup_and_validation_contracts() {
    let settings = suite("docs/modules/04_ui_a_page_settings.js");
    require_text(&settings, "docs-page-setup", "marker class");
    require_text(&settings, "function readPageSettings(article)", "settings reader");
    require_text(&settings, "function docsPageMarginLimit(settings)", "page aware limit");
    require_text(&settings, "function docsPageLayoutContent(article, html)", "save marker contract");
    require_text(&settings, "data-page-margin", "margin marker attribute");
    let layout = suite("docs/modules/04_ui_a_layout.js");
    require_text(&layout, "function applyPageLayout()", "apply entry point");
    require_text(&layout, "docsSamePageSettings(state.settings, fields)", "unchanged apply guard");
    require_text(&layout, "String(article.dataset.docId) !== state.docId", "document ownership guard");
    require_text(&layout, "function docsAfterContentLoad(article)", "reload restore hook");
    require_text(&layout, "docsTakePageSetup(article)", "marker consumption");
    require_text(&layout, "docs-layout-invalid-margin", "margin validation message");
    require_text(&layout, "docs-layout-margin-too-wide", "page aware message");
    // #3897 moved applyPageSettings()/the style apply into the page-settings
    // module, so the width assignment is part of that model's contract.
    require_match(
        &settings,
        r#"article\.style\.width = frame\.width \+ "px""#,
        "width apply",
    );
    require_absent_marker_assignment(&layout);
}

fn require_absent_marker_assignment(layout: &str) {
    assert!(
        !layout.contains("applyPageSettings(article, { size: \"a4\""),
        "layout must not hard-code A4"
    );
}

fn equal_geometry(left: &Geometry, right: &Geometry, label: &str) {
    assert_eq!(left.width, right.width, "{label} width");
    assert_eq!(left.height, right.height, "{label} height");
    assert_eq!(left.padding, right.padding, "{label} padding");
}

#[test]
fn reopen_apply_identical_keeps_document_and_save_untouched() {
    let mut env = DocsEnv::new();
    let article = env.make_article(None, "doc-3897");
    env.open(article);
    env.open_dialog();
    assert_eq!(env.pl_size, "a4", "a fresh document opens at A4");
    assert_eq!(env.pl_orient, "portrait", "fresh opens at portrait");
    assert_eq!(env.pl_margins, "96", "fresh opens at 96 px default");
    env.set_fields("letter", "landscape", "24");
    env.apply_page_layout();
    assert_eq!(env.saves.len(), 1, "a real change saves once");
    assert_eq!(env.save_id(0), "doc-3897", "save carries article id");
    let saved = env.save_body(0);
    assert!(saved.contains("docs-page-setup"), "saved body carries marker");
    assert!(saved.contains("<p>Test</p>"), "saved body still carries content");
    let (width, height, padding) = env.style(article);
    assert_eq!(width, "1056px", "Letter landscape width");
    assert_eq!(height, "816px", "Letter landscape height");
    assert_eq!(padding, "24px", "custom margin applied");
    env.open_dialog();
    assert_eq!(env.pl_size, "letter", "reopened dialog reads Letter");
    assert_eq!(env.pl_orient, "landscape", "reopened reads landscape");
    assert_eq!(env.pl_margins, "24", "reopened reads 24 px margin");
    let before = env.geometry(article);
    let saves_before = env.saves.len();
    env.apply_page_layout();
    assert_eq!(env.saves.len(), saves_before, "unchanged Apply creates no save");
    equal_geometry(&env.geometry(article), &before, "unchanged geometry");
    assert!(env.modal_html.is_empty(), "Apply closes the dialog");
}

#[test]
fn every_paper_orientation_combination_round_trips() {
    let combos = [
        ("a4", "portrait", "794px", "1123px"),
        ("a4", "landscape", "1123px", "794px"),
        ("letter", "portrait", "816px", "1056px"),
        ("letter", "landscape", "1056px", "816px"),
    ];
    for (size, orientation, width, height) in combos {
        let label = format!("{size}/{orientation}");
        let mut env = DocsEnv::new();
        let article = env.make_article(None, "doc-3897");
        env.open(article);
        env.open_dialog();
        env.set_fields(size, orientation, "40");
        env.apply_page_layout();
        let (actual_width, actual_height, actual_padding) = env.style(article);
        assert_eq!(actual_width, width, "{label} width");
        assert_eq!(actual_height, height, "{label} height");
        assert_eq!(actual_padding, "40px", "{label} margin");
        let saves = env.saves.len();
        env.open_dialog();
        assert_eq!(env.pl_size, size, "{label} reopens on size");
        assert_eq!(env.pl_orient, orientation, "{label} reopens on orientation");
        assert_eq!(env.pl_margins, "40", "{label} reopens on margin");
        env.apply_page_layout();
        assert_eq!(env.saves.len(), saves, "{label} unchanged Apply is not edit");
    }
}

#[test]
fn change_survives_save_and_reload() {
    let mut env = DocsEnv::new();
    let article = env.make_article(None, "doc-3897");
    env.open(article);
    env.open_dialog();
    env.set_fields("letter", "landscape", "24");
    env.apply_page_layout();
    let saved = env.save_body(0);
    let reloaded = env.make_article(Some(&saved), "doc-3897");
    env.open(reloaded);
    assert_eq!(env.marker_count(reloaded), 1, "loaded body carries one marker");
    env.docs_after_content_load(reloaded);
    assert_eq!(
        env.dataset_value(reloaded, "pageSize").as_deref(),
        Some("letter"),
        "reload restores Letter"
    );
    assert_eq!(
        env.dataset_value(reloaded, "pageOrient").as_deref(),
        Some("landscape"),
        "reload restores landscape"
    );
    assert_eq!(
        env.dataset_value(reloaded, "pageMarginPx").as_deref(),
        Some("24"),
        "reload restores 24 px margin"
    );
    assert_eq!(env.style(reloaded).0, "1056px", "reload restores width");
    assert_eq!(env.content_text(reloaded), "Test", "reload keeps content text");
    assert_eq!(env.marker_count(reloaded), 1, "reload normalizes to one marker");
    let saves = env.saves.len();
    env.open_dialog();
    assert_eq!(env.pl_size, "letter", "dialog reads restored size");
    assert_eq!(env.pl_orient, "landscape", "dialog reads restored orientation");
    assert_eq!(env.pl_margins, "24", "dialog reads restored margin");
    env.apply_page_layout();
    assert_eq!(env.saves.len(), saves, "unchanged Apply after reload is not edit");
}

#[test]
fn validation_rejects_bad_size_orientation_and_margin() {
    let mut env = DocsEnv::new();
    let article = env.make_article(None, "doc-3897");
    env.open(article);
    env.open_dialog();
    let before = env.geometry(article);
    env.set_fields("legal", "portrait", "96");
    env.apply_page_layout();
    assert!(!env.pl_error_hidden, "unknown paper shows error region");
    assert!(!env.pl_error_text.is_empty(), "paper error has text");
    assert_eq!(env.saves.len(), 0, "invalid paper size saves nothing");
    equal_geometry(&env.geometry(article), &before, "invalid paper size");
    env.set_fields("a4", "diagonal", "96");
    env.apply_page_layout();
    assert!(!env.pl_error_hidden, "unknown orientation shows error region");
    assert_eq!(env.saves.len(), 0, "invalid orientation saves nothing");
    for margin in ["", "-4", "abc", "501", "24.5"] {
        env.set_fields("a4", "portrait", margin);
        env.apply_page_layout();
        assert_eq!(env.saves.len(), 0, "margin {margin:?} is rejected");
        equal_geometry(&env.geometry(article), &before, "rejected margin geometry");
    }
    env.set_fields("a4", "portrait", "0");
    env.apply_page_layout();
    assert_eq!(env.saves.len(), 1, "lower bound 0 px is accepted");
    env.open_dialog();
    env.set_fields("a4", "portrait", "396");
    env.apply_page_layout();
    assert_eq!(env.saves.len(), 2, "page-aware upper bound 396 px is accepted");
}

#[test]
fn close_cancels_pending_fields_and_apply_never_writes_other_document() {
    let mut env = DocsEnv::new();
    let article = env.make_article(None, "doc-3897");
    env.open(article);
    env.open_dialog();
    env.set_fields("letter", "landscape", "24");
    env.close_dialog();
    assert_eq!(env.saves.len(), 0, "Close saves nothing");
    assert!(env.style(article).0.is_empty(), "Close leaves geometry alone");
    env.open_dialog();
    env.set_fields("letter", "landscape", "24");
    let other = env.make_article(Some("<p>Other</p>"), "doc-other");
    env.open(other);
    env.apply_page_layout();
    assert_eq!(env.saves.len(), 0, "Apply after document switch saves nothing");
    assert_eq!(env.dataset_value(other, "pageSize"), None, "new doc untouched");
    assert!(env.style(other).0.is_empty(), "new doc geometry untouched");
}

#[test]
fn every_locale_catalog_carries_page_layout_keys() {
    let keys = [
        "docs-layout-dialog-title",
        "docs-layout-margins",
        "docs-layout-apply",
        "docs-layout-invalid-size",
        "docs-layout-invalid-orientation",
        "docs-layout-invalid-margin",
    ];
    for locale in LOCALES {
        let path = format!("botlib/locales/{locale}/docs-layout.ftl");
        let text = read(&path);
        for key in keys {
            let pattern = format!(r"(?m)^{key} = .+$");
            require_match(&text, &pattern, locale);
        }
    }
    let pt = read("botlib/locales/pt-BR/docs-layout.ftl");
    require_match(&pt, r"(?m)^docs-layout-paper = Tamanho do papel$", "pt-BR paper");
    require_match(&pt, r"(?m)^docs-layout-orientation = Orientação$", "pt-BR orientation");
    require_match(&pt, r"(?m)^docs-layout-margins = Margens$", "pt-BR margins");
}
