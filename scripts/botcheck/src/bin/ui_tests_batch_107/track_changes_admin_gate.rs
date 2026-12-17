use super::support::{
    between, count_matches, ordered, read, require_text, sequence, slice_from,
};

const TRACK: &str = "botserver/crates/botdocs/src/handlers_api/track_changes.rs";
const AUTH: &str = "botserver/src/core/bot/api_catalog/command_auth.rs";

const ACCEPT_ALL: &str = "pub async fn handle_accept_reject_all(";
const LIST_ALL: &str = "pub async fn handle_list_track_changes(";
const GATE_CALL: &str = "match AdminAccess::from_resolved(resolve_admin(&state, user.id())) {";
const LOAD_CALL: &str =
    "let mut doc = match load_document_from_drive(&state, &user_id, &req.doc_id).await {";

fn contains(rel: &str, needle: &str, label: &str) {
    let src = read(rel);
    require_text(&src, needle, &format!("{label} in {rel}"));
}

#[test]
fn track_changes_accept_all_resolves_admin_before_drive_load() {
    let src = read(TRACK);

    contains(TRACK, ACCEPT_ALL, "accept-all handler is shipped");
    contains(TRACK, GATE_CALL, "admin gate call is shipped");
    contains(TRACK, LOAD_CALL, "document loader call is shipped");
    contains(
        TRACK,
        "principal id the auth middleware derived, not a client-supplied value",
        "the id source is documented as server-derived",
    );

    let handler = between(&src, ACCEPT_ALL, LIST_ALL, "accept-all handler");

    require_text(
        &handler,
        "    user: DocUser,",
        "handler takes the authenticated DocUser",
    );
    require_text(
        &handler,
        GATE_CALL,
        "admin is resolved from the server-side DocUser id",
    );
    require_text(
        &handler,
        "let user_id = user.id().to_string();",
        "loader receives the same verified id the gate resolved",
    );
    require_text(
        &handler,
        LOAD_CALL,
        "document is loaded with the verified id",
    );
    assert_eq!(
        count_matches(&handler, "resolve_admin(&state, user.id())"),
        1,
        "exactly one admin resolution runs in the accept-all handler"
    );

    require_text(
        &handler,
        "&req.doc_id",
        "request supplies only the target document id",
    );
    require_text(
        &handler,
        "req.accept",
        "request supplies only the accept flag",
    );
    assert_eq!(
        count_matches(&handler, "req."),
        2,
        "no other request-body field is consumed by the gated handler"
    );
    for token in [
        "req.role",
        "req.user_id",
        "req.admin",
        "req.is_admin",
        "HeaderMap",
        "headers",
        "role_claim",
        "claims",
        "e.to_string()",
    ] {
        assert!(
            !handler.contains(token),
            "gated handler must not consume <{token}>"
        );
    }

    sequence(
        &handler,
        &[
            GATE_CALL,
            "AdminAccess::Allowed => {}",
            "AdminAccess::NonAdmin => {",
            "return Err(admin_denial(\"insufficient-role\"));",
            "AdminAccess::Unresolved => {",
            "return Err(admin_denial(\"no-identity\"));",
            "let user_id = user.id().to_string();",
            LOAD_CALL,
        ],
        "admin gate precedes both denials and the document load",
    );
    ordered(
        &handler,
        GATE_CALL,
        LOAD_CALL,
        "gate must run before any drive load",
    );
    ordered(
        &handler,
        "return Err(admin_denial(\"no-identity\"));",
        LOAD_CALL,
        "unresolved role must deny before any drive load",
    );
}

#[test]
fn track_changes_admin_refusal_is_typed_docs_acl_denied_403() {
    let src = read(TRACK);

    contains(TRACK, "fn admin_denial(", "typed denial builder is shipped");
    let denial = between(
        &src,
        "fn admin_denial(",
        "pub async fn handle_enable_track_changes(",
        "admin_denial",
    );

    require_text(
        &denial,
        "StatusCode::FORBIDDEN",
        "denial maps to 403",
    );
    require_text(
        &denial,
        "\"error\": \"Document not found or access denied\"",
        "denial text is generic, never the document body or a DB error",
    );
    require_text(
        &denial,
        "\"code\": \"docs_acl_denied\"",
        "denial carries the stable machine code",
    );
    require_text(
        &denial,
        "\"reason\": reason,",
        "reason is a caller-supplied stable token, not interpolated data",
    );
    assert_eq!(
        count_matches(&denial, "\"code\":"),
        1,
        "denial body has exactly one code field"
    );
    assert_eq!(
        count_matches(&denial, "\"reason\":"),
        1,
        "denial body has exactly one reason field"
    );

    for token in [
        "doc_id",
        "user_id",
        "content",
        "body",
        "owner",
        "email",
        "display_name",
        "format!",
        "log_and_sanitize",
        "e.to_string()",
    ] {
        assert!(
            !denial.contains(token),
            "denial must not leak <{token}>"
        );
    }

    let handler = between(&src, ACCEPT_ALL, LIST_ALL, "accept-all handler");
    require_text(
        &handler,
        "AdminAccess::NonAdmin",
        "non-admin branch is present",
    );
    require_text(
        &handler,
        "admin_denial(\"insufficient-role\")",
        "non-admin reason is stable",
    );
    require_text(
        &handler,
        "AdminAccess::Unresolved",
        "unresolved branch is present",
    );
    require_text(
        &handler,
        "admin_denial(\"no-identity\")",
        "unresolved reason is stable",
    );
    assert_eq!(
        count_matches(&handler, "admin_denial("),
        2,
        "both failure classes use the shared typed denial builder"
    );
    ordered(
        &handler,
        "AdminAccess::NonAdmin",
        "admin_denial(\"insufficient-role\")",
        "non-admin must map to the insufficient-role denial",
    );
    ordered(
        &handler,
        "AdminAccess::Unresolved",
        "admin_denial(\"no-identity\")",
        "unresolved role must map to the no-identity denial",
    );

    contains(
        AUTH,
        "pub(super) fn authorize_admin_command(",
        "catalog admin gate is shipped",
    );
    contains(
        AUTH,
        "\"docs.track_changes.accept_all\",",
        "track-changes verb stays admin_only in the catalog",
    );
    let auth_src = read(AUTH);
    let decision = between(
        &auth_src,
        "pub(super) fn authorize_admin_command(",
        "/// True when the catalog marks the named verb admin-only.",
        "authorize_admin_command",
    );
    sequence(
        &decision,
        &[
            "if !admin_only {",
            "return Ok(());",
            "match role {",
            "Some(crate::security::user_role::ROLE_ADMIN) => Ok(()),",
            "Some(_) => Err(CommandAuthError::AdminRequired),",
            "None => Err(CommandAuthError::RoleUnresolved),",
        ],
        "catalog gate fails closed for non-admin and unresolved roles",
    );
    contains(
        AUTH,
        "\"command denied: admin role required\"",
        "fixed admin-required message",
    );
    contains(
        AUTH,
        "\"command denied: caller role could not be resolved\"",
        "fixed unresolved-role message",
    );
}

