use super::support::{
    between, count_matches, find_index, ordered, read, require_text, slice_between, slice_from,
};

const MIGRATION: &str = "botserver/migrations/6.9.5-collab-activity-ip/up.sql";
const DTO: &str = "botserver/src/main_module/routes/collab_routes/dto.rs";
const ACTIVITY: &str =
    "botserver/src/main_module/routes/collab_routes/engagement/activity.rs";
const HELPERS: &str = "botserver/src/main_module/routes/collab_routes/helpers.rs";
const EXPORT: &str = "botserver/crates/botdocs/src/handlers_api/export.rs";
const FORMATS: &[&str] = &["pdf", "docx", "odt", "md", "html", "txt"];

fn contains(rel: &str, needle: &str, message: &str) {
    let src = read(rel);
    assert!(
        src.contains(needle),
        "{message} <{needle}> in {rel}"
    );
}

#[test]
fn nullable_collab_activity_ip_migration_and_dto_fields_ship() {
    let mig = read(MIGRATION);
    let dto = read(DTO);

    contains(MIGRATION, "ALTER TABLE collab_activity", "activity table migration is shipped");
    require_text(&mig, "ADD COLUMN IF NOT EXISTS ip VARCHAR(64);", "nullable ip column is added");
    assert!(
        !mig.contains("NOT NULL"),
        "collab_activity.ip must be nullable (no NOT NULL in the migration)"
    );
    require_text(&mig, "deliberately nullable", "nullable intent is documented");

    let item = between(
        &dto,
        "pub struct ActivityItem {",
        "pub(crate) struct ActivityRow {",
        "ActivityItem",
    );
    require_text(
        &item,
        "pub ip: Option<String>,",
        "ActivityItem exposes ip as Option<String>",
    );
    require_text(
        &item,
        "serializes as JSON `null`",
        "older rows without ip remain readable",
    );

    let row = between(
        &dto,
        "pub(crate) struct ActivityRow {",
        "Version history types",
        "ActivityRow",
    );
    require_text(
        &row,
        "pub(crate) ip: Option<String>,",
        "ActivityRow exposes ip as Option<String>",
    );
    require_text(
        &row,
        "#[diesel(sql_type = Nullable<Text>)]",
        "ip column is bound Nullable<Text>",
    );
    ordered(
        &row,
        "#[diesel(sql_type = Nullable<Text>)]",
        "pub(crate) ip: Option<String>,",
        "Nullable<Text> must annotate the ip field",
    );
}

#[test]
fn live_activity_select_maps_ip_and_ip_aware_insert_keeps_legacy_fallback() {
    let act = read(ACTIVITY);
    let helpers = read(HELPERS);

    contains(ACTIVITY, "pub async fn list_activity(", "live activity list handler is shipped");
    contains(
        HELPERS,
        "pub(crate) fn record_activity_with_ip(",
        "IP-aware shared writer is shipped",
    );
    contains(
        HELPERS,
        "pub(crate) fn record_activity(",
        "legacy writer wrapper is shipped",
    );

    require_text(
        &act,
        "SELECT id::text, actor_id, actor_name, action, payload, ip, created_at",
        "/api/activity SELECT includes ip",
    );
    require_text(&act, "ip: r.ip,", "row ip is mapped into the ActivityItem");
    ordered(
        &act,
        "SELECT id::text, actor_id, actor_name, action, payload, ip, created_at",
        "ip: r.ip,",
        "SELECT must precede the item mapping",
    );

    require_text(
        &act,
        "use axum::extract::ConnectInfo;",
        "ConnectInfo extractor is imported",
    );
    require_text(
        &act,
        "ConnectInfo(addr): ConnectInfo<SocketAddr>,",
        "activity write receives ConnectInfo",
    );
    require_text(
        &act,
        "let client_ip = addr.ip().to_string();",
        "server resolves the peer IP",
    );
    require_text(
        &act,
        "record_activity_with_ip(",
        "write uses the IP-aware shared writer",
    );
    require_text(
        &act,
        "Some(client_ip.as_str()),",
        "resolved IP is forwarded, not a body value",
    );

    let with_ip = between(
        &helpers,
        "const ACTIVITY_INSERT_WITH_IP:",
        "const ACTIVITY_INSERT_WITHOUT_IP:",
        "IP-aware activity INSERT",
    );
    let without_ip = between(
        &helpers,
        "const ACTIVITY_INSERT_WITHOUT_IP:",
        "/// Append an audit-trail row",
        "legacy activity INSERT",
    );
    require_text(
        &with_ip,
        "(resource_type, resource_id, actor_id, actor_name, action, payload, ip)",
        "primary INSERT includes the ip column",
    );
    require_text(
        &with_ip,
        "VALUES ($1, $2, $3, $4, $5, $6, $7)",
        "primary INSERT binds seven values",
    );
    require_text(
        &without_ip,
        "(resource_type, resource_id, actor_id, actor_name, action, payload)",
        "legacy INSERT keeps the original six columns",
    );
    require_text(
        &without_ip,
        "VALUES ($1, $2, $3, $4, $5, $6)\";",
        "legacy INSERT binds six values",
    );

    let writer = between(
        &helpers,
        "pub(crate) fn record_activity_with_ip(",
        "/// Resolve the (resource_type",
        "record_activity_with_ip",
    );
    require_text(&writer, "ip: Option<&str>,", "writer accepts an optional IP");
    require_text(
        &writer,
        ".bind::<Nullable<Text>, _>(ip)",
        "writer binds ip as Nullable<Text>",
    );
    require_text(
        &writer,
        "diesel::sql_query(ACTIVITY_INSERT_WITH_IP)",
        "writer attempts the IP-aware INSERT",
    );
    require_text(
        &writer,
        "if let Err(e) = result {",
        "writer detects an IP-aware INSERT failure",
    );
    require_text(
        &writer,
        "let fallback = diesel::sql_query(ACTIVITY_INSERT_WITHOUT_IP)",
        "writer retries the legacy INSERT on failure",
    );
    ordered(
        &writer,
        "diesel::sql_query(ACTIVITY_INSERT_WITH_IP)",
        "diesel::sql_query(ACTIVITY_INSERT_WITHOUT_IP)",
        "legacy fallback must run only after the IP-aware INSERT",
    );
}

