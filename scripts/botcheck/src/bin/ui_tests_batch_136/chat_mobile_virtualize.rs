//! Rust port of botui/ui/suite/tests/webtest-ui-chat-mobile/10_virtualize.js.
//!
//! The JS suite runs chat/messages/15_virtualize.js inside a Node `vm` DOM
//! stub. This port mirrors the windowing model in pure Rust and keeps static
//! source contracts for placeholder markup attributes. Real vm/DOM execution
//! remains a reported gap.

use super::chat_mobile_dom::*;
use super::chat_mobile_harness::{Engine, GAP};
use super::support::{require_text, suite};

fn run_window(engine: &mut Engine) {
    engine.maybe_enable();
    engine.force_update();
    engine.flush_raf();
}

fn near_bottom(engine: &mut Engine) {
    engine.scroll_top = engine.scroll_height() - engine.client_height;
}

fn anchor_top(engine: &Engine, id: &str) -> Option<i64> {
    let mut acc = 0;
    for i in 0..engine.order.len() {
        let current = match engine.order.get(i) {
            Some(value) => value,
            None => continue,
        };
        if current.as_str() == id {
            return Some(100 - engine.scroll_top + acc);
        }
        acc += engine.height_at(i) + GAP;
    }
    None
}

#[test]
fn windowing_stays_off_below_enable_at_120_and_engages_at_120() {
    let mut below = Engine::transcript(119, 60);
    below.register_all();
    below.maybe_enable();
    assert_eq!(below.is_enabled(), false, "119 messages must not window");
    assert_eq!(below.count(), 119, "all 119 tracked");
    let mut at = Engine::transcript(120, 60);
    at.register_all();
    at.maybe_enable();
    assert_eq!(at.is_enabled(), true, "120 messages must window");
    assert_eq!(at.count(), 120, "all 120 tracked");
}

#[test]
fn offscreen_messages_become_height_preserving_indexed_placeholders() {
    let mut engine = Engine::transcript(200, 60);
    engine.register_all();
    near_bottom(&mut engine);
    run_window(&mut engine);
    assert_eq!(engine.is_enabled(), true, "enabled at 200");
    assert_eq!(engine.count(), 200, "no message lost from tracking");
    let placeholders = engine.placeholder_slots();
    assert_eq!(
        engine.dom_message_slots() + placeholders.len(),
        200,
        "one DOM slot per message after replacement"
    );
    assert!(engine.live_count() <= 140, "MAX_LIVE 140 respected");
    assert!(
        engine.live_count() < 200 && engine.live_count() > 0,
        "a real window was applied"
    );
    assert_eq!(
        placeholders.len(),
        200 - engine.live_count(),
        "one placeholder per offscreen item"
    );
    for (index, height) in &placeholders {
        assert!(*index < 200, "placeholder index in range");
        assert_eq!(*height, 60, "placeholder preserves measured 60px height");
        let id = format!("msg-{index}");
        match engine.message(&id) {
            Some(m) => assert_eq!(m.live, false, "tracked item marked offscreen"),
            None => assert!(false, "tracked item missing for {id}"),
        }
    }
    match engine.message("msg-199") {
        Some(m) => {
            assert_eq!(m.live, true, "latest message stays live at tail");
            assert_eq!(m.connected, true, "latest node still connected");
        }
        None => assert!(false, "latest message missing"),
    }
    let source = suite("chat/messages/15_virtualize.js");
    require_text(&source, "ph.className = \"gb-vplaceholder\";", "placeholder class");
    require_text(&source, "ph.setAttribute(\"data-gb-vi\", String(i));", "placeholder index attr");
    require_text(&source, "ph.setAttribute(\"aria-hidden\", \"true\");", "placeholder aria-hidden");
    require_text(
        &source,
        "ph.style.cssText = \"height:\" + (it.h || 48) + \"px;",
        "placeholder preserves measured height",
    );
}

#[test]
fn pinned_and_streaming_nodes_stay_live_even_outside_window() {
    let mut engine = Engine::transcript(200, 60);
    engine.register_all();
    engine.set_pinned("msg-5");
    engine.rename_message("msg-10", "streaming-77");
    engine.streaming_message_id = Some("streaming-77".to_string());
    near_bottom(&mut engine);
    run_window(&mut engine);
    match engine.message("msg-5") {
        Some(m) => {
            assert_eq!(m.live, true, "data-gb-vpin keeps item 5 live");
            assert_eq!(m.connected, true, "pinned node connected");
        }
        None => assert!(false, "pinned item missing"),
    }
    match engine.message("streaming-77") {
        Some(m) => {
            assert_eq!(m.live, true, "streaming id keeps item 10 live");
            assert_eq!(m.connected, true, "streaming node connected");
        }
        None => assert!(false, "streaming item missing"),
    }
    assert_eq!(
        engine.placeholder_slots().len(),
        200 - engine.live_count(),
        "pins are excluded from the placeholder set"
    );
}

