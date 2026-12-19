use super::support::{
    between, count_matches, forbid_text, read, require_text, slice_from, ordered,
};

const SHARED: &str = "botserver/crates/botdocs/src/shared_link.rs";
const GATES: &str = "botserver/crates/botdocs/src/shared_link_gates.rs";
const AUDIT: &str = "botserver/crates/botdocs/src/access_audit.rs";

const HOOK: &str =
    "crate::office::batch_105::folder_root::access_audit::record_shared_view_with_ip(&state, &link.resource_id, ip.as_deref());";
const IP_ASSIGN: &str = "let ip = client_ip(Some(&addr));";
const CONNECT: &str = "ConnectInfo(addr): ConnectInfo<SocketAddr>,";
const TEST_IP_DECL: &str = "const TEST_IP: &str = \"203.0.113.7\";";

#[test]
fn shared_link_client_ip_comes_only_from_connect_info_not_headers() {
    let src = read(SHARED);

    require_text(
        &src,
        "use axum::extract::{ConnectInfo, Path, State};",
        "ConnectInfo extractor is imported",
    );
    require_text(
        &src,
        "use std::net::SocketAddr;",
        "SocketAddr type is imported",
    );
    require_text(
        &src,
        "pub async fn handle_shared_document(",
        "shared-link handler is shipped",
    );
    let gates = read(GATES);
    require_text(&gates, "fn client_ip(", "client_ip helper is shipped");

    let helper = slice_from(&gates, "fn client_ip(", "client_ip helper");
    require_text(
        &helper,
        "fn client_ip(addr: Option<&SocketAddr>) -> Option<String> {",
        "client_ip accepts only an optional socket address",
    );
    require_text(
        &helper,
        "addr.map(|socket| socket.ip().to_string())",
        "client_ip derives the address from the socket and drops the port",
    );
    for forbidden in [
        "HeaderMap",
        ".headers()",
        "headers",
        "x-forwarded-for",
        "X-Forwarded-For",
        "header(",
    ] {
        forbid_text(
            &helper,
            forbidden,
            "client_ip must not read request headers",
        );
    }

    let handler = between(
        &src,
        "pub async fn handle_shared_document(",
        "async fn load_link(",
        "shared document handler",
    );
    require_text(
        &handler,
        CONNECT,
        "handler receives the peer address from ConnectInfo",
    );
    require_text(
        &handler,
        IP_ASSIGN,
        "handler derives the audit IP from the connected socket",
    );
    for forbidden in [
        "HeaderMap",
        ".headers()",
        "x-forwarded-for",
        "X-Forwarded-For",
        "header(",
    ] {
        forbid_text(
            &handler,
            forbidden,
            "handler view IP must not come from a request header",
        );
    }
}

#[test]
fn ip_aware_view_hook_runs_after_load_before_response_and_gates_fail_closed() {
    let src = read(SHARED);
    let gates = read(GATES);
    let audit = read(AUDIT);

    require_text(
        &src,
        "pub async fn handle_shared_document(",
        "shared-link handler is shipped",
    );
    require_text(
        &gates,
        "fn role_allows_source(",
        "role capability gate is shipped",
    );
    require_text(
        &gates,
        "fn body_for_link<'a>(",
        "body gate is shipped",
    );
    require_text(&gates, "fn not_found()", "generic not_found helper is shipped");
    require_text(
        &audit,
        "pub fn record_shared_view_with_ip(",
        "IP-aware view recorder ships",
    );

    let roles = between(
        &gates,
        "fn role_allows_source(",
        "/// The single decision for releasing source bytes",
        "role_allows_source",
    );
    require_text(
        &roles,
        "\"viewer\" | \"commenter\" | \"editor\" | \"owner\"",
        "the source-capable role set is an explicit allow-list",
    );
    require_text(
        &roles,
        "\"viewer\"",
        "viewer carries read, so it is source-capable since #3011",
    );

    let body = between(
        &gates,
        "fn body_for_link<'a>(",
        "/// Unknown, expired, revoked",
        "body_for_link",
    );
    require_text(
        &body,
        "role_allows_source(role)",
        "body gate applies the role capability",
    );
    require_text(
        &body,
        "is_valid_token(token)",
        "body gate checks the token shape",
    );
    require_text(
        &body,
        "if allowed { source } else { \"\" }",
        "disallowed roles get an empty body",
    );
    let not_found = between(
        &gates,
        "fn not_found()",
        "/// #2452 — resolve the caller's address",
        "not_found helper",
    );
    require_text(
        &not_found,
        "StatusCode::NOT_FOUND",
        "not_found returns 404",
    );
    require_text(
        &not_found,
        "\"Link not found\"",
        "not_found uses the generic message",
    );

    let handler = between(
        &src,
        "pub async fn handle_shared_document(",
        "async fn load_link(",
        "shared document handler",
    );
    require_text(
        &handler,
        IP_ASSIGN,
        "socket IP is captured in the handler",
    );
    require_text(
        &handler,
        HOOK,
        "IP-aware view hook is present with ip.as_deref()",
    );
    ordered(
        &handler,
        "let document = load_document_from_drive(",
        IP_ASSIGN,
        "IP capture must follow a successful document load",
    );
    ordered(
        &handler,
        IP_ASSIGN,
        HOOK,
        "view hook must follow IP capture",
    );
    ordered(
        &handler,
        HOOK,
        "Ok(Json(SharedDocument {",
        "view hook must precede the response",
    );
    require_text(
        &handler,
        "if !is_valid_token(&token)",
        "malformed token is rejected before any audit",
    );
    require_text(
        &handler,
        "link_is_expired(link.expires_at, chrono::Utc::now())",
        "expired link is rejected before any audit",
    );
    forbid_text(
        &handler,
        "record_shared_view(",
        "the old non-IP view hook must not be used",
    );

    let recorder = between(
        &audit,
        "pub fn record_shared_view_with_ip(",
        "/// Call only after the export bytes have actually been produced.",
        "record_shared_view_with_ip",
    );
    require_text(
        &recorder,
        "AccessAuditEvent::shared_view(resource_id).with_ip(ip)",
        "recorder attaches the caller IP to a shared-view event",
    );
    let append = between(
        &audit,
        "fn append(conn: &mut PgConnection, event: &AccessAuditEvent) {",
        "fn record(state: &DocState, event: AccessAuditEvent) {",
        "access audit append",
    );
    require_text(
        &append,
        ".bind::<Nullable<Text>, _>(event.ip.as_deref())",
        "IP is bound as Nullable<Text>",
    );
    require_text(
        &audit,
        "record_shared_view_with_ip(state, resource_id, None);",
        "legacy wrapper stays additive and delegates to the IP-aware recorder",
    );
}

