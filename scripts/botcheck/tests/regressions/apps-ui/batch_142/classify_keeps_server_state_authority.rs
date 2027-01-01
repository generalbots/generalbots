use super::support::{forbid_text, read, require_text};
use serde_json::{json, Value};
use std::collections::BTreeMap;

const JS_PATH: &str = "botui/ui/login/js/signup-resume.js";

fn bool_field(body: &Value, key: &str) -> bool {
    match body.get(key) {
        Some(Value::Bool(value)) => *value,
        _ => false,
    }
}

fn str_field(body: &Value, key: &str) -> Option<String> {
    match body.get(key) {
        Some(Value::String(value)) => Some(value.clone()),
        _ => None,
    }
}

fn terminal_state(state: &str) -> bool {
    matches!(
        state,
        "ready"
            | "quote_requested"
            | "needs_template_choice"
            | "failed"
            | "expired"
            | "cancelled"
    )
}

#[derive(Clone, Debug, PartialEq)]
struct Classification {
    state: String,
    verification_required: bool,
    setup_pending: bool,
    quote_only: bool,
    ready: bool,
    terminal: bool,
    polling_paused: bool,
    can_retry: bool,
    can_resend: bool,
    can_start_over: bool,
    next_action: String,
    first_bot_id: Option<String>,
    private_cloud_request: Option<Value>,
    support_reference: String,
    resend_after_seconds: Option<f64>,
}

fn classify(body: &Value) -> Classification {
    let state = match str_field(body, "state") {
        Some(value) if !value.is_empty() => value,
        _ => "failed".to_string(),
    };
    let quote_only = bool_field(body, "quote_only");
    let verification_required = bool_field(body, "verification_required")
        || state == "awaiting_verification";
    let setup_pending = bool_field(body, "setup_pending")
        || matches!(
            state.as_str(),
            "verified_setup_pending" | "provisioning" | "needs_template_choice" | "failed"
        );
    let ready = bool_field(body, "ready")
        && state == "ready"
        && !quote_only
        && !verification_required
        && !setup_pending;
    let terminal = bool_field(body, "terminal") || terminal_state(&state);
    let private_cloud_request = if quote_only {
        match body.get("private_cloud_request") {
            Some(Value::Object(map)) => Some(Value::Object(map.clone())),
            _ => None,
        }
    } else {
        None
    };
    let next_action = match str_field(body, "next_action") {
        Some(value) => value,
        None => {
            if ready {
                "open_home".to_string()
            } else {
                "verify_email".to_string()
            }
        }
    };
    let first_bot_id = if ready {
        str_field(body, "first_bot_id")
    } else {
        None
    };
    let support_reference = match str_field(body, "support_reference") {
        Some(value) => value,
        None => String::new(),
    };
    let resend_after_seconds = match body.get("resend_after_seconds") {
        Some(Value::Number(number)) => match number.as_f64() {
            Some(value) if value.is_finite() => Some(value),
            _ => None,
        },
        _ => None,
    };
    Classification {
        state,
        verification_required,
        setup_pending,
        quote_only,
        ready,
        terminal,
        polling_paused: bool_field(body, "polling_paused"),
        can_retry: bool_field(body, "can_retry"),
        can_resend: bool_field(body, "can_resend"),
        can_start_over: bool_field(body, "can_start_over"),
        next_action,
        first_bot_id,
        private_cloud_request,
        support_reference,
        resend_after_seconds,
    }
}

fn can_notify_embedded_parent(body: &Value) -> bool {
    let c = classify(body);
    c.ready && !c.verification_required && !c.setup_pending && !c.quote_only
}

fn navigation_target(body: &Value) -> &'static str {
    let c = classify(body);
    if c.ready {
        return "home";
    }
    if c.state == "quote_requested" || c.quote_only {
        return "quote_request";
    }
    if !c.verification_required && c.setup_pending {
        return "setup_pending";
    }
    if c.state == "cancelled" || c.state == "expired" {
        return "sign_up";
    }
    "verify_email"
}

fn next_poll_delay_ms(body: &Value, client_polls: f64) -> Option<f64> {
    let c = classify(body);
    if c.terminal || c.polling_paused || c.ready {
        return None;
    }
    let polls = if client_polls.is_finite() && client_polls > 0.0 {
        client_polls
    } else {
        0.0
    };
    if polls >= 60.0 {
        return None;
    }
    let server_seconds = match body.get("refresh_after_seconds") {
        Some(Value::Number(number)) => match number.as_f64() {
            Some(value) if value.is_finite() => value,
            _ => 5.0,
        },
        _ => 5.0,
    };
    Some((server_seconds * 1000.0).min(30000.0).max(1000.0))
}