#[test]
fn anchor_compensation_restores_reading_position_after_layout_shift() {
    let mut engine = Engine::transcript(200, 20);
    engine.register_all();
    near_bottom(&mut engine);
    run_window(&mut engine);
    let placeholders = engine.placeholder_slots();
    match placeholders.first() {
        Some((_, height)) => assert_eq!(*height, 20, "placeholder preserves 20px exactly"),
        None => assert!(false, "expected placeholder"),
    }
    engine.set_offset_height("msg-50", 60);
    engine.scroll_top = 2400;
    let container_top = 100;
    let mut anchor_id = String::new();
    let mut anchor_top_before = 0;
    let mut acc = 0;
    for i in 0..engine.order.len() {
        let id = match engine.order.get(i) {
            Some(value) => value.clone(),
            None => continue,
        };
        let live_connected = match engine.message(&id) {
            Some(m) => (m.live, m.connected, m.h),
            None => continue,
        };
        if live_connected.0 && live_connected.1 {
            let top = container_top - engine.scroll_top + acc;
            if top + live_connected.2 > container_top + 1 {
                anchor_id = id;
                anchor_top_before = top;
                break;
            }
        }
        acc += live_connected.2 + GAP;
    }
    assert!(!anchor_id.is_empty(), "an anchor exists in the live set");
    let before = engine.scroll_top;
    engine.force_update();
    engine.flush_raf();
    match engine.message("msg-50") {
        Some(m) => assert_eq!(m.connected, true, "grown node rematerialized in live window"),
        None => assert!(false, "grown node missing"),
    }
    assert_eq!(
        engine.scroll_top,
        before + 40,
        "compensation applied the 40px growth delta once"
    );
    let after = match anchor_top(&engine, &anchor_id) {
        Some(value) => value,
        None => {
            assert!(false, "anchor missing after update");
            return;
        }
    };
    assert!(
        (after - anchor_top_before).abs() <= 1,
        "anchor top restored: {anchor_top_before} -> {after}"
    );
}

#[test]
fn ensure_visible_and_ensure_by_id_rematerialize_detached_message() {
    let mut engine = Engine::transcript(200, 60);
    engine.register_all();
    near_bottom(&mut engine);
    run_window(&mut engine);
    assert_eq!(engine.dom_connected_by_id("msg-5").is_some(), false, "item 5 offscreen before probe");
    engine.ensure_visible("msg-5");
    assert_eq!(engine.dom_connected_by_id("msg-5").is_some(), true, "ensureVisible reattached node");
    match engine.message("msg-5") {
        Some(m) => assert_eq!(m.live, true, "item 5 marked live again"),
        None => assert!(false, "item 5 missing"),
    }
    run_window(&mut engine);
    let found = engine.ensure_by_id("msg-5");
    assert_eq!(found.as_deref(), Some("msg-5"), "ensureById resolves tracked detached nodes");
    assert_eq!(engine.dom_connected_by_id("msg-5").is_some(), true, "ensureById materializes before returning");
}

#[test]
fn clear_materializes_before_reset_and_remove_drops_placeholder_and_item() {
    let mut engine = Engine::transcript(200, 60);
    engine.register_all();
    near_bottom(&mut engine);
    run_window(&mut engine);
    engine.clear();
    assert_eq!(engine.is_enabled(), false, "clear disables windowing");
    assert_eq!(engine.count(), 0, "clear empties tracking");
    assert_eq!(engine.dom_message_slots(), 200, "all messages restored on clear");
    assert_eq!(engine.placeholder_slots().len(), 0, "no placeholder survives clear");

    let mut other = Engine::transcript(200, 60);
    other.register_all();
    near_bottom(&mut other);
    run_window(&mut other);
    let placeholders_before = other.placeholder_slots().len();
    other.remove_message("msg-10");
    assert_eq!(other.count(), 199, "remove drops one tracked item");
    assert_eq!(
        other.placeholder_slots().len(),
        placeholders_before - 1,
        "remove deletes the item's placeholder"
    );
}

#[test]
fn suppress_persist_and_append_target_guard_mid_batch_registration() {
    let mut engine = Engine::transcript(200, 60);
    engine.register_all();
    engine.suppress_persist = true;
    engine.maybe_enable();
    assert_eq!(engine.is_enabled(), false, "no windowing during history replay");
    engine.suppress_persist = false;
    engine.maybe_enable();
    assert_eq!(engine.is_enabled(), true, "windowing resumes after replay");

    engine.append_target = Some("fragment".to_string());
    let before = engine.count();
    let registered = engine.register_child_under_append_target("fragment");
    assert_eq!(registered, false, "register skips nodes still in appendTarget");
    assert_eq!(engine.count(), before, "tracked count unchanged");
    engine.append_target = None;
}

#[test]
fn register_all_and_after_history_render_rebuild_tracking_from_changed_transcript() {
    let mut engine = Engine::transcript(130, 60);
    engine.register_all();
    near_bottom(&mut engine);
    run_window(&mut engine);
    engine.clear();
    engine.remove_container_front(20);
    engine.register_all();
    assert_eq!(engine.count(), 110, "tracking reflects external removals");
    assert_eq!(engine.is_enabled(), false, "registerAll resets enablement");
    engine.after_history_render();
    assert_eq!(engine.count(), 110, "afterHistoryRender registers rebuilt transcript");
    assert_eq!(engine.is_enabled(), false, "110 messages stay below threshold");
    for k in 0..15 {
        let id = format!("msg-{}", 900 + k);
        engine.append_message(&id, "bot", 60);
    }
    engine.after_history_render();
    assert_eq!(engine.count(), 125, "rebuilt transcript now exceeds threshold");
    assert_eq!(engine.is_enabled(), true, "afterHistoryRender enables windowing at 125");
}
