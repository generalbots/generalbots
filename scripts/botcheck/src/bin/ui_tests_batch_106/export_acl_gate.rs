use super::support::{
    between, count_matches, find_index, ordered, read, require_text, slice_between, slice_from,
};

const EXPORT: &str = "botserver/crates/botdocs/src/handlers_api/export.rs";
const ACL: &str = "botserver/crates/botdocs/src/handlers_api/export_acl.rs";
const FORMATS: &[&str] = &["pdf", "docx", "odt", "md", "html", "txt"];
const LOAD_CALL: &str = "let doc = load_export_document(&state, &user, &query).await?;";
const GATE_CALL: &str = "let decision = export_decision(state, user, &query.id);";

fn contains(rel: &str, needle: &str, message: &str) {
    let src = read(rel);
    assert!(
        src.contains(needle),
        "{message} <{needle}> in {rel}"
    );
}

fn render_call(fmt: &str) -> &'static str {
    match fmt {
        "pdf" => "crate::pdf::render_pdf(&doc.content, &options)",
        "docx" => "docx_bytes_with_fidelity(",
        "odt" => "html_to_odt_zip(",
        "md" => "export_active_content::sanitize_markdown(&doc.content)",
        "html" => "render_html_export(",
        _ => "strip_html(&doc.content)",
    }
}

fn handler_boundaries(src: &str) -> Vec<usize> {
    let names = [
        "pub async fn handle_export_pdf(",
        "pub async fn handle_export_docx(",
        "pub async fn handle_export_odt(",
        "async fn load_export_document(",
        "pub async fn handle_export_md(",
        "pub async fn handle_export_html(",
        "pub async fn handle_export_txt(",
    ];
    let mut positions: Vec<usize> = Vec::new();
    for name in names {
        positions.push(find_index(src, name, "top-level marker"));
    }
    for index in 1..positions.len() {
        assert!(
            positions[index] > positions[index - 1],
            "top-level marker ordering regressed at <{}>",
            names[index]
        );
    }
    positions.push(src.len());
    positions
}

#[test]
fn export_acl_gate_precedes_load_render_and_audit_for_all_formats() {
    let src = read(EXPORT);
    contains(EXPORT, "async fn load_export_document(", "shared export loader is shipped");
    contains(EXPORT, GATE_CALL, "export ACL gate call is shipped");
    contains(ACL, "pub(super) fn export_decision(", "export decision primitive is shipped");

    let load_calls = count_matches(&src, LOAD_CALL);
    assert_eq!(
        load_calls, 6,
        "all six export handlers must call the shared gated loader"
    );

    let boundaries = handler_boundaries(&src);
    for fmt in FORMATS {
        let marker = format!("pub async fn handle_export_{fmt}(");
        let start = find_index(&src, &marker, "export handler");
        let next = match boundaries.iter().copied().find(|position| *position > start) {
            Some(position) => position,
            None => {
                assert!(false, "missing next boundary for <{fmt}>");
                continue;
            }
        };
        let handler = slice_between(&src, start, next, &format!("{fmt} handler span"));
        assert!(!handler.is_empty(), "empty handler span for <{fmt}>");
        require_text(&handler, LOAD_CALL, &format!("{fmt} handler goes through the shared gate"));
        ordered(
            &handler,
            LOAD_CALL,
            render_call(fmt),
            &format!("{fmt} gate must precede rendering"),
        );
        ordered(
            &handler,
            LOAD_CALL,
            "record_export_access_with_ip(",
            &format!("{fmt} gate must precede the access audit"),
        );
    }

    let loader = between(
        &src,
        "async fn load_export_document(",
        "pub async fn handle_export_md(",
        "export loader",
    );
    require_text(&loader, GATE_CALL, "loader calls the export decision");
    require_text(&loader, "if !decision.is_allowed() {", "loader short-circuits on denial");
    ordered(
        &loader,
        GATE_CALL,
        "load_document_from_drive(state, user_id, &query.id).await",
        "gate must run before any document bytes are read",
    );
    ordered(
        &loader,
        GATE_CALL,
        "return Err(acl_denied(decision.reason()));",
        "denial must be returned from the gate, not after the load",
    );
}

