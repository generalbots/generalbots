use super::support::{
    absent, between, count_matches, find_index, from, ordered, read, require_file, require_text,
};

const LINK_DTO: &str = "botserver/src/main_module/routes/collab_routes/dto.rs";
const LINK_PERMISSIONS: &str = "botserver/src/main_module/routes/collab_routes/links.rs";
const SHARED_LINK: &str = "botserver/crates/botdocs/src/shared_link.rs";
const SHARED_GATES: &str = "botserver/crates/botdocs/src/shared_link_gates.rs";
const DOCS_READONLY: &str = "botui/ui/suite/docs/modules/15_readonly.js";

const LOCALES: &[&str] = &["en", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

#[test]
fn link_expiry_explicit_expires_at_is_parsed_validated_and_preferred() {
    require_file(LINK_DTO, "pub struct LinkBody {", "LinkBody is shipped");
    require_file(
        LINK_DTO,
        "pub expires_at: Option<String>,",
        "LinkBody accepts an explicit deadline",
    );
    require_file(
        LINK_PERMISSIONS,
        "pub async fn create_link(",
        "mint route is shipped",
    );

    let span = between(
        LINK_PERMISSIONS,
        "let expires_at = match req.expires_at.as_deref() {",
        "let created_at = chrono::Utc::now();",
    );

    ordered(
        &span,
        &[
            "let expires_at = match req.expires_at.as_deref() {",
            "Some(raw) => {",
            "chrono::DateTime::parse_from_rfc3339(raw)",
            "let deadline = parsed.with_timezone(&chrono::Utc);",
            "if deadline <= chrono::Utc::now() {",
            "None => req",
            ".expires_in_hours",
        ],
        "create_link expiry decision",
    );

    assert!(
        count_matches(&span, r#""error-validation-date-future""#) >= 2,
        "both an unparseable and a past deadline must be rejected :: {span}"
    );
    require_file(
        LINK_PERMISSIONS,
        ".filter(|h| *h > 0)",
        "non-positive hours are ignored",
    );
    require_file(
        LINK_PERMISSIONS,
        ".map(|h| chrono::Utc::now() + chrono::Duration::hours(h)),",
        "legacy hours still produce a deadline",
    );
    require_file(
        LINK_PERMISSIONS,
        ".bind::<Nullable<Timestamptz>, _>(expires_at)",
        "deadline is persisted into resource_links",
    );
    require_file(
        LINK_PERMISSIONS,
        "expires_at: expires_at.map(|d| d.to_rfc3339()),",
        "deadline is returned to the caller",
    );
}

#[test]
fn expired_links_return_generic_404_before_owner_and_document_load() {
    require_file(
        SHARED_GATES,
        "fn link_is_expired(",
        "pure expiry helper is shipped",
    );
    require_file(
        SHARED_GATES,
        "expires_at.is_some_and(|deadline| now >= deadline)",
        "deadline equality is already expired",
    );
    require_file(
        SHARED_LINK,
        "pub async fn handle_shared_document(",
        "redemption route is shipped",
    );
    require_file(
        SHARED_GATES,
        "fn not_found() -> (StatusCode, Json<serde_json::Value>) {",
        "generic not_found response is shipped",
    );

    let handler = between(
        SHARED_LINK,
        "pub async fn handle_shared_document(",
        "async fn load_link(",
    );
    ordered(
        &handler,
        &[
            "if link_is_expired(link.expires_at, chrono::Utc::now()) {",
            "resolve_owner(&state, &link)",
            "load_document_from_drive(&state, &owner_id, &link.resource_id)",
            "crate::office::batch_105::folder_root::access_audit::record_shared_view_with_ip(&state, &link.resource_id, ip.as_deref());",
        ],
        "redemption order",
    );
    ordered(
        &handler,
        &[
            "ConnectInfo(addr): ConnectInfo<SocketAddr>,",
            "let ip = client_ip(Some(&addr));",
            "crate::office::batch_105::folder_root::access_audit::record_shared_view_with_ip(&state, &link.resource_id, ip.as_deref());",
        ],
        "socket-derived view IP",
    );
    absent(
        &handler,
        &[
            "HeaderMap",
            "x-forwarded-for",
            "X-Forwarded-For",
            ".headers()",
            "header(",
        ],
        "request-controlled IP source in the shared-link view",
    );
    let branch_start = find_index(
        &handler,
        "if link_is_expired(link.expires_at, chrono::Utc::now()) {",
        "expiry branch start",
    );
    let branch_end = find_index(&handler, "resolve_owner(&state, &link)", "expiry branch end");
    let expiry_branch = match handler.get(branch_start..branch_end) {
        Some(part) => part,
        None => "",
    };
    require_file(
        SHARED_LINK,
        "return Err(not_found());",
        "expired link returns generic 404",
    );
    require_text(
        expiry_branch,
        "return Err(not_found());",
        "expired branch must return not_found()",
    );
    absent(
        expiry_branch,
        &["internal(", "log::", "warn!"],
        "leaky expiry error handling",
    );

    let lookup = between(
        SHARED_LINK,
        "async fn load_link(",
        "/// Owner namespace of the linked document.",
    );
    require_file(
        SHARED_LINK,
        "SELECT resource_type, resource_id, role, owner_id, expires_at",
        "expiry is selected with the link row",
    );
    require_text(
        &lookup,
        "FROM resource_links WHERE token = $1",
        "token-only lookup is shipped",
    );

    let generic = between(
        SHARED_GATES,
        "fn not_found() -> (StatusCode, Json<serde_json::Value>) {",
        "/// #2452 — the single redemption decision for link expiry.",
    );
    require_text(&generic, "StatusCode::NOT_FOUND", "generic response is a 404");
    require_text(
        &generic,
        r#"Json(serde_json::json!({ "error": "Link not found" }))"#,
        "generic response has one fixed message",
    );
    absent(
        &generic,
        &["token", "resource_id", "expires_at", "deadline", "document", "expired"],
        "existence hint in the generic 404 body",
    );
}

#[test]
fn docs_ui_sends_expiry_only_when_set_and_validates_dates() {
    require_file(
        DOCS_READONLY,
        r#"input.type = "datetime-local";"#,
        "datetime-local input is shipped",
    );
    require_file(
        DOCS_READONLY,
        r#"input.id = "gbs-docs-expiry";"#,
        "expiry input is installed in the dialog",
    );
    require_file(
        DOCS_READONLY,
        "function docsShareExpiryIso()",
        "input-to-RFC3339 conversion is shipped",
    );
    require_file(
        DOCS_READONLY,
        r#"return isFinite(when.getTime()) ? when.toISOString() : "";"#,
        "unparseable input yields no deadline",
    );
    require_file(
        DOCS_READONLY,
        r#"el.setAttribute("role", "status");"#,
        "error region role=status",
    );
    require_file(
        DOCS_READONLY,
        r#"el.setAttribute("aria-live", "polite");"#,
        "error region aria-live=polite",
    );

    let click = between(
        DOCS_READONLY,
        "function onShareClick(event) {",
        "function linkFetch(input, init) {",
    );
    ordered(
        &click,
        &[
            "if (!raw) return;",
            "var iso = docsShareExpiryIso();",
            "if (!iso) {",
            "Date.parse(iso) <= Date.now()",
            "docsShareExpiryPending = iso;",
        ],
        "onShareClick expiry validation",
    );
    require_text(&click, "event.preventDefault();", "invalid date stops the POST");
    require_text(
        &click,
        "event.stopImmediatePropagation();",
        "dialog listener cannot mint the link",
    );
    require_text(
        &click,
        r#"docsT("error-invalid-value", "The supplied value could not be parsed.")"#,
        "invalid date uses the existing parse-error key",
    );
    require_text(
        &click,
        r#"docsT("error-validation-date-future", "{ $field } must be in the future.", {"#,
        "past date uses the existing future-validation key",
    );

    let fetch = between(
        DOCS_READONLY,
        "function linkFetch(input, init) {",
        "shared.open = function (opts) {",
    );
    ordered(
        &fetch,
        &[
            "if (!isLinkPost) return originalFetch(input, init);",
            "var iso = docsShareExpiryPending;",
            r#"if (iso && typeof init.body === "string")"#,
            "if (!body.expires_at) body.expires_at = iso;",
            "if (!body.expires_in_hours) {",
            "var hours = Math.ceil((Date.parse(iso) - Date.now()) / 3600000);",
        ],
        "linkFetch expiry injection",
    );
    require_text(
        &fetch,
        r#"if (body && body.resource_type === "docs")"#,
        "only Docs links get the expiry",
    );

    for (file, key) in [
        ("errors.ftl", "error-validation-date-future"),
        ("errors.ftl", "error-invalid-value"),
        ("ui-admin.ftl", "admin-roles-expiration-optional"),
        ("ui-admin.ftl", "admin-roles-expiration-help"),
    ] {
        for loc in LOCALES {
            let catalog = read(&format!("botlib/locales/{loc}/{file}"));
            require_text(
                &catalog,
                &format!("{key} ="),
                &format!("{loc} catalog defines {key}"),
            );
        }
    }
}

#[test]
fn expiry_unit_tests_cover_past_boundary_future_and_open_ended_cases() {
    let src = read(SHARED_LINK);
    require_text(&src, "mod tests {", "unit test module is shipped");
    require_text(
        &src,
        "use super::{body_for_link, client_ip, is_valid_token, link_is_expired};",
        "expiry, role-scoped body and socket-IP helpers imported by tests",
    );

    let expired = between(
        SHARED_LINK,
        "fn expired_deadlines_are_refused_including_the_boundary() {",
        "fn future_and_open_ended_links_stay_redeemable() {",
    );
    require_text(&expired, "assert!(link_is_expired(", "past deadline expires");
    require_text(
        &expired,
        "now - chrono::Duration::seconds(1)",
        "past case is actually past",
    );
    require_text(
        &expired,
        "assert!(link_is_expired(Some(now), now));",
        "equality-at-deadline case",
    );

    let future_start = find_index(
        &src,
        "fn future_and_open_ended_links_stay_redeemable() {",
        "future/open-ended unit test",
    );
    let future = match src.get(future_start..) {
        Some(part) => part,
        None => "",
    };
    require_text(
        &src,
        "assert!(!link_is_expired(",
        "future/open-ended link stays redeemable",
    );
    require_text(
        future,
        "assert!(!link_is_expired(",
        "future case must live in the future test",
    );
    require_text(
        future,
        "Some(now + chrono::Duration::hours(1))",
        "future case uses an actual future deadline",
    );
    require_text(
        future,
        "assert!(!link_is_expired(None, now));",
        "open-ended (None) link stays redeemable",
    );

    assert!(
        count_matches(&src, "#[test]") >= 10,
        "expiry, role and socket-IP tests must all be annotated #[test]"
    );

    for marker in [
        "fn download_disabled_viewer_link_releases_no_source() {",
        "fn owner_and_higher_role_links_still_release_the_source() {",
        "fn bad_token_and_expired_link_fail_closed_without_body_bytes() {",
    ] {
        require_text(&src, marker, &format!("role-scoped body unit test {marker}"));
    }
    require_text(
        &src,
        r#"for role in ["", "guest", "admin", "reader"]"#,
        "unrecognised roles must be exercised by the source-gating test",
    );
    require_text(
        &src,
        r#"for role in ["commenter", "editor", "owner", "EDITOR"]"#,
        "source-capable roles must be exercised by the source-gating test",
    );

    for marker in [
        "fn view_ip_comes_from_the_connected_socket() {",
        "fn missing_socket_address_stays_none() {",
        "fn view_event_with_ip_stays_anonymous_and_content_free() {",
    ] {
        require_text(&src, marker, &format!("IP-aware view unit test {marker}"));
    }

    let socket_test = between(
        SHARED_LINK,
        "fn view_ip_comes_from_the_connected_socket() {",
        "fn missing_socket_address_stays_none() {",
    );
    require_text(
        &socket_test,
        "client_ip(Some(&connected_peer()))",
        "socket test derives the IP from a connected peer",
    );
    require_text(
        &socket_test,
        "assert_eq!(ip.as_deref(), Some(TEST_IP));",
        "socket test asserts the peer's documentation IP",
    );
    require_text(
        &socket_test,
        "!value.contains(':')",
        "socket test asserts the transport port is excluded",
    );

    let none_test = between(
        SHARED_LINK,
        "fn missing_socket_address_stays_none() {",
        "fn view_event_with_ip_stays_anonymous_and_content_free() {",
    );
    require_text(
        &none_test,
        "assert_eq!(client_ip(None), None);",
        "missing socket address stays None (SQL NULL, never an invented IP)",
    );

    let event_test = from(
        &src,
        "fn view_event_with_ip_stays_anonymous_and_content_free() {",
        "event IP unit test",
    );
    require_text(
        event_test,
        ".with_ip(ip.as_deref())",
        "event test attaches the socket-derived IP",
    );
    require_text(
        event_test,
        "assert_eq!(event.ip.as_deref(), Some(TEST_IP));",
        "event test asserts the IP is carried on the event",
    );
    require_text(
        event_test,
        r#"assert!(event.payload.get("token").is_none());"#,
        "event test keeps the token out of the payload",
    );
    require_text(
        event_test,
        r#"assert!(event.payload.get("content").is_none());"#,
        "event test keeps document content out of the payload",
    );
}
