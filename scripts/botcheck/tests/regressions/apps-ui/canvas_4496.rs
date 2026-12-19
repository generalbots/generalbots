#[test]
fn advertised_canvas_tools_have_focus_scoped_shortcuts() {
    let source = include_str!("../../../../../botui/ui/suite/canvas/modules/01_canvas_state_events.js");
    let toolbar = include_str!("../../../../../botui/ui/suite/canvas/partials/02_toolbar.html");
    for (key, tool) in "vhpberolatsicf".chars().zip([
        "select", "pan", "pencil", "brush", "eraser", "rectangle", "ellipse",
        "line", "arrow", "text", "sticky", "image", "connector", "frame",
    ]) {
        let marker = format!("data-tool=\"{tool}\"");
        let button = toolbar.split_once(&marker).expect(tool).1.split_once('>').unwrap().0;
        let key = key.to_ascii_uppercase();
        let shortcut = format!("aria-keyshortcuts=\"{key}\"");
        assert_eq!(toolbar.matches(&shortcut).count(), 1);
        assert!(button.contains(&shortcut) && button.contains(&format!("({key})")));
        assert!(button.contains(&format!("canvasSelectTool('{tool}')")));
    }
    let handler = source.split_once("C.handleKeyDown = function").unwrap().1;
    let (guards, _) = handler.split_once("C.selectTool(button.dataset.tool)").unwrap();
    for guard in ["e.isComposing", "isTextControl(target)", "isOpenModal(target)",
        "!boardIsActive(target)", "!mod && !e.altKey && !e.shiftKey",
        "!root.contains(target)", "!root.contains(focused)", "isOpenModal(root.querySelector(\"#export-modal\"))", "aria-keyshortcuts", "lower.toUpperCase()"] {
        assert!(guards.contains(guard), "missing {guard}");
    }
}
