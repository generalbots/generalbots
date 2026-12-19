use super::support::{
    count_matches, find_index, forbid_text, line_count, no_layout, ordered, read, require_text,
    span,
};

const SCROLL: &str = "botui/ui/suite/chat/messages/10_scroll.js";
const CHAT_A: &str = "botui/ui/suite/chat/chat-init_a.js";
const CHAT_B: &str = "botui/ui/suite/chat/chat-init_b.js";
const OWNED: &[&str] = &[SCROLL, CHAT_A, CHAT_B];

#[test]
fn chat_marker_rebuild_batches_every_read_before_write_phase() {
    let src = read(SCROLL);
    // GAP: upstream removed the phase comments and the old trailing marker;
    // the span now ends at the next function and the write phase starts at the
    // overlay clear, preserving read-before-write batching.
    let rebuild = span(
        &src,
        "function gbRefreshScrollbarMarkers() {",
        "function gbSyncMarkerOverlay() {",
        "marker rebuild",
    );
    let write_at = find_index(&rebuild, "overlay.innerHTML = \"\";", "marker write phase");
    let read_part = &rebuild[..write_at];
    let write_part = &rebuild[write_at..];
    for read_name in [
        "messages.scrollHeight",
        "messages.clientHeight",
        "messages.scrollTop",
        "getComputedStyle(",
        "it.el.offsetHeight",
        "m.offsetTop",
        "gbMarkerLabel(",
    ] {
        require_text(
            read_part,
            read_name,
            &format!("layout/label read captured up front: <{read_name}>"),
        );
    }
    no_layout(write_part, "the marker write phase");
    require_text(
        write_part,
        "overlay.innerHTML = \"\";",
        "overlay cleared in write phase",
    );
    require_text(
        write_part,
        "overlay.appendChild(marker);",
        "markers appended in write phase",
    );

    let label_fn = span(
        &src,
        "function gbMarkerLabel(message) {",
        "function gbMarkerJump(",
        "marker label",
    );
    forbid_text(label_fn, "innerText", "marker labels never read innerText");
    require_text(label_fn, "body.textContent", "marker labels use textContent");

    let jump = span(
        &src,
        "function gbMarkerJump(messages, target, top, live) {",
        "function gbRefreshScrollbarMarkers() {",
        "marker jump",
    );
    require_text(
        jump,
        "messages.getBoundingClientRect();",
        "jump reads container geometry on click",
    );
    forbid_text(rebuild, "getBoundingClientRect", "boot rebuild never reads bounding rects");
    require_text(
        rebuild,
        "marker.addEventListener(\"click\", function () { gbMarkerJump(messages, target, at, live); });",
        "marker clicks delegate to out-of-band jump helper",
    );
}

#[test]
fn chat_idle_and_timer_handlers_never_read_layout_and_focus_coalesces() {
    let src = read(SCROLL);
    let idle = span(
        &src,
        "window.gbIdle = function (fn) {",
        "function scheduleScrollbarMarkers() {",
        "shared idle scheduler",
    );
    require_text(
        idle,
        "requestIdleCallback(fn, { timeout: 800 })",
        "idle path preserved",
    );
    require_text(idle, "setTimeout(fn, 1)", "timer fallback preserved");
    no_layout(idle, "the shared idle scheduler");

    let markers = span(
        &src,
        "function scheduleScrollbarMarkers() {",
        "function initScrollbarMarkers() {",
        "marker scheduler",
    );
    require_text(
        markers,
        "if (gbMarkersRefreshQueued) return;",
        "marker rebuild coalesces duplicate events",
    );
    require_text(
        markers,
        "window.gbIdle(function () { gbMarkersRefreshQueued = false; gbRefreshScrollbarMarkers(); });",
        "marker rebuild is a pure idle delegation",
    );
    no_layout(markers, "the marker idle callback");

    let a = read(CHAT_A);
    // GAP: #1271/#2171/#2933 anchor comments were stripped upstream; adjacent
    // function boundaries delimit the same handlers.
    let focus = span(
        &a,
        "var gbFocusQueued = false;",
        "function autoFocusInput() {",
        "composer focus coalescing",
    );
    require_text(focus, "if (gbFocusQueued) return;", "focus requests coalesce");
    require_text(
        focus,
        "if (window.gbIdle) window.gbIdle(gbApplyComposerFocus);",
        "focus runs on shared idle pass",
    );
    require_text(
        focus,
        "else setTimeout(gbApplyComposerFocus, 1);",
        "focus keeps timer fallback",
    );
    let apply = span(
        &a,
        "function gbApplyComposerFocus() {",
        "function applyDeepLinkMessage() {",
        "one focus handler",
    );
    no_layout(apply, "the one focus handler");
    assert_eq!(
        count_matches(&a, ".focus("),
        1,
        "exactly one focus() call site in chat-init_a"
    );

    let auto = span(
        &a,
        "function autoFocusInput() {",
        "function refocusComposerAfterLayoutChange() {",
        "autofocus timer",
    );
    require_text(
        auto,
        "gbScheduleComposerFocus();",
        "autofocus no longer focuses inside timer",
    );
    no_layout(auto, "the autofocus timer");

    let interval = span(
        &a,
        "var iv = setInterval(function () {",
        "  }, 150);",
        "deep-link retry tick",
    );
    no_layout(interval, "the deep-link retry tick");
    forbid_text(interval, ".focus(", "retry tick never focuses inline");

    let init_a = span(
        &a,
        "function proceedWithChatInit() {",
        "var gbFocusQueued = false;",
        "deferred chat-init path",
    );
    no_layout(init_a, "the deferred chat-init path");

    let tail_at = find_index(
        &a,
        "function refocusComposerAfterLayoutChange() {",
        "refocus handler",
    );
    let tail = &a[tail_at..];
    require_text(
        tail,
        "setTimeout(gbScheduleComposerFocus, 120);",
        "refocus only queues idle pass",
    );
    forbid_text(tail, ".focus(", "no inline focus in refocus timer");
}

