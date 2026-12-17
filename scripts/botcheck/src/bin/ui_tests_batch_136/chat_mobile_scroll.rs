//! Rust port of botui/ui/suite/tests/webtest-ui-chat-mobile/20_scroll.js.
//!
//! The JS suite exercises chat/messages/10_scroll.js inside a Node `vm` DOM
//! stub. This port mirrors scroll pinning, reader intent, follow-live-edge,
//! marker overlay and label helpers with a pure-Rust clock/timer model.

use super::chat_mobile_dom::*;
use super::chat_mobile_harness::{marker_label, Engine};
use super::support::{require_text, suite};

fn scenario(count: usize, height: i64) -> Engine {
    let mut engine = Engine::transcript(count, height);
    engine.register_all();
    engine
}

#[test]
fn scroll_to_bottom_and_snap_to_bottom_pin_to_live_edge() {
    let mut t = scenario(10, 60);
    t.scroll_top = 0;
    t.scroll_to_bottom(false);
    assert_eq!(t.scroll_top, t.scroll_height(), "instant pin sets scrollTop to scrollHeight");
    t.scroll_top = 12;
    t.snap_to_bottom();
    assert_eq!(t.scroll_top, t.scroll_height(), "snapToBottom pins again");
    t.scroll_top = 0;
    t.scroll_to_bottom(true);
    assert_eq!(t.scroll_top, 0, "animated path delegates to scrollTo");
    assert_eq!(t.scroll_calls.len(), 1, "one scrollTo call recorded");
    match t.scroll_calls.first() {
        Some(call) => {
            assert_eq!(call.behavior, "smooth", "animated path requests smooth scrolling");
            assert_eq!(call.top, t.scroll_height(), "animated target is live edge");
        }
        None => assert!(false, "missing scroll call"),
    }
}

#[test]
fn stick_to_bottom_never_fights_reader_already_away_from_bottom() {
    let mut t = scenario(5, 60);
    t.is_user_at_bottom = false;
    assert_eq!(t.stick_timer_id(), None, "no timer armed before call");
    t.stick_to_bottom(1000);
    assert_eq!(t.stick_timer_id(), None, "isUserAtBottom false short-circuits");
    assert_eq!(t.active_intervals(), 0, "no interval left running");
}

#[test]
fn stick_to_bottom_keeps_single_interval_and_releases_on_reader_intent() {
    let mut t = scenario(5, 60);
    t.is_user_at_bottom = true;
    t.pin_cancel_at = 0;
    t.stick_to_bottom(5000);
    let first = t.stick_timer_id();
    t.stick_to_bottom(5000);
    assert_eq!(t.active_intervals(), 1, "re-arm does not stack intervals");
    assert!(first != t.stick_timer_id(), "existing timer was replaced");
    t.attach_reader_intent();
    t.scroll_top = 123;
    t.now = t.fixed_now + 10;
    t.dispatch_event("wheel");
    assert!(t.pin_cancel_at > 0, "wheel marks reader intent with fixed clock");
    t.advance(121);
    assert_eq!(t.stick_timer_id(), None, "interval cleared once intent detected");
    assert_eq!(t.active_intervals(), 0, "reader intent stops running interval");
    assert_eq!(t.scroll_top, 123, "transcript was not yanked to bottom");
}

#[test]
fn stick_to_bottom_pins_only_while_reader_stays_at_live_edge() {
    let mut t = scenario(5, 60);
    t.is_user_at_bottom = true;
    t.pin_cancel_at = 0;
    t.scroll_top = 0;
    t.stick_to_bottom(200);
    t.advance(121);
    assert_eq!(t.scroll_top, t.scroll_height(), "interval pins to live edge");
    t.advance(121);
    assert_eq!(t.stick_timer_id(), None, "interval self-releases at end of window");
}

#[test]
fn gb_attach_reader_intent_observes_all_touch_pointer_input_once() {
    let mut t = scenario(5, 60);
    t.attach_reader_intent();
    for event_type in [
        "wheel",
        "touchstart",
        "pointerdown",
        "mousedown",
        "keydown",
        "scroll",
    ] {
        assert!(
            t.listener_types.contains(event_type),
            "{event_type} listener attached"
        );
    }
    assert_eq!(t.reader_intent_attached, true, "attachment idempotent flag");
    let before = t.listener_types.len();
    t.attach_reader_intent();
    assert_eq!(t.listener_types.len(), before, "second attach adds no duplicate listeners");
    let src = suite("chat/messages/10_scroll.js");
    require_text(&src, "messages.dataset.gbReaderIntent = \"1\";", "reader intent guard");
}

