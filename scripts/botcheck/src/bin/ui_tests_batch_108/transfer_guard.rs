use super::support::{count_matches, ordered, read, require_text, span};

const TRANSFER: &str = "botserver/src/main_module/routes/collab_routes/transfer.rs";
const SHARED_LINK: &str = "botserver/crates/botdocs/src/shared_link.rs";
const SHARED_GATES: &str = "botserver/crates/botdocs/src/shared_link_gates.rs";
const DTO_TESTS: &str = "botserver/src/main_module/routes/collab_routes/dto/dto_tests.rs";
#[test]
fn transfer_ownership_validates_authorizes_and_sanitizes_shared_link_guards_remain() {
    let src = read(TRANSFER);
    let shared = read(SHARED_LINK);
    let gates = read(SHARED_GATES);

    assert!(
        src.chars().count() > 10000,
        "transfer source must be non-trivial"
    );
    assert!(
        shared.chars().count() > 12000,
        "shared-link source must be non-trivial"
    );
    require_text(
        &src,
        "//! #2452 — deterministic ownership transfer for collaboration resources.",
        "transfer module names the shipped slice",
    );
    require_text(&src, "pub async fn transfer_ownership(", "transfer handler ships");
    require_text(
        &src,
        "const MAX_TARGET_LEN: usize = 254;",
        "target length is bounded",
    );
    require_text(
        &src,
        "use botsecurity_core::validation::{validate_email, validate_uuid};",
        "shared validators are imported",
    );

    let handler = span(
        &src,
        "pub async fn transfer_ownership(",
        "#[cfg(test)]\nmod tests {",
        "transfer handler",
    );
    require_text(
        handler,
        "sanitize_resource(&req.resource_type, &req.resource_id)",
        "resource shape is validated",
    );
    require_text(
        handler,
        "normalize_target_key(&req.new_owner_id)",
        "target key is normalized",
    );
    require_text(
        handler,
        "owner_or_admin(&mut conn, &user, &req.resource_type, &req.resource_id)",
        "unchanged owner-or-admin rule is enforced",
    );
    require_text(
        handler,
        "find_user(&mut conn, &key)",
        "target resolves in the local users table",
    );
    require_text(
        handler,
        "caller_identity(&user)",
        "caller comes from verified claims",
    );
    require_text(
        handler,
        "authorize_transfer(true, &caller, &target)",
        "pure authorization core is applied",
    );
    require_text(
        handler,
        "conn.transaction::<(), diesel::result::Error, _>(",
        "ACL swap is atomic",
    );
    require_text(
        handler,
        "DELETE FROM resource_permissions",
        "old owner grant is removed",
    );
    require_text(
        handler,
        "INSERT INTO resource_permissions",
        "new owner grant is written",
    );
    require_text(handler, "record_activity(", "transfer is audited");
    require_text(handler, "\"transfer\"", "transfer activity verb ships");
    ordered(
        handler,
        "sanitize_resource(&req.resource_type, &req.resource_id)",
        "normalize_target_key(&req.new_owner_id)",
        "resource is validated before the target",
    );
    ordered(
        handler,
        "owner_or_admin(&mut conn, &user, &req.resource_type, &req.resource_id)",
        "find_user(&mut conn, &key)",
        "authorization precedes target disclosure",
    );
    ordered(
        handler,
        "authorize_transfer(true, &caller, &target)",
        "record_activity(",
        "the transfer is audited only after authorization",
    );

    let normalize = span(
        &src,
        "pub(crate) fn normalize_target_key(",
        "/// Build the caller identity",
        "normalize_target_key",
    );
    require_text(
        normalize,
        "value.len() > MAX_TARGET_LEN",
        "overlong targets fail closed",
    );
    require_text(
        normalize,
        "validate_uuid(value).is_ok()",
        "uuid targets use the shared validator",
    );
    require_text(
        normalize,
        "validate_email(value).is_ok()",
        "email targets use the shared validator",
    );
    require_text(
        normalize,
        "Err(TransferRejection::InvalidTarget)",
        "invalid targets are typed rejections",
    );

    let authorize = span(
        &src,
        "pub(crate) fn authorize_transfer(",
        "/// Resolve the normalized key",
        "authorize_transfer",
    );
    require_text(authorize, "if !privileged {", "privilege is required");
    require_text(
        authorize,
        "Err(TransferRejection::NotAllowed)",
        "non-owner is denied",
    );
    require_text(
        authorize,
        "is_self_transfer(caller, target)",
        "self-transfer is checked",
    );
    require_text(
        authorize,
        "Err(TransferRejection::SelfTransfer)",
        "self-transfer is denied",
    );
    ordered(
        authorize,
        "if !privileged {",
        "is_self_transfer(caller, target)",
        "privilege is checked before self-transfer",
    );

    let rejection = span(
        &src,
        "fn rejection(",
        "/// `POST /api/collab/permissions/transfer`",
        "rejection helper",
    );
    require_text(
        rejection,
        "log_and_sanitize_str(",
        "server-side cause is sanitized",
    );
    require_text(
        rejection,
        "\"collab_routes::transfer_ownership\"",
        "sanitizer is scoped to this handler",
    );
    require_text(
        rejection,
        "warn!(\"collab transfer rejected",
        "rejection is logged server-side",
    );
    require_text(
        rejection,
        "\"error-collab-invalid-new-owner\"",
        "client sees a generic localized body",
    );
    ordered(
        rejection,
        "log_and_sanitize_str(",
        "\"error-collab-invalid-new-owner\"",
        "sanitize before returning the generic body",
    );

    assert!(
        count_matches(&src, "#[test]") >= 6,
        "non-vacuity: transfer tests must ship at least 6 cases"
    );
    require_text(
        &src,
        "fn malformed_and_injection_targets_fail_closed()",
        "injection-target test ships",
    );
    require_text(
        &src,
        "fn authorization_never_accepts_a_non_owner_or_a_self_transfer()",
        "authorization test ships",
    );
    require_text(
        &src,
        "x'; DROP TABLE users; --",
        "SQL-injection target is exercised",
    );

    require_text(&shared, "pub struct SharedDocument {", "shared document response ships");
    require_text(&shared, "pub read_only: bool,", "read-only marker ships");
    require_text(&shared, "read_only: true,", "every shared view is read-only");
    require_text(
        &gates,
        "fn role_allows_source(role: &str) -> bool {",
        "role gate ships",
    );
    require_text(
        &gates,
        "\"viewer\" | \"commenter\" | \"editor\" | \"owner\"",
        "every role that carries read is source-capable since #3011",
    );
    require_text(
        &gates,
        "fn link_is_expired(",
        "expiry gate ships as a pure helper",
    );
    require_text(
        &gates,
        "fn client_ip(addr: Option<&SocketAddr>)",
        "audit IP comes from the socket",
    );
    let body = span(
        &gates,
        "fn body_for_link<'a>(",
        "/// Unknown, expired, revoked",
        "body_for_link",
    );
    require_text(body, "is_valid_token(token)", "bad tokens fail closed");
    require_text(body, "!link_is_expired(expires_at, now)", "expired links fail closed");
    require_text(
        body,
        "allow_download.unwrap_or(true)",
        "disabled downloads fail closed",
    );
    require_text(body, "role_allows_source(role)", "role capability is enforced");
    require_text(
        body,
        "if allowed { source } else { \"\" }",
        "denied links return an empty body",
    );
    ordered(
        body,
        "allow_download.unwrap_or(true)",
        "role_allows_source(role)",
        "both download policy and role feed the body decision",
    );
    require_text(
        &shared,
        "ConnectInfo(addr): ConnectInfo<SocketAddr>",
        "connect info is extracted",
    );
    require_text(
        &shared,
        "let content = body_for_link(",
        "handler uses the gated body",
    );
    require_text(
        &shared,
        "record_shared_view_with_ip(",
        "the view is audited with a socket IP",
    );
    assert!(
        count_matches(&shared, "#[test]") >= 10,
        "non-vacuity: shared-link tests must ship at least 10 cases"
    );
    require_text(
        &shared,
        "fn download_disabled_viewer_link_releases_no_source()",
        "the viewer source-denial case ships under the download policy",
    );
    require_text(
        &shared,
        "fn download_disabled_commenter_link_releases_no_source()",
        "download-disabled test ships",
    );
}

