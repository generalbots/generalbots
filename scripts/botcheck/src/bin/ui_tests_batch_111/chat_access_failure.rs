use super::support::{
    count_matches, forbid_text, locale_has_key, read, require_text, span, LOCALES_EIGHT,
};

const SEND_A: &str = "botui/ui/suite/chat/chat-send_a.js";
const SEND_B: &str = "botui/ui/suite/chat/chat-send_b.js";
const WS_A: &str = "botui/ui/suite/chat/chat-websocket_a.js";
const RUNNER: &str = "botui/ui/suite/tests/webtest-office-fidelity.js";
const KEY: &str = "chat-bot-private-signin";
const FALLBACK: &str = "This bot is private — sign in to continue";

#[test]
fn chat_access_reset_helper_and_send_fail_fast_contract() {
    let src = read(SEND_A);
    let helper = span(
        &src,
        "function clearBlockedChatTurn()",
        "\nwindow.clearBlockedChatTurn = clearBlockedChatTurn;",
    );
    assert!(
        helper.len() > 100,
        "non-vacuity: reset helper must be substantial, got {}",
        helper.len()
    );
    require_text(&helper, "GBTurn.forceHide", "stuck progress element is removed");
    require_text(&helper, "clearChatPending", "pending timers and status are cleared");
    require_text(
        &src,
        "window.clearBlockedChatTurn = clearBlockedChatTurn;",
        "helper shared with WS handlers",
    );

    let send = span(
        &src,
        "function sendMessage(messageContent, extra) {",
        "\n}\n",
    );
    assert!(
        send.len() > 2000,
        "non-vacuity: sendMessage body must be substantial, got {}",
        send.len()
    );
    let branch = span(
        &send,
        "var blocked = (ChatState.botAccess",
        "  var MAX_ATTACH_BYTES = 50 * 1024 * 1024;",
    );
    for needle in [
        "ChatState.botAccess === \"auth_required\" || window.chatAccessTerminal === \"auth\"",
        "ChatState.botAccess === \"probe_error\" || window.chatAccessTerminal === \"probe\"",
        "if (blocked) {",
        "clearBlockedChatTurn();",
        "blockedInput.value = content",
        "notify(chatPrivateSigninMessage(), \"error\")",
        "notify(",
        "return;",
    ] {
        require_text(&branch, needle, "block branch");
    }
    forbid_text(&branch, "queueOfflineMessage(", "no silent offline retry on terminal access");
    forbid_text(&branch, "addMessage(", "blocked send paints no user bubble");
    assert_eq!(
        count_matches(&branch, "gbT("),
        0,
        "block branch adds no gbT call"
    );
    let at_branch = send.find("var blocked = (ChatState.botAccess");
    let at_turn = send.find("GBTurn.start(");
    let at_bubble = send.find("addMessage(\"user\", display)");
    let at_queue = send.find("queueOfflineMessage(payload)");
    let branch_ok = match (at_branch, at_turn, at_bubble, at_queue) {
        (Some(branch), Some(turn), Some(bubble), Some(queue)) => {
            bubble > branch && turn > branch && queue > branch
        }
        _ => false,
    };
    assert!(
        branch_ok,
        "block branch must run before bubble/turn/queue \
         (branch={at_branch:?} bubble={at_bubble:?} turn={at_turn:?} queue={at_queue:?})"
    );
}

#[test]
fn chat_access_paint_boundary_rechecks_latch() {
    let send = read(SEND_A);
    let late = span(
        &send,
        "var lateBlocked = (ChatState.botAccess",
        "\n  addMessage(\"user\", display);",
    );
    assert!(
        late.len() > 250,
        "non-vacuity: paint-boundary guard must be substantial"
    );
    for needle in [
        "ChatState.botAccess === \"auth_required\" || window.chatAccessTerminal === \"auth\"",
        "ChatState.botAccess === \"probe_error\" || window.chatAccessTerminal === \"probe\"",
        "clearBlockedChatTurn();",
        "lateInput.value = content",
        "notify(chatPrivateSigninMessage(), \"error\")",
        "return;",
    ] {
        require_text(&late, needle, "paint guard");
    }
    forbid_text(&late, "addMessage(", "paint-boundary guard paints no bubble");
    let at_late = send.find("var lateBlocked = (ChatState.botAccess");
    let at_bubble = send.find("addMessage(\"user\", display);");
    let ordered = match (at_late, at_bubble) {
        (Some(late_at), Some(bubble_at)) => bubble_at > late_at,
        _ => false,
    };
    assert!(ordered, "the re-check must run before the bubble");
    assert_eq!(
        count_matches(&send, "addMessage(\"user\", display)"),
        1,
        "one user-bubble paint site"
    );

    let send_b = read(SEND_B);
    let queue = span(
        &send_b,
        "function queueOfflineMessage(payload) {",
        "\nfunction ensureChatConnection() {",
    );
    forbid_text(&queue, "addMessage(", "blocked queue branch paints no bubble");
}