#[test]
fn six_export_handlers_thread_ip_and_dto_ip_serialization_tests_ship() {
    let src = read(EXPORT);
    let dto = read(DTO);

    contains(EXPORT, "extract::{ConnectInfo, Query, State}", "ConnectInfo extractor is imported");
    contains(EXPORT, "use std::net::SocketAddr;", "SocketAddr type is imported");
    contains(EXPORT, "record_export_access_with_ip(", "IP-aware export audit is used");

    assert_eq!(
        count_matches(&src, "ConnectInfo(addr): ConnectInfo<SocketAddr>"),
        6,
        "all six export handlers must receive ConnectInfo"
    );
    assert_eq!(
        count_matches(&src, "let client_ip = addr.ip().to_string();"),
        6,
        "all six export handlers must resolve the client IP"
    );
    assert_eq!(
        count_matches(&src, "crate::office::batch_105::folder_root::access_audit::record_export_access_with_ip("),
        6,
        "all six export handlers must record IP-aware access"
    );
    assert_eq!(
        count_matches(&src, "Some(client_ip.as_str())"),
        6,
        "all six audit calls must forward Some(client_ip)"
    );

    for fmt in FORMATS {
        let marker = format!("pub async fn handle_export_{fmt}(");
        let start = find_index(&src, &marker, "export handler");
        let end = match src.get(start + 1..) {
            Some(rest) => match rest.find("pub async fn handle_export_") {
                Some(offset) => start + 1 + offset,
                None => src.len(),
            },
            None => src.len(),
        };
        let handler = slice_between(&src, start, end, &format!("{fmt} handler span"));
        assert!(!handler.is_empty(), "empty handler span for <{fmt}>");
        require_text(
            &handler,
            "ConnectInfo(addr): ConnectInfo<SocketAddr>",
            &format!("{fmt} receives ConnectInfo"),
        );
        require_text(
            &handler,
            "let client_ip = addr.ip().to_string();",
            &format!("{fmt} resolves the IP"),
        );
        require_text(
            &handler,
            "crate::office::batch_105::folder_root::access_audit::record_export_access_with_ip(",
            &format!("{fmt} audits access"),
        );
        require_text(
            &handler,
            "Some(client_ip.as_str())",
            &format!("{fmt} forwards the IP"),
        );
        ordered(
            &handler,
            "let client_ip = addr.ip().to_string();",
            "record_export_access_with_ip(",
            &format!("{fmt} must resolve IP before auditing"),
        );
    }

    let tests = slice_from(&dto, "#[cfg(test)]", "dto test module");
    assert!(!tests.is_empty(), "dto test module must be present");
    require_text(
        &tests,
        "const TEST_IP: &str = \"203.0.113.7\";",
        "documentation-only test IP is defined",
    );
    require_text(
        &tests,
        "fn activity_item_serializes_a_present_ip()",
        "present-IP test exists",
    );
    require_text(
        &tests,
        "fn activity_item_serializes_an_absent_ip_as_null()",
        "absent-IP test exists",
    );
    require_text(
        &tests,
        "assert_eq!(json.get(\"ip\").and_then(|v| v.as_str()), Some(TEST_IP));",
        "present-IP test asserts the exact serialized address",
    );
    require_text(
        &tests,
        r#"assert!(json.get("ip").is_some_and(serde_json::Value::is_null));"#,
        "absent-IP test asserts JSON null, not an omitted key",
    );
}
