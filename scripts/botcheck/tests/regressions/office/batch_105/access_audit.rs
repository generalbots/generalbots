use super::support::{
    absent, between, count_matches, find_index, from, read, require_file, require_text,
};

const ACCESS_AUDIT: &str = "botserver/crates/botdocs/src/access_audit.rs";
const SHARED_LINK: &str = "botserver/crates/botdocs/src/shared_link.rs";
const SHARED_GATES: &str = "botserver/crates/botdocs/src/shared_link_gates.rs";
const EXPORT_HANDLERS: &str = "botserver/crates/botdocs/src/handlers_api/export.rs";
const LIB: &str = "botserver/crates/botdocs/src/lib.rs";

const SHARED_HOOK: &str =
    "crate::office::batch_105::folder_root::access_audit::record_shared_view_with_ip(&state, &link.resource_id, ip.as_deref());";
const SHARED_IP_ASSIGN: &str = "let ip = client_ip(Some(&addr));";
const EXPORT_FN: &str =
    "pub fn export(actor_id: &str, actor_name: &str, resource_id: &str, format: &str) -> Self {";
const VIEW_FN: &str = "pub fn shared_view(resource_id: &str) -> Self {";
const FORMATS: &[&str] = &["pdf", "docx", "odt", "md", "html", "txt"];

fn handler_span(src: &str, index: usize) -> String {
    let mut positions: Vec<usize> = Vec::new();
    for fmt in FORMATS {
        let marker = format!("pub async fn handle_export_{fmt}(");
        positions.push(find_index(src, &marker, &format!("export handler {marker}")));
    }
    let start = positions[index];
    let end = if index + 1 < positions.len() {
        positions[index + 1]
    } else {
        src.len()
    };
    assert!(end > start, "export handler span must be non-empty");
    match src.get(start..end) {
        Some(span) => span.to_string(),
        None => String::new(),
    }
}

#[test]
fn shared_link_read_emits_anonymous_content_free_view_event() {
    let shared_src = read(SHARED_LINK);
    let gates_src = read(SHARED_GATES);

    let view = between(
        ACCESS_AUDIT,
        VIEW_FN,
        "/// An export performed by a verified Docs user",
    );

    require_file(
        ACCESS_AUDIT,
        r#"const RESOURCE_DOCS: &str = "docs";"#,
        "Docs resource type is fixed to the share dialog's value",
    );
    require_file(
        ACCESS_AUDIT,
        r#"const ANONYMOUS_GUEST: &str = "anonymous-guest";"#,
        "guest actor marker exists for a token redeemed without a session",
    );

    for field in [
        "resource_type: RESOURCE_DOCS,",
        "actor_id: ANONYMOUS_GUEST.to_string(),",
        "actor_name: ANONYMOUS_GUEST_NAME.to_string(),",
        r#"action: "view","#,
        r#"payload: serde_json::json!({ "via": "shared-link" }),"#,
    ] {
        require_text(&view, field, &format!("view event carries {field}"));
    }

    let payloads = count_matches(&view, "serde_json::json!(");
    assert_eq!(
        payloads, 1,
        "view event must build exactly one payload literal, found {payloads}"
    );
    assert!(
        !view.contains("token") && !view.contains("content"),
        "view payload must not mention token or content :: <{view}>"
    );

    require_text(
        &shared_src,
        SHARED_HOOK,
        "shared-link read route records the IP-aware view",
    );
    require_text(
        &shared_src,
        "ConnectInfo(addr): ConnectInfo<SocketAddr>,",
        "shared-link route takes the peer address from ConnectInfo",
    );
    require_text(
        &shared_src,
        SHARED_IP_ASSIGN,
        "view IP is derived from the accepted socket, not request input",
    );
    require_text(
        &gates_src,
        "fn client_ip(addr: Option<&SocketAddr>) -> Option<String>",
        "client_ip accepts only the socket address",
    );
    require_text(
        &gates_src,
        "addr.map(|socket| socket.ip().to_string())",
        "client_ip keeps only the socket IP, never the port",
    );
    let client_ip_span = from(&gates_src, "fn client_ip(", "client_ip definition");
    assert!(
        !client_ip_span.contains("HeaderMap") && !client_ip_span.contains("headers"),
        "client_ip must never read request headers :: <{client_ip_span}>"
    );

    let handler = between(
        SHARED_LINK,
        "pub async fn handle_shared_document(",
        "async fn load_link(",
    );
    for forbidden in [
        "HeaderMap",
        "x-forwarded-for",
        "X-Forwarded-For",
        ".headers()",
        "header(",
    ] {
        assert!(
            !handler.contains(forbidden),
            "shared-link view IP must not come from a request header/body <{forbidden}>"
        );
    }
}