#[test]
fn three_deterministic_shared_view_ip_tests_ship() {
    let src = read(SHARED);
    let tests = slice_from(&src, "#[cfg(test)]", "shared_link test module");
    assert!(
        !tests.is_empty(),
        "test module span must be non-empty"
    );

    require_text(
        &tests,
        TEST_IP_DECL,
        "RFC 5737 TEST-NET documentation address is pinned",
    );
    require_text(
        &tests,
        "fn view_ip_comes_from_the_connected_socket()",
        "socket-IP test exists",
    );
    require_text(
        &tests,
        "fn missing_socket_address_stays_none()",
        "None-socket test exists",
    );
    require_text(
        &tests,
        "fn view_event_with_ip_stays_anonymous_and_content_free()",
        "anonymous content-free event test exists",
    );
    assert_eq!(
        count_matches(&tests, "fn view_ip_comes_from_the_connected_socket()"),
        1,
        "socket-IP test must be declared exactly once"
    );
    assert_eq!(
        count_matches(&tests, "fn missing_socket_address_stays_none()"),
        1,
        "None-socket test must be declared exactly once"
    );
    assert_eq!(
        count_matches(
            &tests,
            "fn view_event_with_ip_stays_anonymous_and_content_free()"
        ),
        1,
        "anonymous event test must be declared exactly once"
    );

    require_text(
        &tests,
        "assert_eq!(ip.as_deref(), Some(TEST_IP));",
        "socket test asserts the exact peer address",
    );
    require_text(
        &tests,
        "assert!(ip.is_some_and(|value| !value.contains(':')))",
        "port is excluded from the IP",
    );
    require_text(
        &tests,
        "assert_eq!(client_ip(None), None);",
        "missing socket stays None, no fabricated IP",
    );
    require_text(
        &tests,
        "AccessAuditEvent::shared_view(\"doc-1\").with_ip(ip.as_deref())",
        "event test attaches the socket IP",
    );
    require_text(
        &tests,
        "assert_eq!(event.resource_type, \"docs\");",
        "event stays docs-scoped",
    );
    require_text(
        &tests,
        "assert_eq!(event.actor_id, \"anonymous-guest\");",
        "event stays anonymous",
    );
    require_text(
        &tests,
        "assert_eq!(event.action, \"view\");",
        "event action stays view",
    );
    require_text(
        &tests,
        "assert!(event.payload.as_object().is_some_and(|map| map.len() == 1));",
        "payload keeps exactly one key",
    );
    require_text(
        &tests,
        "assert!(event.payload.get(\"token\").is_none());",
        "no capability token in the payload",
    );
    require_text(
        &tests,
        "assert!(event.payload.get(\"content\").is_none());",
        "no document body in the payload",
    );
    require_text(
        &tests,
        "assert_eq!(event.ip.as_deref(), Some(TEST_IP));",
        "event carries the socket IP",
    );
}
