use super::support::{locale_catalog, require_match, suite, LOCALES};
use regex::Regex;

const KEYS: &[&str] = &[
    "chat-busy-send-head",
    "chat-busy-send-text",
    "chat-busy-send-wait",
    "chat-busy-send-stop",
    "chat-engine-error-not-linked",
    "chat-engine-error-switch-off",
    "chat-engine-error-unavailable",
    "chat-engine-error-model-unavailable",
    "chat-engine-error-workspace-failed",
    "chat-engine-error-account-model-off",
    "chat-engine-error-free-unavailable",
    "chat-engine-error-limit-reached",
    "chat-engine-error-unsafe-version",
    "chat-engine-error-choose-model",
    "chat-engine-error-back-at",
];

fn contains(source: &str, needle: &str, message: &str) {
    assert!(source.contains(needle), "{message}: <{needle}>");
}

#[test]
fn chat_parity_gaps_guard_source_contracts() {
    let send = suite("chat/chat-send_b.js");
    let model = suite("chat/chat-model-tag.js");
    let socket = suite("chat/chat-websocket_b.js");
    let turn = suite("chat/chat-turn-state.js");

    for (name, source) in [
        ("chat-send_b.js", &send),
        ("chat-model-tag.js", &model),
        ("chat-websocket_b.js", &socket),
        ("chat-turn-state.js", &turn),
    ] {
        let lines = super::support::line_count(source);
        assert!(lines < 450, "{name} is {lines} lines (limit 450)");
    }

    contains(&send, "window.sendMessage = guarded", "busy guard installs on the real send path");
    contains(&send, "__gbBusySendGuard", "busy guard is installed only once");
    contains(&send, "if (!busy()) return original.apply(this, arguments)", "unbusy sends pass through");
    contains(&send, "window.finalizeStreaming()", "stop-and-send cleans up the streaming bubble");
    contains(&send, "GBTurn.cancel", "stop-and-send cancels the running turn");
    contains(&send, "return original.apply(self, args)", "stop-and-send delivers the held message");
    contains(&send, "setAttribute(\"role\", \"alertdialog\")", "busy prompt is an accessible dialog");
    require_match(&send, r"head\.textContent = t\(", "busy head text goes through gbT");
    require_match(&send, r"text\.textContent = t\(", "busy body text goes through gbT");

    contains(&model, "__gbEngineErrors", "engine error wrapper is installed only once");
    contains(&model, "window.processMessage = wrapped", "engine errors intercept frame dispatcher");
    contains(&model, "!data.error_code || !CODES[data.error_code]", "unknown codes are ignored");
    contains(&model, "GBTurn.stale(data)", "stale error frame never ends the live turn");
    contains(&model, "window.finalizeStreaming()", "intercepted streaming bubble is cleaned up");
    contains(&model, "cs.cancelledAt = Date.now()", "error card closes late-frame window");
    contains(&model, "setAttribute(\"role\", \"alert\")", "refusal card is announced");
    contains(&model, "body.textContent = fill(", "server params inserted as text");
    contains(&model, "gbResendChatPayload", "retry reuses structured original payload");
    contains(&model, "gb-parity-model-btn", "choose-another-model opens model menu");
    for code in [
        "agent_not_linked",
        "agent_switch_off",
        "agent_unavailable",
        "agent_model_unavailable",
        "agent_workspace_failed",
        "account_model_off",
        "free_model_unavailable",
        "agent_limit_reached",
        "agent_unsafe_version",
    ] {
        contains(&model, &format!("{code}: ["), &format!("code {code} is actionable"));
    }

    contains(&turn, "current.cancelledAt = Date.now()", "turn state stamps cancel window");
    assert_eq!(
        super::support::count_matches(&turn, "current.cancelledAt = Date.now()"),
        2,
        "both cancel() and forceHide() stamp the window"
    );
    contains(&socket, "__gbCancelGuard", "cancel guard installed only once");
    contains(&socket, "window.processMessage = wrapped", "cancel guard wraps frame dispatcher");
    contains(&socket, "Date.now() - Number(cs.cancelledAt) > WINDOW_MS", "window is bounded");
    contains(&socket, "GBTurn.active()", "a new turn is never suppressed");
    contains(
        &socket,
        "window.addEventListener(\"gb-chat-message-sent\"",
        "next send clears the marker",
    );
}

#[test]
fn chat_parity_gaps_keys_have_locale_values() {
    let sources = format!(
        "{}{}{}",
        suite("chat/chat-send_b.js"),
        suite("chat/chat-model-tag.js"),
        suite("chat/chat-websocket_b.js")
    );
    let locales: Vec<&str> = LOCALES
        .iter()
        .copied()
        .filter(|locale| *locale != "it" && *locale != "ru")
        .collect();
    assert_eq!(locales.len(), 8);

    for key in KEYS {
        let quoted = format!("\"{key}\"");
        assert!(sources.contains(&quoted), "{key} is used by chat JS");
        let pattern = format!(r"(?m)^{key} = (.+)$");
        let value_rx = match Regex::new(&pattern) {
            Ok(rx) => rx,
            Err(error) => {
                assert!(false, "bad regex {pattern}: {error}");
                continue;
            }
        };
        for locale in &locales {
            let catalog = locale_catalog(locale, "ui-chat.ftl");
            let some = value_rx.captures(&catalog);
            let non_empty = match some {
                Some(caps) => match caps.get(1) {
                    Some(m) => !m.as_str().trim().is_empty(),
                    None => false,
                },
                None => false,
            };
            assert!(non_empty, "{locale}/{key} has a non-empty value");
        }
    }
}
