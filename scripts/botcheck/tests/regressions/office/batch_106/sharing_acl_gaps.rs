use super::support::{
    between, count_matches, find_index, read, require_text, slice_between, slice_from,
};

const SHARED_LINK: &str = "botserver/crates/botdocs/src/shared_link.rs";
const SHARED_GATES: &str = "botserver/crates/botdocs/src/shared_link_gates.rs";
const EXPORT_HANDLERS: &str = "botserver/crates/botdocs/src/handlers_api/export.rs";
const AST_HANDLER: &str = "botserver/crates/botdocs/src/handlers_api/ast.rs";
const ACCESS_CONTROL: &str = "botserver/crates/botdocs/src/access_control/mod.rs";
const ACCESS_AUDIT: &str = "botserver/crates/botdocs/src/access_audit.rs";

fn contains(rel: &str, needle: &str, message: &str) {
    let src = read(rel);
    assert!(
        src.contains(needle),
        "{message} <{needle}> in {rel}"
    );
}

#[test]
fn anonymous_capability_read_gates_source_by_link_role() {
    contains(
        SHARED_LINK,
        "pub async fn handle_shared_document(",
        "shared document route is shipped",
    );
    contains(
        SHARED_LINK,
        "pub struct SharedDocument {",
        "response DTO is shipped",
    );
    contains(
        SHARED_LINK,
        "pub content: String,",
        "response DTO carries a content field",
    );
    contains(
        SHARED_LINK,
        "pub role: String,",
        "response DTO carries a role field",
    );
    contains(
        SHARED_LINK,
        "FROM resource_links WHERE token = $1",
        "token-only lookup is shipped",
    );
    contains(
        SHARED_LINK,
        "resolve_owner(&state, &link)",
        "owner namespace comes from the link row",
    );
    contains(
        SHARED_LINK,
        "load_document_from_drive(&state, &owner_id, &link.resource_id)",
        "content is loaded from the link owner's namespace",
    );

    let gates = read(SHARED_GATES);
    let role_gate = between(
        &gates,
        "fn role_allows_source(role: &str) -> bool {",
        "fn body_for_link<'a>(",
        "role gate",
    );
    require_text(&role_gate, "matches!(", "role gate is an explicit allow-list");
    require_text(
        &role_gate,
        "\"commenter\" | \"editor\" | \"owner\"",
        "only source-capable roles are allowed",
    );
    require_text(
        &role_gate,
        "\"viewer\"",
        "viewer must be in the source allow-list",
    );

    let body_fn = between(
        &gates,
        "fn body_for_link<'a>(",
        "/// Unknown, expired, revoked",
        "body_for_link",
    );
    require_text(&body_fn, "is_valid_token(token)", "body gate rechecks the token shape");
    require_text(
        &body_fn,
        "!link_is_expired(expires_at, now)",
        "body gate rechecks expiry",
    );
    require_text(
        &body_fn,
        "&& role_allows_source(role)",
        "body gate calls the role allow-list",
    );
    require_text(
        &body_fn,
        "if allowed { source } else { \"\" }",
        "role denial yields an empty body",
    );

    let link_src = read(SHARED_LINK);
    let handler = between(
        &link_src,
        "pub async fn handle_shared_document(",
        "async fn load_link(",
        "shared document handler",
    );
    let decision = find_index(&handler, "let content = body_for_link(", "body decision");
    let response = find_index(&handler, "Ok(Json(SharedDocument {", "response");
    assert!(
        decision < response,
        "source decision must precede the response"
    );
    let call = slice_between(&handler, decision, response, "gated body call");
    for arg in [
        "&token,",
        "&link.role,",
        "link.expires_at,",
        "chrono::Utc::now(),",
        "&document.content,",
    ] {
        require_text(
            &call,
            arg,
            &format!("body_for_link must receive <{arg}>"),
        );
    }
    require_text(
        &call,
        ".to_string()",
        "gated body is materialized for the DTO",
    );
    let after_response = slice_between(&handler, response, handler.len(), "handler response");
    require_text(&after_response, "content,", "DTO content comes from the gated local");
    assert!(
        !handler.contains("content: document.content,"),
        "full body must not be echoed directly"
    );

    let tests = slice_from(&link_src, "#[cfg(test)]", "shared_link tests");
    require_text(
        &tests,
        "fn download_disabled_viewer_link_releases_no_source()",
        "download-disabled viewer source-denial unit test must exist",
    );
    require_text(
        &tests,
        "fn owner_and_higher_role_links_still_release_the_source()",
        "source-capable role unit test must exist",
    );
    require_text(
        &tests,
        "assert_eq!(body_for_link(&token, role, None, None, now, SOURCE), \"\");",
        "viewer roles must be asserted to yield no body",
    );
    require_text(
        &tests,
        "assert_eq!(body_for_link(&token, role, None, None, now, SOURCE), SOURCE);",
        "source-capable roles must be asserted to keep the body",
    );
}

#[test]
fn export_denial_is_role_decision_before_any_document_load() {
    let formats = ["pdf", "docx", "odt", "md", "html", "txt"];
    let src = read(EXPORT_HANDLERS);
    for fmt in formats {
        let needle = format!("pub async fn handle_export_{fmt}(");
        require_text(
            &src,
            &needle,
            &format!("export handler {fmt} is shipped"),
        );
    }
    assert!(
        count_matches(&src, "user: DocUser,") >= formats.len(),
        "non-vacuity: every export handler takes the DocUser extractor"
    );
    require_text(&src, "fn load_export_document(", "export loader is shipped");
    require_text(&src, "export_decision(", "role gate is shipped");
    require_text(
        &src,
        "record_export_access_with_ip(",
        "IP-aware audit is preserved",
    );
    require_text(
        &src,
        "\"error\": \"Document not found\"",
        "namespace miss fallback is retained",
    );

    let loader = between(
        &src,
        "fn load_export_document(",
        "pub async fn handle_export_md(",
        "export loader body",
    );
    let gate = find_index(&loader, "export_decision(", "export decision call");
    let load = find_index(&loader, "load_document_from_drive(", "document load");
    assert!(
        gate < load,
        "role gate must precede document load"
    );
}