fn is_unsafe_key(key: &str) -> bool {
    let lower = key.to_lowercase();
    if matches!(lower.as_str(), "__proto__" | "constructor" | "prototype") {
        return true;
    }
    [
        "token",
        "password",
        "passwd",
        "secret",
        "authorization",
        "cookie",
        "credential",
        "session",
    ]
    .iter()
    .any(|marker| lower.contains(marker))
}

fn action_payload(action: &str, extra: Option<&Value>) -> BTreeMap<String, Value> {
    let mut payload = BTreeMap::new();
    payload.insert("action".to_string(), Value::String(action.to_string()));
    if let Some(Value::Object(map)) = extra {
        for (key, value) in map {
            if !is_unsafe_key(key) {
                payload.insert(key.clone(), value.clone());
            }
        }
    }
    payload
}

#[test]
fn issue_4230_classify_keeps_server_state_authority() {
    let js = read(JS_PATH);
    require_text(&js, "root.GBSignupResume = api;", "CommonJS/browser export");
    for export in [
        "classify: classify",
        "canNotifyEmbeddedParent: canNotifyEmbeddedParent",
        "navigationTarget: navigationTarget",
        "nextPollDelayMs: nextPollDelayMs",
        "actionPayload: actionPayload",
    ] {
        require_text(&js, export, "signup-resume export");
    }
    for forbidden in ["fetch(", "XMLHttpRequest", "document.", "localStorage", "sessionStorage"] {
        forbid_text(&js, forbidden, "signup-resume stays pure");
    }
    for state in [
        "ready: true",
        "quote_requested: true",
        "needs_template_choice: true",
        "failed: true",
        "expired: true",
        "cancelled: true",
    ] {
        require_text(&js, state, "terminal state table");
    }
    require_text(&js, "state === \"awaiting_verification\"", "verification state");
    require_text(&js, "state === \"verified_setup_pending\"", "setup pending state");
    require_text(
        &js,
        "var ready = data.ready === true && state === \"ready\" && !quoteOnly &&",
        "ready requires explicit server flag",
    );
    require_text(&js, "Math.max(1000, Math.min(serverSeconds * 1000, 30000))", "poll delay clamp");
    require_text(&js, "polls >= 60", "client poll cap");
    require_text(&js, "var BLOCKED_KEYS = [\"__proto__\", \"constructor\", \"prototype\"];", "blocked payload keys");
    require_text(&js, "\"cookie\", \"credential\", \"session\"]", "secret key markers");

    let ready = classify(&json!({
        "state": "ready",
        "ready": true,
        "first_bot_id": "bot-7",
        "support_reference": "SG-ABCDEF12",
        "can_retry": true
    }));
    assert!(ready.ready && ready.terminal);
    assert!(!ready.verification_required && !ready.setup_pending && !ready.quote_only);
    assert_eq!(ready.next_action, "open_home");
    assert_eq!(ready.first_bot_id.as_deref(), Some("bot-7"));
    assert_eq!(ready.support_reference, "SG-ABCDEF12");
    assert!(can_notify_embedded_parent(&json!({"state": "ready", "ready": true})));
    assert!(!can_notify_embedded_parent(&json!({"state": "ready", "ready": true, "quote_only": true})));

    let awaiting = classify(&json!({"state": "awaiting_verification", "can_resend": true}));
    assert!(awaiting.verification_required && !awaiting.ready && !awaiting.setup_pending);
    assert!(awaiting.can_resend);
    assert_eq!(awaiting.first_bot_id, None);

    for state in ["verified_setup_pending", "provisioning", "needs_template_choice", "failed"] {
        let c = classify(&json!({"state": state}));
        assert!(c.setup_pending, "{state} is setup pending");
        assert!(!c.ready, "{state} is never ready");
    }
    for payload in [
        json!({"state": "ready", "ready": true, "quote_only": true}),
        json!({"state": "ready", "ready": true, "verification_required": true}),
        json!({"state": "ready", "ready": true, "setup_pending": true}),
        json!({"state": "ready"}),
    ] {
        assert!(!classify(&payload).ready, "ready cannot be inferred client-side");
    }

    let failed = classify(&json!({}));
    assert_eq!(failed.state, "failed");
    assert!(failed.terminal && failed.setup_pending && !failed.ready);
    let explicit = classify(&json!({
        "state": "provisioning",
        "terminal": false,
        "polling_paused": true,
        "next_action": "wait_for_setup",
        "resend_after_seconds": 12
    }));
    assert!(!explicit.terminal);
    assert!(explicit.polling_paused);
    assert_eq!(explicit.next_action, "wait_for_setup");
    assert_eq!(explicit.resend_after_seconds, Some(12.0));

    let quote = classify(&json!({
        "state": "quote_requested",
        "quote_only": true,
        "private_cloud_request": {"plan": "private-cloud", "quote_only": true}
    }));
    assert!(quote.quote_only && quote.terminal && !quote.ready);
    assert!(quote.private_cloud_request.is_some());
    let unsafe_quote = classify(&json!({
        "state": "quote_requested",
        "quote_only": true,
        "private_cloud_request": ["not", "an", "object"]
    }));
    assert_eq!(unsafe_quote.private_cloud_request, None);
    let non_quote = classify(&json!({
        "state": "quote_requested",
        "private_cloud_request": {"leak": true}
    }));
    assert_eq!(non_quote.private_cloud_request, None);
}