#[test]
fn chat_scroll_resize_mutation_and_init_work_coalesces() {
    let src = read(SCROLL);
    // GAP: #2933 anchor comment removed; the idle scheduler starts the end span.
    let sync = span(
        &src,
        "function scheduleMarkerSync() {",
        "window.gbIdle = function (fn) {",
        "marker sync scheduler",
    );
    require_text(
        sync,
        "if (gbMarkerSyncQueued) return;",
        "scroll marker sync coalesces per frame",
    );
    require_text(
        sync,
        "requestAnimationFrame(function () { gbMarkerSyncQueued = false; gbSyncMarkerOverlay(); });",
        "one geometry pass per frame",
    );

    let init = span(
        &src,
        "function initScrollbarMarkers() {",
        "if (document.readyState === \"loading\") {",
        "scroll marker init",
    );
    require_text(
        init,
        "messages.addEventListener(\"scroll\", scheduleMarkerSync, { passive: true });",
        "scroll uses coalesced sync",
    );
    require_text(
        init,
        "window.addEventListener(\"resize\", scheduleScrollbarMarkers);",
        "resize uses coalesced rebuild",
    );
    assert_eq!(
        count_matches(init, "scheduleScrollbarMarkers()"),
        2,
        "mutation and boot use same coalesced rebuild"
    );
    forbid_text(init, "gbSyncMarkerOverlay,", "scroll no longer syncs overlay per event");

    let b = read(CHAT_B);
    let live = span(
        &b,
        "var gbLiveEdgeQueued = false;",
        "var gbScrollFrameQueued = false;",
        "live edge scheduling",
    );
    require_text(
        live,
        "if (gbLiveEdgeQueued) return;",
        "live-edge pin coalesces resize + mutation",
    );
    require_text(
        live,
        "requestAnimationFrame(gbPinLiveEdge);",
        "one live-edge pass per frame",
    );

    let pin = span(
        &b,
        "function gbPinLiveEdge() {",
        "function gbScheduleLiveEdge() {",
        "live edge pin",
    );
    ordered(
        pin,
        &["var bottom = box.scrollHeight;", "box.scrollTop = bottom;"],
        "live-edge pass batches read before write",
    );

    let frame = span(
        &b,
        "function gbOnScrollFrame() {",
        "function setupEventHandlers() {",
        "scroll frame handler",
    );
    assert_eq!(
        count_matches(frame, "box.scrollHeight"),
        1,
        "scroll reads geometry once per frame"
    );
    ordered(
        frame,
        &[
            "var dist = box.scrollHeight - box.scrollTop - box.clientHeight;",
            "ChatState.isUserAtBottom = dist < threshold;",
            "updateScrollButton(dist);",
        ],
        "scroll reads once then writes state and button",
    );

    let handlers = span(
        &b,
        "if (messagesEl) {",
        "document.addEventListener(\"click\", function (e) {",
        "message event handlers",
    );
    require_text(
        handlers,
        "new ResizeObserver(gbScheduleLiveEdge)",
        "resize schedules shared pass",
    );
    require_text(
        handlers,
        "new MutationObserver(gbScheduleLiveEdge)",
        "mutation schedules shared pass",
    );
    assert_eq!(
        count_matches(handlers, "box.scrollTop = box.scrollHeight;"),
        0,
        "no observer pins layout inline"
    );
    require_text(
        handlers,
        "if (gbScrollFrameQueued) return;",
        "scroll listener coalesces bursts",
    );
    require_text(
        handlers,
        "requestAnimationFrame(gbOnScrollFrame);",
        "scroll schedules one frame",
    );
    forbid_text(&b, "input.focus(", "chat-init_b has no direct focus call");
    require_text(
        &b,
        "gbScheduleComposerFocus();",
        "idle refocus reuses shared focus pass",
    );
}

#[test]
fn incremental_chat_boot_keeps_modules_apis_and_pinned_literals() {
    for path in OWNED {
        let src = read(path);
        assert!(
            line_count(&src) < 450,
            "{path} must stay under 450 lines"
        );
        assert!(
            src.len() > 500,
            "{path} must remain a non-trivial shipped module"
        );
    }
    let src = read(SCROLL);
    require_text(&src, "function scrollToBottom(animate) {", "scroll API preserved");
    require_text(
        &src,
        "window.gbIdle = function (fn) {",
        "guard 68 idle helper literal survives",
    );
    require_text(
        &src,
        "gbIdle(function () { gbMarkersRefreshQueued = false; gbRefreshScrollbarMarkers(); });",
        "guard 68 marker callback literal survives",
    );
    require_text(
        &src,
        "function updateScrollButton(dist) {",
        "button API preserved",
    );
    assert_eq!(count_matches(&src, "gbT("), 2, "no new i18n key added");
    let a = read(CHAT_A);
    require_text(
        &a,
        "function proceedWithChatInit() {",
        "chat boot API preserved",
    );
    let b = read(CHAT_B);
    require_text(&b, "function setupEventHandlers() {", "chat init API preserved");
    require_text(
        &b,
        "window.gbIdle(function(){ if (typeof renderChatEmptyState === \"function\") renderChatEmptyState(); });",
        "guard 68 empty-state idle literal survives",
    );
    forbid_text(
        &b,
        "if (typeof renderChatEmptyState === \"function\") renderChatEmptyState();\n})();",
        "empty-state card still idle-deferred",
    );
}
