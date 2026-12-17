use super::support::{count_matches, read, require_text};

const SEND_A: &str = "botui/ui/suite/chat/chat-send_a.js";
const SEND_B: &str = "botui/ui/suite/chat/chat-send_b.js";
const WS_A: &str = "botui/ui/suite/chat/chat-websocket_a.js";
const INIT_A: &str = "botui/ui/suite/chat/chat-init_a.js";
const RUNNER: &str = "botui/ui/suite/tests/webtest-office-fidelity.js";

#[test]
fn chat_access_modules_and_pinned_apis_ship() {
    for rel in [SEND_A, SEND_B, WS_A, INIT_A] {
        let src = read(rel);
        assert!(
            src.split('\n').count() < 450,
            "{rel} must stay under 450 lines"
        );
        assert!(
            src.len() > 500,
            "{rel} must remain a shipped module"
        );
    }
    let send_a = read(SEND_A);
    require_text(
        &send_a,
        "function sendMessage(messageContent, extra) {",
        "send API preserved",
    );
    require_text(
        &send_a,
        "function armChatPending(text) {",
        "pending watchdog preserved",
    );
    let send_b = read(SEND_B);
    require_text(
        &send_b,
        "window.sendMessage = sendMessage;",
        "global send export preserved",
    );
    require_text(
        &send_b,
        "function queueOfflineMessage(payload) {",
        "offline queue API preserved",
    );
    let ws_a = read(WS_A);
    require_text(
        &ws_a,
        "function showBotUnavailable(botName) {",
        "missing-bot handler preserved",
    );
    let init_a = read(INIT_A);
    assert_eq!(
        count_matches(&init_a, ".focus("),
        1,
        "guard 75's single-focus pin in chat-init_a is untouched"
    );

    let runner = read(RUNNER);
    require_text(
        &runner,
        "require(\"./webtest-office-fidelity/82_chat_access_failure\")",
        "guard 82 required by runner",
    );
    require_text(
        &runner,
        "require(\"./webtest-office-fidelity/82b_chat_access_failure_nonvacuity\")",
        "split non-vacuity guard required by runner",
    );
}
