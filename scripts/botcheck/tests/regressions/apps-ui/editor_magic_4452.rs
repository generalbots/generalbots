#[test]
fn magic_panel_reserves_space_for_dismissal() {
    let css = include_str!("../../../../../botui/ui/suite/editor-partials/02_magic-panel.css");
    let js = include_str!("../../../../../botui/ui/suite/editor/modules/01_editor_magic.js");
    assert!(css.contains("min(380px, calc(100% - 16px))"));
    assert!(css.contains("calc(100% - var(--magic-top) - 8px)"));
    assert!(js.contains("magicPanelInvoker.focus({ preventScroll: true })"));
    assert!(js.contains("e.key === 'Escape'"));
}

#[test]
fn analysis_suggestions_render_as_text() {
    let js = include_str!("../../../../../botui/ui/suite/editor/modules/01_editor_magic.js");
    assert!(js.contains("title.textContent = typeof item.title"));
    assert!(js.contains("description.textContent = typeof item.description"));
    assert!(!js.contains("+ s.description +"));
    assert!(!js.contains("window.magicImprovedCode"));
    assert!(js.contains("now.model === active.model && now.code === active.code"));
    assert!(js.contains("analyses.get(content) !== active"));
    assert!(js.contains("gb:session:cleared"));
}