#[test]
fn issue_4230_navigation_polling_and_payload_guards() {
    assert_eq!(navigation_target(&json!({"state": "ready", "ready": true})), "home");
    assert_eq!(
        navigation_target(&json!({"state": "quote_requested", "private_cloud_request": null})),
        "quote_request"
    );
    assert_eq!(
        navigation_target(&json!({"state": "provisioning", "quote_only": true})),
        "quote_request"
    );
    assert_eq!(navigation_target(&json!({"state": "verified_setup_pending"})), "setup_pending");
    assert_eq!(navigation_target(&json!({"state": "cancelled"})), "sign_up");
    assert_eq!(navigation_target(&json!({"state": "expired"})), "sign_up");
    assert_eq!(navigation_target(&json!({"state": "awaiting_verification"})), "verify_email");
    assert_eq!(navigation_target(&json!({"state": "failed"})), "setup_pending");

    assert_eq!(next_poll_delay_ms(&json!({"state": "awaiting_verification"}), 1.0), Some(5000.0));
    assert_eq!(
        next_poll_delay_ms(&json!({"state": "awaiting_verification", "refresh_after_seconds": 2}), 1.0),
        Some(2000.0)
    );
    assert_eq!(
        next_poll_delay_ms(&json!({"state": "awaiting_verification", "refresh_after_seconds": 0}), 1.0),
        Some(1000.0)
    );
    assert_eq!(
        next_poll_delay_ms(&json!({"state": "awaiting_verification", "refresh_after_seconds": 60}), 1.0),
        Some(30000.0)
    );
    assert_eq!(next_poll_delay_ms(&json!({"state": "awaiting_verification"}), 59.0), Some(5000.0));
    assert_eq!(next_poll_delay_ms(&json!({"state": "awaiting_verification"}), 60.0), None);
    assert_eq!(next_poll_delay_ms(&json!({"state": "awaiting_verification"}), f64::NAN), Some(5000.0));
    assert_eq!(next_poll_delay_ms(&json!({"state": "provisioning", "polling_paused": true}), 1.0), None);
    assert_eq!(next_poll_delay_ms(&json!({"state": "failed"}), 1.0), None);
    assert_eq!(next_poll_delay_ms(&json!({"state": "ready", "ready": true}), 1.0), None);

    let payload = action_payload(
        "retry",
        Some(&json!({
            "state": "ready",
            "email": "safe@example.com",
            "Token": "secret-token",
            "passwd": "secret-passwd",
            "constructor": "blocked",
            "__proto__": "blocked",
            "session_id": "blocked",
            "authorizationHeader": "blocked",
            "safe": 1
        })),
    );
    assert_eq!(payload.get("action"), Some(&json!("retry")));
    assert_eq!(payload.get("state"), Some(&json!("ready")));
    assert_eq!(payload.get("email"), Some(&json!("safe@example.com")));
    assert_eq!(payload.get("safe"), Some(&json!(1)));
    for blocked in [
        "Token",
        "passwd",
        "constructor",
        "__proto__",
        "session_id",
        "authorizationHeader",
    ] {
        assert!(!payload.contains_key(blocked), "{blocked} must be stripped");
    }
    let array_extra = action_payload("verify", Some(&json!(["not", "object"])));
    assert_eq!(array_extra.len(), 1);
    assert_eq!(action_payload("start_over", None).len(), 1);

}
