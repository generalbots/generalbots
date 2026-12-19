use serde_json::{json, Value};

use super::dom::Dom;
use super::turn_core::{Engine, TurnOpts};

fn indicator(dom: &Dom, messages: usize) -> Option<usize> {
    dom.query_selector(messages, "#thinking-indicator")
}

#[test]
fn chat_turn_state_matches_the_browser_regression() {
    let mut engine = Engine::new();
    let messages = engine.mount_messages();
    let opts = TurnOpts::session("session-1");
    engine.start("hello", &opts);
    assert_eq!(engine.state(&TurnOpts::default()), "queued", "start enters queued");
    assert!(indicator(&engine.dom, messages).is_some(), "indicator is visible immediately after send");
    let el = indicator(&engine.dom, messages).unwrap_or(0);
    assert_eq!(
        engine.dom.get_attr(el, "data-turn-state"),
        "queued",
        "indicator exposes data-turn-state=queued"
    );
    assert_eq!(
        engine.dom.nodes[messages]
            .dataset
            .get("turnState")
            .cloned()
            .unwrap_or_default(),
        "queued",
        "container exposes data-turn-state"
    );

    assert!(engine.thinking(&TurnOpts::default()), "thinking frame accepted");
    assert_eq!(engine.state(&TurnOpts::default()), "thinking", "thinking state reached");
    assert!(indicator(&engine.dom, messages).is_some(), "thinking frame does not hide the indicator");

    engine.observe(
        &json!({"message_type": 2, "content": "", "is_complete": false, "thinking": true}),
        &TurnOpts::default(),
    );
    assert!(indicator(&engine.dom, messages).is_some(), "keepalive/empty bot frame keeps the indicator");

    engine.observe(
        &json!({"type": "TOOL_CALL_START", "data": {"name": "search"}}),
        &TurnOpts::default(),
    );
    assert_eq!(engine.state(&TurnOpts::default()), "tool", "tool call enters tool state");
    assert!(indicator(&engine.dom, messages).is_some(), "tool frame keeps the indicator");
    let el = indicator(&engine.dom, messages).unwrap_or(0);
    let label = engine.dom.query_selector(el, ".thinking-label").unwrap_or(0);
    assert!(
        engine.dom.text_content(label).contains("search"),
        "tool frame labels the running step"
    );

    assert!(engine.visible(&TurnOpts::default()), "visible content accepted");
    assert_eq!(engine.state(&TurnOpts::default()), "streaming", "streaming state reached");
    assert!(indicator(&engine.dom, messages).is_none(), "indicator yields to the streaming bubble");
    assert!(engine.visible(&TurnOpts::default()), "a second chunk stays streaming");

    let frame = json!({"content": "answer", "session_id": "session-1"});
    let answer_opts = TurnOpts::content("answer");
    assert!(engine.complete(Some(&frame), &answer_opts), "completion ends the turn");
    assert_eq!(engine.state(&TurnOpts::default()), "idle", "turn is gone after completion");
    assert!(
        !engine.complete(Some(&frame), &answer_opts),
        "a second completion is refused"
    );

    engine.start("next", &opts);
    assert!(
        engine.stale(&json!({"content": "answer", "session_id": "session-1"}), &TurnOpts::default()),
        "duplicate completion of the previous turn is stale"
    );
    assert!(
        engine.stale(&json!({"content": "answer", "session_id": "other-session"}), &TurnOpts::default()),
        "frame from another conversation is stale"
    );
    assert!(
        !engine.stale(&json!({"content": "fresh", "session_id": "session-1"}), &TurnOpts::default()),
        "the live turn's own completion is accepted"
    );
    assert!(indicator(&engine.dom, messages).is_some(), "stale frames leave the live indicator alone");
    engine.thinking(&TurnOpts::default());
    assert!(
        !engine.stale(&json!({"content": "answer", "session_id": "session-1"}), &TurnOpts::default()),
        "a legitimate repeat of the same text still lands once frames arrive"
    );

    engine.fail("Provider error", &TurnOpts::default());
    assert_eq!(engine.state(&TurnOpts::default()), "error", "fail enters error state");
    let err_el = match indicator(&engine.dom, messages) {
        Some(el) => el,
        None => 0,
    };
    assert!(err_el != 0, "error keeps a visible element");
    let retry = engine.dom.query_selector(err_el, ".thinking-retry").unwrap_or(0);
    let stop = engine.dom.query_selector(err_el, ".thinking-stop").unwrap_or(0);
    assert_eq!(
        engine.dom.nodes[retry].style.get("display").cloned().unwrap_or_default(),
        "",
        "error shows the retry action"
    );
    assert_eq!(
        engine.dom.nodes[stop].style.get("display").cloned().unwrap_or_default(),
        "none",
        "error hides the stop action"
    );
    engine.set_ws_ready();
    engine.start("stop me", &opts);
    assert!(engine.cancel(&TurnOpts::default()), "cancel ends the active turn");
    assert_eq!(engine.sent.len(), 1, "cancel sends run_cancel");
    assert_eq!(
        engine.sent.first().and_then(|frame| frame.get("type")).and_then(Value::as_str),
        Some("run_cancel"),
        "cancel sends run_cancel payload"
    );
    assert_eq!(engine.state(&TurnOpts::default()), "idle", "cancelled turn is not active");

    let stock_pane = engine.mount_messages();
    let tab_pane = engine.dom.create("div");
    let tab_messages = engine.dom.create_class("div", "chat-pane-messages");
    engine.dom.append(tab_pane, tab_messages);
    engine.start("tab A", &TurnOpts::tab_pane("tab-a", stock_pane));
    engine.start("tab B", &TurnOpts::tab_pane("tab-b", tab_pane));
    assert!(indicator(&engine.dom, stock_pane).is_some(), "tab A indicator lives in its own pane");
    assert!(indicator(&engine.dom, tab_messages).is_some(), "tab B indicator lives in its own pane");
    let a_id = indicator(&engine.dom, stock_pane)
        .map(|el| engine.dom.get_attr(el, "data-turn-id"))
        .unwrap_or_default();
    let b_id = indicator(&engine.dom, tab_messages)
        .map(|el| engine.dom.get_attr(el, "data-turn-id"))
        .unwrap_or_default();
    assert_ne!(a_id, b_id, "turns carry distinct ids");

    let done_frame = json!({"content": "done"});
    assert!(engine.complete(Some(&done_frame), &TurnOpts::tab_content("tab-a", "done")));
    assert!(
        !engine.thinking(&TurnOpts::tab("tab-a")),
        "a frame right after completion does not resurrect the spinner"
    );

    engine.force_hide(&TurnOpts::default());
    assert!(
        indicator(&engine.dom, stock_pane).is_none() && indicator(&engine.dom, tab_messages).is_none(),
        "forceHide clears every pane"
    );
}
