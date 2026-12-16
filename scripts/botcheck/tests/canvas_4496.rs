#[test]
fn advertised_canvas_tools_have_focus_scoped_shortcuts() {
    let source = include_str!("../../../botui/ui/suite/canvas/modules/01_canvas_state_events.js");
    let toolbar = include_str!("../../../botui/ui/suite/canvas/partials/02_toolbar.html");
    for (key, tool) in "vhpberolatsicf".chars().zip([
        "select", "pan", "pencil", "brush", "eraser", "rectangle", "ellipse",
        "line", "arrow", "text", "sticky", "image", "connector", "frame",
    ]) {
        assert!(toolbar.contains(&format!("data-tool=\"{tool}\"")));
        assert!(source.contains(&format!("{key}: \"{tool}\"")));
    }
    for guard in ["!e.isComposing", "!typing", "!inModal", "root.contains(target)", "C.selectTool(tool)"] {
        assert!(source.contains(guard));
    }
}