#[test]
fn export_denial_is_typed_403_with_stable_reason_and_fails_closed() {
    let acl_src = read(ACL);

    contains(ACL, "pub(super) fn export_decision(", "export decision is shipped");
    contains(ACL, "fn decide_export(", "pure export decision is shipped");
    contains(
        ACL,
        "decide(&principal, Action::Export, acl, now)",
        "Export action runs through the shared ACL policy",
    );
    contains(ACL, "pub(super) fn acl_denied(", "typed denial builder is shipped");
    contains(ACL, "fn reason_code(", "stable reason mapper is shipped");

    let denial = between(
        &acl_src,
        "pub(super) fn acl_denied(",
        "#[cfg(test)]",
        "acl_denied body",
    );
    require_text(&denial, "StatusCode::FORBIDDEN", "denial maps to 403");
    require_text(
        &denial,
        "\"code\": \"docs_acl_denied\"",
        "denial carries the stable machine code",
    );
    require_text(
        &denial,
        "\"reason\": reason_code(reason)",
        "denial carries a stable reason token",
    );
    require_text(
        &denial,
        "\"error\": \"Document not found or access denied\"",
        "denial error text is generic, never the object body",
    );
    for token in [
        "doc.id",
        ".id",
        "content",
        "body",
        "grantee",
        "display_name",
        "owner",
        "email",
    ] {
        assert!(
            !denial.contains(token),
            "denial must not leak <{token}>"
        );
    }

    let reasons = between(
        &acl_src,
        "fn reason_code(",
        "/// Non-sensitive reason token for logging",
        "reason_code body",
    );
    for token in ["insufficient-role", "no-grant", "no-identity", "cross-tenant"] {
        require_text(
            &reasons,
            &format!("\"{token}\""),
            &format!("stable reason <{token}> is defined"),
        );
    }

    contains(
        ACL,
        "fn policy_role(role: &str) -> Option<Role> {",
        "role parser is shipped",
    );
    contains(
        ACL,
        "let role = policy_role(&row.role)?;",
        "unknown role aborts projection",
    );
    contains(ACL, "fn load_acl(", "ACL loader is shipped");
    contains(
        ACL,
        "docs export: permission store unavailable; denying",
        "pool failure denies",
    );
    contains(
        ACL,
        "docs export: permission lookup failed; denying",
        "lookup failure denies",
    );
    let decision_fn = between(
        &acl_src,
        "pub(super) fn export_decision(",
        "/// Stable, non-sensitive code",
        "export_decision body",
    );
    require_text(
        &decision_fn,
        "None => return Decision::deny(Reason::NoGrant)",
        "unresolved role fails closed with NoGrant",
    );
}

#[test]
fn export_acl_deterministic_tests_and_ip_threading_are_present() {
    let acl_src = read(ACL);
    let tests = slice_from(&acl_src, "#[cfg(test)]", "export_acl tests");
    assert!(!tests.is_empty(), "export_acl test module must be present");

    for name in [
        "fn editor_role_exports_and_no_grants_keeps_owner_export()",
        "fn viewer_role_gets_typed_denial_not_404()",
        "fn unresolved_role_fails_closed()",
    ] {
        require_text(&tests, name, &format!("deterministic test must exist <{name}>"));
    }

    let viewer = between(
        &tests,
        "fn viewer_role_gets_typed_denial_not_404()",
        "fn unresolved_role_fails_closed()",
        "viewer denial test",
    );
    require_text(
        &viewer,
        "Reason::InsufficientRole {",
        "viewer denial asserts the exact reason",
    );
    require_text(
        &viewer,
        "required: Role::Editor,",
        "viewer denial requires Editor",
    );
    require_text(
        &viewer,
        "actual: Role::Viewer,",
        "viewer denial records Viewer as actual",
    );
    require_text(
        &viewer,
        "assert_eq!(body.0[\"code\"], \"docs_acl_denied\");",
        "viewer denial asserts the typed code",
    );
    require_text(
        &viewer,
        "assert_eq!(body.0[\"reason\"], \"insufficient-role\");",
        "viewer denial asserts a stable reason",
    );
    require_text(
        &viewer,
        "assert!(body.0.get(\"content\").is_none());",
        "viewer denial asserts no document body",
    );
    require_text(&viewer, "StatusCode::FORBIDDEN", "viewer denial asserts 403, not 404");

    let unresolved = slice_from(
        &tests,
        "fn unresolved_role_fails_closed()",
        "unresolved role test body",
    );
    require_text(
        &unresolved,
        "assert!(project_acl(&rows, \"bob\", \"bob\", ORG).is_none());",
        "unknown role is unresolvable",
    );
    require_text(
        &unresolved,
        "Decision::deny(Reason::NoGrant)",
        "unresolved role fails closed",
    );
    require_text(
        &unresolved,
        "denial_code(decision.reason()), \"no-grant\"",
        "a foreign caller with no grant is denied",
    );

    let src = read(EXPORT);
    assert_eq!(
        count_matches(&src, "let client_ip = addr.ip().to_string();"),
        6,
        "all six success paths must thread the client IP"
    );
    assert_eq!(
        count_matches(&src, "record_export_access_with_ip("),
        6,
        "all six success paths must record IP-aware export access"
    );
    assert_eq!(
        count_matches(&src, "ConnectInfo(addr): ConnectInfo<SocketAddr>"),
        6,
        "all six handlers must receive ConnectInfo"
    );
    assert_eq!(
        count_matches(&src, "Some(client_ip.as_str())"),
        6,
        "all six audit calls must forward Some(client_ip)"
    );
}