#[test]
fn every_export_handler_appends_owner_format_client_ip_event() {
    let audit_src = read(ACCESS_AUDIT);
    let export_fn = between(
        ACCESS_AUDIT,
        EXPORT_FN,
        "/// Mirror of `collab_routes::helpers::record_activity`'s INSERT",
    );

    for field in [
        "resource_type: RESOURCE_DOCS,",
        "actor_id: actor_id.to_string(),",
        "actor_name: actor_name.to_string(),",
        r#"action: "export","#,
        r#"payload: serde_json::json!({ "format": format }),"#,
    ] {
        require_text(&export_fn, field, &format!("export event carries {field}"));
    }

    let payloads = count_matches(&export_fn, "serde_json::json!(");
    assert_eq!(
        payloads, 1,
        "export event must build exactly one payload literal, found {payloads}"
    );
    assert!(
        !export_fn.contains("content") && !export_fn.contains("bytes"),
        "export payload must not carry document content :: <{export_fn}>"
    );

    let ip_fields = count_matches(&audit_src, "pub ip: Option<String>,");
    assert!(
        ip_fields >= 3,
        "event, row and read DTO must all carry ip :: found {ip_fields}"
    );
    require_text(
        &audit_src,
        "pub fn with_ip(mut self, ip: Option<&str>) -> Self {",
        "with_ip is the additive IP attach point",
    );
    require_text(
        &audit_src,
        "self.ip = ip.map(|addr| addr.to_string());",
        "with_ip stores the caller's address verbatim",
    );
    require_text(
        &audit_src,
        "const INSERT_WITH_IP: &str",
        "IP-aware INSERT is shipped",
    );
    require_text(
        &audit_src,
        "actor_name, action, payload, ip)",
        "IP-aware INSERT includes the ip column",
    );
    require_text(
        &audit_src,
        "VALUES ($1, $2, $3, $4, $5, $6, $7)",
        "IP-aware INSERT binds seven values",
    );
    require_text(
        &audit_src,
        ".bind::<Nullable<Text>, _>(event.ip.as_deref())",
        "IP-aware INSERT binds the event IP as nullable text",
    );
    require_text(
        &audit_src,
        "const INSERT_WITHOUT_IP: &str",
        "legacy deployments keep a no-IP fallback",
    );
    require_text(
        &audit_src,
        "AccessAuditEvent::export(user.id(), user.display_name(), resource_id, format).with_ip(ip),",
        "export hook forwards the verified Docs user, format and caller IP",
    );
    require_text(
        &audit_src,
        "fn record_export_access_with_ip(",
        "IP-aware export recorder is shipped",
    );
    require_text(
        &audit_src,
        "record_export_access_with_ip(state, user, resource_id, format, None);",
        "no-IP wrapper stays additive for existing callers",
    );

    let src = read(EXPORT_HANDLERS);
    for (index, fmt) in FORMATS.iter().enumerate() {
        let span = handler_span(&src, index);
        require_text(
            &span,
            "crate::office::batch_105::folder_root::access_audit::record_export_access_with_ip(",
            &format!("handle_export_{fmt} must append the IP-aware export audit hook"),
        );
        require_text(
            &span,
            &format!("\"{fmt}\","),
            &format!("handle_export_{fmt} must pass its own format token"),
        );
        require_text(
            &span,
            "Some(client_ip.as_str())",
            &format!("handle_export_{fmt} must pass the connected client's IP"),
        );
        require_text(
            &span,
            "let client_ip = addr.ip().to_string();",
            &format!("handle_export_{fmt} must resolve the IP from ConnectInfo"),
        );
    }
}