#[test]
fn follow_live_edge_cancels_on_touchstart_and_leaves_viewport_alone() {
    let mut t = scenario(5, 60);
    t.is_user_at_bottom = true;
    t.pin_cancel_at = 0;
    t.scroll_top = 42;
    t.follow_live_edge(500);
    assert!(t.active_raf > 0, "follow step queued through requestAnimationFrame");
    t.dispatch_event("touchstart");
    t.flush_raf();
    assert_eq!(t.active_raf, 0, "cancelled follow schedules no further frames");
    assert_eq!(t.scroll_top, 42, "reader position unchanged");
}

#[test]
fn scroll_to_bottom_button_follows_distance_from_live_edge() {
    let mut t = scenario(200, 60);
    t.scroll_top = t.scroll_height() - t.client_height;
    t.update_scroll_button();
    assert_eq!(t.button_visible, false, "button hidden near bottom");
    t.scroll_top = 0;
    t.update_scroll_button();
    assert_eq!(t.button_visible, true, "button visible far from bottom");
}

#[test]
fn scrollbar_markers_cover_detached_virtualized_turns_and_jump_rematerializes() {
    let mut t = scenario(200, 60);
    t.scroll_top = t.scroll_height() - t.client_height;
    t.maybe_enable();
    t.force_update();
    t.flush_raf();
    let markers = t.scrollbar_markers();
    let user_count = t
        .order
        .iter()
        .filter(|id| match t.message(id) {
            Some(m) => m.kind == "user",
            None => false,
        })
        .count();
    assert!(user_count > 0, "user turns exist in tracked set");
    assert!(
        markers.iter().any(|marker| match t.message(&marker.id) {
            Some(m) => !m.live,
            None => false,
        }),
        "some user turns are offscreen"
    );
    assert!(t.markers_overlay, "marker overlay created");
    assert_eq!(markers.len(), user_count, "one marker per user turn, including detached");
    let detached_id = markers
        .iter()
        .find(|marker| match t.message(&marker.id) {
            Some(m) => !m.connected,
            None => false,
        })
        .map(|marker| marker.id.clone());
    let detached = match detached_id {
        Some(id) => id,
        None => {
            assert!(false, "no detached user target");
            return;
        }
    };
    assert_eq!(
        t.dom_connected_by_id(&detached).is_some(),
        false,
        "chosen target is placeholder-backed"
    );
    let mut clicked = false;
    for marker in &markers {
        if clicked {
            break;
        }
        t.click_marker(&marker.id);
        if t.dom_connected_by_id(&detached).is_some() {
            clicked = true;
        }
    }
    assert_eq!(clicked, true, "a marker click rematerialized detached target");
    assert!(!t.scroll_calls.is_empty(), "marker click issued smooth scrollTo");
    match t.scroll_calls.last() {
        Some(call) => assert_eq!(call.behavior, "smooth", "marker jump smooth behavior"),
        None => assert!(false, "missing scroll call"),
    }
}

#[test]
fn thinking_indicators_delegate_to_turn_state_machine() {
    let mut t = scenario(0, 60);
    t.show_thinking_indicator();
    t.hide_thinking_indicator();
    assert!(t.turn_calls.iter().any(|call| call == "start"), "start reached GBTurn");
    assert!(t.turn_calls.iter().any(|call| call == "forceHide"), "forceHide reached GBTurn");
}

#[test]
fn marker_labels_truncate_long_turns_and_use_relative_time() {
    let t = scenario(0, 60);
    let content = "x".repeat(90);
    let label = marker_label(&content, t.fixed_now - 65_000, t.fixed_now);
    assert!(label.chars().count() <= 80, "label is truncated: {label}");
    assert!(label.contains('\u{2026}'), "ellipsis marks truncation");
    assert!(label.contains("1m ago"), "relative time from fixed clock");
    let src = suite("chat/messages/10_scroll.js");
    require_text(&src, "text = text.slice(0, 61) + \"\\u2026\";", "source truncation marker");
    require_text(&src, "formatRelativeTime(ts)", "source relative timestamp");
}

#[test]
fn scroll_drift_during_pending_stream_is_not_treated_as_reader_intent() {
    let mut t = scenario(200, 60);
    t.scroll_top = t.scroll_height() - t.client_height;
    t.maybe_enable();
    t.force_update();
    t.flush_raf();
    t.attach_reader_intent();
    t.pin_cancel_at = 0;
    t.is_streaming = true;
    t.pending_response_at = t.fixed_now;
    t.is_user_at_bottom = false;
    t.scroll_top = 3000;
    t.force_update();
    assert_eq!(t.scroll_top, 3000, "windowing does not yank scrolling reader mid-answer");
    t.dispatch_event("scroll");
    assert_eq!(t.pin_cancel_at, 0, "pending stream suppresses intent marking");
    t.stick_to_bottom(1000);
    assert_eq!(t.stick_timer_id(), None, "stick-to-bottom stays disabled mid-stream");
}