#[test]
fn track_changes_admin_gate_tests_ship_with_near_misses_and_unresolved_denial() {
    let src = read(TRACK);

    require_text(&src, "#[cfg(test)]", "test module is compiled in");
    require_text(
        &src,
        "mod admin_gate_tests {",
        "admin gate test module is shipped",
    );
    let tests = slice_from(&src, "#[cfg(test)]", "test module");
    assert!(
        !tests.is_empty(),
        "test module span must be non-empty"
    );
    assert_eq!(
        count_matches(&tests, "#[test]"),
        3,
        "exactly three deterministic tests ship"
    );

    let near = between(
        &tests,
        "fn admin_group_is_allowed_and_near_miss_is_not() {",
        "fn non_admin_gets_typed_denial() {",
        "near-miss admin test",
    );
    require_text(
        &near,
        "AdminAccess::from_resolved(Some(true))",
        "admin resolution is allowed",
    );
    require_text(
        &near,
        "AdminAccess::Allowed",
        "admin keeps the success path (not a blanket deny)",
    );
    require_text(
        &near,
        "for name in ADMIN_GROUP_NAMES {",
        "every mirrored admin name is checked",
    );
    require_text(
        &near,
        "assert!(is_admin_group_name(name), \"admin name '{name}' must match\");",
        "each canonical admin name matches",
    );
    require_text(
        &near,
        "for name in [\"notadmin\", \"admintrainee\", \"admin-readonly\", \"user\", \"\"] {",
        "near-miss admin names are enumerated",
    );
    require_text(
        &near,
        "!is_admin_group_name(name)",
        "near misses must not grant admin",
    );
    require_text(
        &near,
        "\"near-miss name '{name}' must not grant admin\"",
        "near-miss assertion is non-vacuous",
    );

    let names = between(
        &src,
        "const ADMIN_GROUP_NAMES: &[&str] = &[",
        "#[derive(Debug, Clone, Copy, PartialEq, Eq)]",
        "admin group names",
    );
    for name in [
        "\"admin\"",
        "\"administrator\"",
        "\"superadmin\"",
        "\"super_admin\"",
        "\"super-admin\"",
        "\"super\"",
    ] {
        require_text(
            &names,
            name,
            &format!("mirrored admin name <{name}> is present"),
        );
    }
    require_text(
        &names,
        "let candidate = name.trim();",
        "group names are trimmed before matching",
    );
    require_text(
        &names,
        "candidate.eq_ignore_ascii_case(admin)",
        "matching is full-string and case-insensitive",
    );

    let non_admin = between(
        &tests,
        "fn non_admin_gets_typed_denial() {",
        "fn unresolved_role_fails_closed() {",
        "non-admin test",
    );
    sequence(
        &non_admin,
        &[
            "AdminAccess::from_resolved(Some(false))",
            "AdminAccess::NonAdmin",
            "admin_denial(\"insufficient-role\")",
            "StatusCode::FORBIDDEN",
            "assert_eq!(body.0[\"code\"], \"docs_acl_denied\");",
            "assert_eq!(body.0[\"reason\"], \"insufficient-role\");",
            "assert!(body.0.get(\"doc_id\").is_none());",
        ],
        "non-admin test pins the typed 403 and absence of a document id",
    );

    let unresolved = slice_from(
        &tests,
        "fn unresolved_role_fails_closed() {",
        "unresolved-role test",
    );
    sequence(
        &unresolved,
        &[
            "AdminAccess::from_resolved(None)",
            "AdminAccess::Unresolved",
            "admin_denial(\"no-identity\")",
            "StatusCode::FORBIDDEN",
            "assert_eq!(body.0[\"code\"], \"docs_acl_denied\");",
            "assert_eq!(body.0[\"reason\"], \"no-identity\");",
        ],
        "unresolved-role test pins fail-closed denial",
    );
}