#[test]
fn audit_hooks_are_fail_closed_and_ip_unit_tests_exist() {
    let lib_src = read(LIB);
    require_text(&lib_src, "pub mod access_audit;", "access_audit is compiled into botdocs");

    let shared = between(
        SHARED_LINK,
        "pub async fn handle_shared_document(",
        "async fn load_link(",
    );
    let load = shared.find("let document = load_document_from_drive(");
    let ip_assign = shared.find(SHARED_IP_ASSIGN);
    let view_hook = shared.find(SHARED_HOOK);
    let response = shared.find("Ok(Json(SharedDocument {");
    assert!(
        load.is_some() && ip_assign.is_some() && view_hook.is_some() && response.is_some(),
        "view hook markers must all exist :: <{}>",
        shared.chars().take(420).collect::<String>()
    );
    if let (Some(load_at), Some(ip_at), Some(hook_at), Some(response_at)) =
        (load, ip_assign, view_hook, response)
    {
        assert!(
            load_at < ip_at && ip_at < hook_at && hook_at < response_at,
            "view hook must run only after a successful load and socket-IP capture :: <{}>",
            shared.chars().take(420).collect::<String>()
        );
    }

    let src = read(EXPORT_HANDLERS);
    for (index, fmt) in FORMATS.iter().enumerate() {
        let span = handler_span(&src, index);
        let analytics = format!(r#"record_export(&state, "{fmt}", started).await;"#);
        let hook = "crate::office::batch_105::folder_root::access_audit::record_export_access_with_ip(";
        let analytics_at = span.find(&analytics);
        let hook_at = span.find(hook);
        assert!(
            analytics_at.is_some() && hook_at.is_some(),
            "export hook markers must exist for {fmt} :: <{}>",
            span.chars()
                .rev()
                .take(260)
                .collect::<String>()
                .chars()
                .rev()
                .collect::<String>()
        );
        if let (Some(a), Some(b)) = (analytics_at, hook_at) {
            assert!(
                a < b,
                "export hook must follow successful render for {fmt} :: <{}>",
                span.chars()
                    .rev()
                    .take(260)
                    .collect::<String>()
                    .chars()
                    .rev()
                    .collect::<String>()
            );
        }
        require_text(
            &span,
            "ConnectInfo(addr): ConnectInfo<SocketAddr>",
            &format!("export handler must take the connected peer address for {fmt}"),
        );
    }

    let audit_src = read(ACCESS_AUDIT);
    let tests = from(&audit_src, "#[cfg(test)]", "access_audit test module");
    require_text(
        tests,
        "fn shared_view_is_anonymous_and_content_free()",
        "shared-view unit test must exist",
    );
    require_text(
        tests,
        "fn export_keeps_only_owner_and_format()",
        "export unit test must exist",
    );
    assert!(
        tests.contains(r#"assert!(event.payload.get("token").is_none());"#)
            && tests.contains(r#"assert!(event.payload.get("content").is_none());"#),
        "shared-view test must assert no token/content in payload"
    );
    require_text(
        tests,
        "assert!(event.payload.as_object().is_some_and(|map| map.len() == 1));",
        "export test must assert exactly one payload key",
    );
    assert!(
        tests.contains("fn event_with_ip_carries_the_callers_address()")
            && tests.contains("fn event_without_ip_stays_none()"),
        "IP attach/detach unit tests must exist"
    );
    assert!(
        tests.contains("fn row_and_dto_round_trip_a_present_ip()")
            && tests.contains("fn row_and_dto_round_trip_an_absent_ip()"),
        "IP row/DTO round-trip unit tests must exist"
    );
}
