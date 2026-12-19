//! Offline Rust botcheck regression for issue #4488 (Designer Undo).
//!
//! Executes the shipped Designer state, nodes and context-menu modules inside
//! QuickJS with a minimal DOM. It drives the toolbar button handlers parsed
//! from designer.html, the real keyboard shortcut listener, inline and
//! properties-panel edit handlers, node dragging and connections.

#[path = "designer_undo/harness.rs"]
#[path = "designer_undo/harness.rs"]
mod harness;
#[path = "designer_undo/scenario.rs"]
#[path = "designer_undo/scenario.rs"]
mod scenario;

use rquickjs::{Context, Runtime};

const HTML_JS: &str = include_str!("../../../../../botui/ui/suite/designer.html");
const STATE_JS: &str = include_str!("../../../../../botui/ui/suite/designer-inline-state.js");
const NODES_JS: &str = include_str!("../../../../../botui/ui/suite/designer-inline-nodes.js");
const CONTEXT_JS: &str = include_str!("../../../../../botui/ui/suite/designer-inline-context-menu.js");

#[test]
fn designer_undo_restores_fields_and_keeps_history_independent() {
    let html_json = serde_json::to_string(HTML_JS).expect("serialize designer html");
    assert!(HTML_JS.contains("id=\"btn-undo\""), "designer.html ships Undo toolbar button");
    assert!(HTML_JS.contains("id=\"btn-redo\""), "designer.html ships Redo toolbar button");
    let state_at = HTML_JS.find("/suite/designer-inline-state.js").expect("state script");
    let nodes_at = HTML_JS.find("/suite/designer-inline-nodes.js").expect("nodes script");
    let context_at = HTML_JS.find("/suite/designer-inline-context-menu.js").expect("context script");
    assert!(
        state_at < nodes_at && nodes_at < context_at,
        "designer.html loads state -> nodes -> context menu"
    );

    let runtime = Runtime::new().expect("quickjs runtime");
    runtime.set_memory_limit(64 * 1024 * 1024);
    let context = Context::full(&runtime).expect("quickjs context");
    let result = context.with(|ctx| -> Result<String, String> {
        ctx.eval::<(), _>(harness::HARNESS_JS)
            .map_err(|error| format!("load harness: {error}"))?;
        let html_data = format!("globalThis.__DESIGNER_HTML__ = {html_json};");
        ctx.eval::<(), _>(html_data.as_str())
            .map_err(|error| format!("load designer html: {error}"))?;
        ctx.eval::<(), _>(STATE_JS)
            .map_err(|error| format!("load designer state: {error}"))?;
        ctx.eval::<(), _>(NODES_JS)
            .map_err(|error| format!("load designer nodes: {error}"))?;
        ctx.eval::<(), _>(CONTEXT_JS)
            .map_err(|error| format!("load designer context menu: {error}"))?;
        ctx.eval::<(), _>(scenario::SCENARIO_JS)
            .map_err(|error| format!("run designer undo scenarios: {error}"))?;
        ctx.eval::<String, _>("globalThis.__DESIGNER_UNDO_OK__ || ''")
            .map_err(|error| format!("read scenario result: {error}"))
    });
    assert_eq!(result.expect("quickjs scenarios"), "ok");
}