#[test]
fn chat_access_late_denial_probe_and_ws_contract() {
    let ws = read(WS_A);
    let auth = span(
        &ws,
        "function showAuthRequired(botName) {",
        "function showProbeError(botName) {",
    );
    let probe = span(
        &ws,
        "function showProbeError(botName) {",
        "function recoverFromUnavailableBot() {",
    );
    for (label, body) in [
        ("the private-bot handler", &auth),
        ("the probe-failure handler", &probe),
    ] {
        require_text(
            body,
            "if (typeof window.clearBlockedChatTurn === \"function\") window.clearBlockedChatTurn();",
            label,
        );
    }
    require_text(&auth, "private; WebSocket not attempted", "pinned diagnostic");
    require_text(&ws, "function probeBotAccess(done) {", "access probe API preserved");
    require_text(&ws, "\"allowed\" : \"auth_required\"", "terminal auth state recorded");
    let helper = span(
        &ws,
        "function chatPrivateSigninMessage()",
        "function showAuthRequired(botName) {",
    );
    let lookup = format!("gbT(\"{KEY}\", \"{FALLBACK}\")");
    require_text(&helper, &lookup, "catalogue lookup for auth message");
    assert_eq!(
        count_matches(&ws, &format!("gbT(\"{KEY}\"")),
        1,
        "exactly one gbT call for {KEY} in the WS module"
    );

    let probe_fn = span(
        &ws,
        "function probeBotAccess(done) {",
        "function chatPrivateSigninMessage()",
    );
    require_text(
        &probe_fn,
        "throw new Error(\"probe_failed\")",
        "failed-probe signal raised",
    );
    let caught = span(&probe_fn, ".catch(function (err) {", "    });");
    for needle in [
        "ChatState.botAccess = \"probe_error\"",
        "window.clearBlockedChatTurn();",
        "window.gbRestoreBlockedComposer()",
        "Could not reach the chat server",
    ] {
        require_text(&caught, needle, "probe catch");
    }
    let at_clear = caught.find("window.clearBlockedChatTurn();");
    let at_done = caught.find("done(\"probe_error\")");
    let reset_ok = match (at_clear, at_done) {
        (Some(clear), Some(done)) => done > clear,
        _ => false,
    };
    assert!(reset_ok, "reset must run before handing result to stale callback");

    let send = read(SEND_A);
    require_text(
        &send,
        "function gbRestoreBlockedComposer()",
        "composer recovery helper shipped",
    );
    require_text(
        &send,
        "window.gbRestoreBlockedComposer = gbRestoreBlockedComposer;",
        "composer recovery helper shared",
    );
    require_text(
        &send,
        "ChatState.offlineQueue.filter(",
        "stranded payload is not left queued",
    );

    require_text(&ws, "var chatAccessTerminal = \"\";", "module-level sticky flag");
    require_text(&probe_fn, "chatAccessTerminal = \"probe\";", "probe failure latches");
    require_text(
        &probe_fn,
        "chatAccessTerminal = ChatState.botAccess === \"allowed\" ? \"\" : \"auth\";",
        "only allowed probe clears latch",
    );
    assert_eq!(
        count_matches(&ws, "ChatState.botAccess = null;"),
        2,
        "both existing retry resets preserved"
    );
    require_text(&send, "window.chatAccessTerminal === \"auth\"", "auth latch reaches send");
    require_text(&send, "window.chatAccessTerminal === \"probe\"", "probe latch reaches send");
    let send_b = read(SEND_B);
    require_text(&send_b, "|| window.chatAccessTerminal)", "queue guard honours latch");
}

#[test]
fn chat_access_offline_queue_and_locale_contract() {
    let send_b = read(SEND_B);
    let queue = span(
        &send_b,
        "function queueOfflineMessage(payload) {",
        "\nfunction ensureChatConnection() {",
    );
    require_text(
        &queue,
        "ChatState.botAccess === \"auth_required\" || ChatState.botAccess === \"probe_error\"",
        "terminal access gates optimistic path",
    );
    let at_gate = queue.find("if (ChatState.botAccess ===");
    let at_return = at_gate.and_then(|gate| queue[gate..].find("return;").map(|at| gate + at));
    let at_promise = at_gate.and_then(|gate| {
        queue[gate..]
            .find("chat-reconnecting-queued")
            .map(|at| gate + at)
    });
    let promise_ok = match (at_gate, at_return, at_promise) {
        (Some(gate), Some(ret), Some(promise)) => ret > gate && promise > ret,
        _ => false,
    };
    assert!(
        promise_ok,
        "delivery promise must be unreachable after terminal gate"
    );
    require_text(&queue, "window.gbRestoreBlockedComposer()", "queued text restored");
    require_text(&queue, "window.clearBlockedChatTurn()", "stuck turn cleared");
    require_text(&queue, "chat-reconnecting-queued", "normal reconnect queued toast");

    for locale in LOCALES_EIGHT.iter().copied() {
        assert!(
            locale_has_key(locale, KEY),
            "{locale} is missing key {KEY}"
        );
    }

    let runner = read(RUNNER);
    require_text(
        &runner,
        "require(\"./webtest-office-fidelity/82_chat_access_failure\")",
        "guard 82 required by runner",
    );
}