#[test]
fn dto_tests_cover_download_policy_roles_grantee_types_and_resources() {
    let src = read(DTO_TESTS);

    assert!(
        src.chars().count() > 3000,
        "DTO test source must be non-trivial"
    );
    require_text(
        &src,
        "//! #2452 — deterministic request-DTO tests for the collab routes.",
        "DTO tests name the shipped slice",
    );
    require_text(
        &src,
        "mod dto_tests;",
        "the module path Rust loads is documented",
    );
    require_text(
        &src,
        "use super::{LinkBody, sanitize_resource, valid_editable_role, valid_grantee_type};",
        "the real DTO helpers are imported",
    );

    assert!(
        count_matches(&src, "#[test]") >= 5,
        "non-vacuity: at least five DTO tests must ship"
    );
    let names = [
        "fn link_body_without_a_download_policy_keeps_legacy_behaviour()",
        "fn link_body_with_downloads_disabled_is_recorded_explicitly()",
        "fn link_expiry_fields_are_independently_optional()",
        "fn only_editable_roles_pass_the_dto_gate()",
        "fn grantee_types_are_limited_to_user_group_and_domain()",
        "fn resource_validation_accepts_known_shapes_and_refuses_malformed_types()",
    ];
    for name in names {
        require_text(&src, name, &format!("DTO test must ship: {name}"));
    }

    let legacy = span(
        &src,
        names[0],
        "#[test]\nfn link_body_with_downloads_disabled_is_recorded_explicitly()",
        "legacy download policy test",
    );
    require_text(
        legacy,
        "assert_eq!(body.allow_download, None);",
        "absent policy is None",
    );
    require_text(
        legacy,
        "assert!(body.downloads_allowed());",
        "absent policy keeps legacy behavior",
    );

    let disabled = span(
        &src,
        names[1],
        "#[test]\nfn link_expiry_fields_are_independently_optional()",
        "disable downloads test",
    );
    require_text(disabled, "\"allow_download\": false", "explicit disable is parsed");
    require_text(
        disabled,
        "assert_eq!(disabled.allow_download, Some(false));",
        "disable is recorded",
    );
    require_text(
        disabled,
        "assert!(!disabled.downloads_allowed());",
        "disable is enforced",
    );
    require_text(disabled, "\"allow_download\": true", "explicit enable is parsed");
    require_text(
        disabled,
        "assert_eq!(enabled.allow_download, Some(true));",
        "enable is recorded",
    );
    require_text(
        disabled,
        "assert!(enabled.downloads_allowed());",
        "enable is enforced",
    );

    let roles = span(
        &src,
        names[3],
        "#[test]\nfn grantee_types_are_limited_to_user_group_and_domain()",
        "editable roles test",
    );
    require_text(
        roles,
        "[\"viewer\", \"commenter\", \"editor\"]",
        "editable roles are enumerated",
    );
    require_text(
        roles,
        "assert!(valid_editable_role(role));",
        "editable roles pass the gate",
    );
    require_text(
        roles,
        "[\"\", \"owner\", \"admin\", \"VIEWER\", \"viewer; drop\"]",
        "unsafe roles are enumerated",
    );
    require_text(
        roles,
        "assert!(!valid_editable_role(role));",
        "unsafe roles fail the gate",
    );

    let domains = span(
        &src,
        names[4],
        "#[test]\nfn resource_validation_accepts_known_shapes_and_refuses_malformed_types()",
        "grantee types test",
    );
    require_text(
        domains,
        "[\"user\", \"group\", \"domain\"]",
        "allowed grantee types are enumerated",
    );
    require_text(
        domains,
        "assert!(valid_grantee_type(value));",
        "allowed grantee types pass",
    );
    require_text(
        domains,
        "[\"\", \"users\", \"email\", \"user;DROP\", \"Owner\"]",
        "malformed grantee types are enumerated",
    );
    require_text(
        domains,
        "assert!(!valid_grantee_type(value));",
        "malformed grantee types fail",
    );
    ordered(
        domains,
        "[\"user\", \"group\", \"domain\"]",
        "assert!(valid_grantee_type(value));",
        "the domain gate must use the enumerated allow-list",
    );
}
