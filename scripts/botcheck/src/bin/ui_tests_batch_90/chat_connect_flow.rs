use super::support::{read, require_match};

const CONNECT: &str = "botui/ui/suite/chat/chat-connect.js";
const FORMS: &str = "botui/ui/suite/chat/modules/72_surface_forms.js";
const FLOW: &str = "botui/ui/suite/chat/modules/72_surface_connect.js";
const CONTEXT: &str = "botserver/crates/botintegrations/src/handlers_context.rs";
const COMMAND: &str = "botserver/src/core/bot/api_catalog/execute_integrations.rs";

#[test]
fn chat_connect_flow_persists_and_resumes_the_pending_provider() {
    let connect = read(CONNECT);
    require_match(&connect, r"gb_connect_pending", "pending storage key");
    require_match(&connect, r"original_request", "original request persisted");
    require_match(
        &connect,
        r"original_request: connectOriginalRequest\(\)",
        "pending write captures original request",
    );
    require_match(&connect, r"resumePendingConnect", "resume pending connect");
    require_match(&connect, r"connectResumeInsertedFor", "resume insertion guard");
    require_match(&connect, r"window\.addMessage", "resume through chat history");
    require_match(&connect, r"scheduleOAuthResume", "OAuth return resume");
    require_match(&connect, r"Object\.keys\(params\)\.forEach", "placeholder substitution");
    require_match(&connect, r"can_connect === false", "role gate before fields");
    require_match(&connect, r"chat-connect-forbidden-role", "forbidden role copy");
    require_match(&connect, r"sendConnectContinuation", "continues original turn");
}

#[test]
fn chat_connect_flow_cancel_control_is_wired() {
    let forms = read(FORMS);
    require_match(&forms, r"data-gb-connect-cancel", "cancel marker");
    require_match(&forms, r"GBConnectFlow\.cancel", "cancel flow call");
    require_match(&forms, r"chat-connect-cancelled", "cancel copy");
}

#[test]
fn chat_connect_flow_verifies_and_completes_the_connection() {
    let flow = read(FLOW);
    require_match(&flow, r#"/test""#, "POST test endpoint");
    require_match(&flow, r"last_test_status", "recorded last test status");
    require_match(&flow, r#"method: "DELETE""#, "rollback on failed verify");
    require_match(&flow, r"chat-connect-continue", "continue original request copy");
    require_match(&flow, r"connectPendingState\(null\)", "pending state cleared");
    require_match(&flow, r"function connectComplete\(", "completion helper");
    require_match(&flow, r#"data-gb-connect-complete", "true""#, "complete marker");
    require_match(&flow, r#"data-gb-connect-state", "connected""#, "connected state");
    require_match(&flow, r"connectCancelControl\(form, false\)", "cancel hidden after connect");
    require_match(&flow, r"connectComplete\(card, form\)", "completion invoked");
}

#[test]
fn chat_connect_flow_server_role_gate_and_connect_card_shape() {
    let context = read(CONTEXT);
    require_match(&context, r"fn can_connect", "server permission helper");
    require_match(&context, r#""can_connect": may_connect"#, "permission in context payload");
    require_match(&context, r#""role": role"#, "role in context payload");
    let command = read(COMMAND);
    assert!(
        !command.contains("ui_hint"),
        "connect.start must not advertise a leave-chat ui_hint"
    );
    require_match(
        &command,
        r#"format!\("app://integrations\?provider=\{\}", item\.id\)"#,
        "connect card deep link",
    );
}