#[test]
fn docs_access_audit_event_row_and_dto_carry_caller_ip() {
    contains(
        ACCESS_AUDIT,
        "pub struct AccessAuditEvent {",
        "Docs access audit event is shipped",
    );
    contains(
        ACCESS_AUDIT,
        "pub struct AccessAuditRow {",
        "Docs audit row is shipped",
    );
    contains(
        ACCESS_AUDIT,
        "pub struct AccessAuditItem {",
        "Docs audit read DTO is shipped",
    );

    let audit = read(ACCESS_AUDIT);
    let ip_fields = count_matches(&audit, "pub ip: Option<String>,");
    assert!(
        ip_fields >= 3,
        "event, row and read DTO must all carry ip :: found {ip_fields}"
    );

    let event = between(
        &audit,
        "pub struct AccessAuditEvent {",
        "impl AccessAuditEvent {",
        "audit event",
    );
    require_text(
        &event,
        "pub ip: Option<String>,",
        "event carries the optional client address",
    );
    require_text(
        &audit,
        "pub fn with_ip(mut self, ip: Option<&str>) -> Self {",
        "with_ip attach point is shipped",
    );
    require_text(
        &audit,
        "self.ip = ip.map(|addr| addr.to_string());",
        "with_ip keeps the caller's address",
    );

    let row = between(
        &audit,
        "pub struct AccessAuditRow {",
        "/// Serialized audit item",
        "audit row",
    );
    assert!(
        row.contains("#[diesel(sql_type = Nullable<Text>)]")
            && row.contains("pub ip: Option<String>,"),
        "row maps the nullable ip column"
    );
    require_text(&audit, "ip: row.ip,", "row-to-DTO conversion forwards ip");

    let insert = between(
        &audit,
        "const INSERT_WITH_IP: &str",
        "const INSERT_WITHOUT_IP: &str",
        "IP-aware SQL",
    );
    require_text(
        &insert,
        "actor_name, action, payload, ip)",
        "IP-aware INSERT writes the ip column",
    );
    require_text(
        &insert,
        "VALUES ($1, $2, $3, $4, $5, $6, $7)",
        "IP-aware INSERT binds seven values",
    );
    let append = between(
        &audit,
        "fn append(conn: &mut PgConnection",
        "fn record(state: &DocState",
        "audit append",
    );
    assert!(
        append.contains("diesel::sql_query(INSERT_WITH_IP)")
            && append.contains(".bind::<Nullable<Text>, _>(event.ip.as_deref())"),
        "append binds the event IP into the IP-aware INSERT"
    );
    require_text(
        &append,
        "diesel::sql_query(INSERT_WITHOUT_IP)",
        "append keeps the no-IP fallback for older deployments",
    );

    require_text(
        &audit,
        "pub fn record_shared_view_with_ip(",
        "IP-aware shared-view recorder is shipped",
    );
    require_text(
        &audit,
        "pub fn record_export_access_with_ip(",
        "IP-aware export recorder is shipped",
    );
    require_text(
        &audit,
        "record_shared_view_with_ip(state, resource_id, None);",
        "no-IP shared-view wrapper stays additive",
    );
    require_text(
        &audit,
        "record_export_access_with_ip(state, user, resource_id, format, None);",
        "no-IP export wrapper stays additive",
    );

    let tests = slice_from(&audit, "#[cfg(test)]", "access audit tests");
    for name in [
        "fn event_with_ip_carries_the_callers_address()",
        "fn event_without_ip_stays_none()",
        "fn row_and_dto_round_trip_a_present_ip()",
        "fn row_and_dto_round_trip_an_absent_ip()",
    ] {
        require_text(&tests, name, &format!("IP unit test must exist <{name}>"));
    }
    require_text(
        &tests,
        "json.get(\"ip\").and_then(|v| v.as_str())",
        "read DTO must serialize ip for the activity reader",
    );
}

#[test]
fn acl_denied_primitive_ships_but_anonymous_path_is_bypassed() {
    contains(AST_HANDLER, "fn acl_denied(", "typed ACL refusal is shipped");
    contains(
        AST_HANDLER,
        "\"code\": \"docs_acl_denied\"",
        "machine-readable denial code is shipped",
    );
    contains(
        AST_HANDLER,
        "StatusCode::FORBIDDEN",
        "ACL denial maps to 403 in ast.rs",
    );
    contains(AST_HANDLER, "decide(", "policy decision is invoked by ast.rs");
    contains(
        ACCESS_CONTROL,
        "pub use decision::decide;",
        "decision primitive is re-exported",
    );

    let shared = read(SHARED_LINK);
    for token in [
        "decide(",
        "acl_denied",
        "docs_acl_denied",
        "FORBIDDEN",
        "Action::",
        "Principal",
        "principal",
        "AuditLog::record",
    ] {
        assert!(
            !shared.contains(token),
            "ACL decision on the anonymous capability path must still be absent: found <{token}>"
        );
    }
}
