//! Contract tests for the connector create route (#3201).
//!
//! `POST /api/integrations/connectors` has no `:id` segment, so create must
//! take the id in the body (or let the server generate one). These cases pin
//! that body shape and the id resolution without a database or a server.

use super::*;

fn body(id: Option<Uuid>) -> serde_json::Value {
    let mut value = serde_json::json!({
        "name": "Warehouse",
        "connector_type": "postgres",
        "description": "nightly",
        "auth_config": {"host": "db"},
        "endpoints": [],
        "schedule": "0 * * * *",
    });
    if let Some(id) = id {
        value["id"] = serde_json::json!(id);
    }
    value
}

#[test]
fn a_create_body_parses_with_an_id_and_no_path_segment() {
    let id = Uuid::new_v4();
    let parsed: CreateConnectorBody =
        serde_json::from_value(body(Some(id))).expect("create body must parse");

    assert_eq!(parsed.id, Some(id));
    assert_eq!(parsed.connector.name, "Warehouse");
    assert_eq!(parsed.connector.connector_type, "postgres");
    assert_eq!(parsed.connector.schedule.as_deref(), Some("0 * * * *"));
    assert_eq!(
        parsed.connector.auth_config,
        Some(serde_json::json!({"host": "db"}))
    );
}

#[test]
fn a_create_body_without_an_id_still_parses() {
    let parsed: CreateConnectorBody =
        serde_json::from_value(body(None)).expect("create body must parse");

    assert!(parsed.id.is_none());
    assert_eq!(parsed.connector.name, "Warehouse");
}

#[test]
fn the_create_id_is_the_callers_otherwise_fresh() {
    let requested = Uuid::new_v4();
    assert_eq!(create_connector_id(Some(requested)), requested);

    let first = create_connector_id(None);
    let second = create_connector_id(None);
    assert!(!first.is_nil());
    assert_ne!(first, second);
}


#[test]
fn connector_list_projects_records_synced_as_bigint() {
    // PostgreSQL types the bare literal `0` as INT4, while ConnectorDbRow
    // reads `records_synced` as BIGINT. Without the cast Diesel failed to
    // decode every row, turning GET /api/integrations/connectors into a 500.
    let source = include_str!("integrations_handlers.rs");
    assert_eq!(source.matches("CAST(0 AS BIGINT) as records_synced").count(), 2);
    assert!(!source.contains("0 as records_synced"));
}
