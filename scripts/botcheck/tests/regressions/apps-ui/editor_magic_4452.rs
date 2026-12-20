#[test]
fn magic_panel_reserves_space_for_dismissal() {
    let css = include_str!("../../../../../botui/ui/suite/editor-partials/02_magic-panel.css");
    let js = include_str!("../../../../../botui/ui/suite/editor/modules/01_editor_magic.js");
    assert!(css.contains("min(380px, calc(100% - 16px))"));
    assert!(css.contains("calc(100% - var(--magic-top) - 8px)"));
    assert!(js.contains("magicPanelInvoker.focus({ preventScroll: true })"));
    assert!(js.contains("e.key === 'Escape'"));
}
