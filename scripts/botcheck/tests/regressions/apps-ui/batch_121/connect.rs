//! Port of `webtest-sheet-connect/10_connect.js` (30 JS tests).

use super::connect_core_model::{
    default_parameters, empty_state, normalize, one_of, save_to_store, sheet_id, state_from_store,
    storage_key, text, CONNECTOR_TYPES, FREQUENCIES, STEP_TYPES,
};
use super::connect_feed_model::{
    active_connector, apply_parameters, definition, host_of, mock_export, next_refresh,
    no_credential_scan, param_value, refresh_now, sample_feed, sanitize_config, stamp,
};
use super::connect_harness::module_source;
use super::support::require_text;
use serde_json::{json, Value};
use std::collections::HashMap;

pub(super) fn connector(id: &str, kind: &str) -> Value {
    json!({
        "id": id, "name": format!("Feed {id}"), "type": kind,
        "config": {"url": "https://data.example.com/feed"},
        "createdAt": "2026-01-01T00:00:00.000Z"
    })
}

fn target_with_connector() -> Value {
    let mut target = empty_state();
    target["connectors"] = json!([connector("c1", "csv")]);
    target["activeConnectorId"] = json!("c1");
    target
}

#[test]
fn core_exports_vocabularies_and_empty_state() {
    assert_eq!(
        CONNECTOR_TYPES,
        ["csv", "rest", "postgres", "mysql", "drive", "gsheet"].as_slice()
    );
    assert_eq!(
        STEP_TYPES,
        ["select", "filter", "rename", "type", "unpivot", "group"].as_slice()
    );
    assert_eq!(FREQUENCIES, ["daily", "weekly", "monthly"].as_slice());
    let core = module_source("66_connect_core.js");
    require_text(&core, r#"var CONNECTOR_TYPES = ["csv", "rest", "postgres", "mysql", "drive", "gsheet"];"#, "connector vocab");
    require_text(&core, r#"var STEP_TYPES = ["select", "filter", "rename", "type", "unpivot", "group"];"#, "step vocab");
    require_text(&core, r#"var FREQUENCIES = ["daily", "weekly", "monthly"];"#, "frequency vocab");

    let a = empty_state();
    let b = empty_state();
    assert_eq!(a, b);
    assert_eq!(a["version"], json!(1));
    assert_eq!(a["localOnly"], json!(true));
    assert_eq!(a["allowlist"][0], json!("data.example.com"));
    assert_eq!(a["schedule"]["enabled"], json!(true));
    assert_eq!(a["schedule"]["frequency"], json!("daily"));
    assert_eq!(a["schedule"]["hour"], json!(6));
    assert_eq!(a["schedule"]["timezone"], json!("UTC"));
    assert_eq!(a["schedule"]["lastStatus"], json!("never"));
    assert_eq!(a["schedule"]["lastRefreshAt"], Value::Null);
    assert_eq!(a["snapshot"], Value::Null);
    assert_eq!(a["offline"], json!(false));
}

#[test]
fn core_default_parameters_and_clamps() {
    let p = default_parameters();
    let items = p.as_array().cloned().unwrap_or_default();
    assert_eq!(items.len(), 3);
    let keys: Vec<String> = items
        .iter()
        .map(|item| item["key"].as_str().unwrap_or("").to_string())
        .collect();
    assert_eq!(keys, vec!["dateFrom", "dateTo", "region"]);
    assert_eq!(items[0]["defaultValue"], json!("2026-03-01"));
    assert_eq!(items[1]["defaultValue"], json!("2026-03-31"));
    assert_eq!(items[2]["defaultValue"], json!(""));
    assert_eq!(p, default_parameters());

    assert_eq!(one_of("daily", &["daily", "weekly"], "monthly"), "daily");
    assert_eq!(one_of("bad", &["daily", "weekly"], "monthly"), "monthly");
    assert_eq!(text(&Value::Null, 200), "");
    assert_eq!(text(&json!("abcdef"), 3), "abc");
    assert_eq!(text(&json!(12345), 200), "12345");

    assert_eq!(normalize(&Value::Null), empty_state());
    assert_eq!(normalize(&json!("bad")), empty_state());
}

#[test]
fn core_normalize_clamps_arrays_allowlist_schedule_parameters() {
    let mut raw = empty_state();
    let connectors: Vec<Value> = (0..50)
        .map(|i| json!({"id": format!("c{i}"), "type": "rest"}))
        .chain(std::iter::once(Value::Null))
        .collect();
    raw["connectors"] = Value::Array(connectors);
    let steps: Vec<Value> = (0..70)
        .map(|i| json!({"id": format!("s{i}"), "type": "filter"}))
        .collect();
    raw["steps"] = Value::Array(steps);
    raw["allowlist"] = json!(["DATA.EXAMPLE.COM", "", "OTHER.example.org"]);
    let normalized = normalize(&raw);
    assert_eq!(normalized["connectors"].as_array().map(|v| v.len()), Some(40));
    assert_eq!(normalized["steps"].as_array().map(|v| v.len()), Some(60));
    assert_eq!(normalized["allowlist"], json!(["data.example.com", "other.example.org"]));
    assert_eq!(normalized["connectors"][0]["type"], json!("rest"));
    assert_eq!(normalized["steps"][0]["enabled"], json!(true));

    let mut raw = empty_state();
    raw["schedule"] = json!({
        "frequency": "yearly", "hour": 99, "timezone": "", "enabled": true,
        "notifyOnFailure": false, "lastRefreshAt": "t1", "nextRefreshAt": "t2",
        "lastStatus": "unknown", "lastError": "boom"
    });
    let s = normalize(&raw)["schedule"].clone();
    assert_eq!(s["frequency"], json!("daily"));
    assert_eq!(s["hour"], json!(23));
    assert_eq!(s["timezone"], json!("UTC"));
    assert_eq!(s["notifyOnFailure"], json!(false));
    assert_eq!(s["lastStatus"], json!("never"));
    assert_eq!(s["lastRefreshAt"], json!("t1"));
    assert_eq!(s["lastError"], json!("boom"));
    raw["schedule"]["hour"] = json!(-4);
    assert_eq!(normalize(&raw)["schedule"]["hour"], json!(0));

    let mut raw = empty_state();
    raw["parameters"] = json!([{"key": ""}, {"key": "region", "kind": "date", "value": "x"}]);
    let normalized = normalize(&raw);
    let parameters = normalized["parameters"].as_array().cloned().unwrap_or_default();
    assert_eq!(parameters.len(), 1);
    assert_eq!(parameters[0]["key"], json!("region"));
    assert_eq!(parameters[0]["kind"], json!("date"));
    raw["parameters"] = json!([{"key": ""}]);
    assert_eq!(normalize(&raw)["parameters"], default_parameters());
}

#[test]
fn core_sheet_id_storage_save_mutate_and_corrupt_state() {
    assert_eq!(sheet_id(None, None), "current");
    assert_eq!(storage_key("current"), "gb-sheet-connect:current");
    assert_eq!(sheet_id(Some("sheet-9"), None), "sheet-9");
    assert_eq!(sheet_id(None, Some("drive-3")), "drive-3");
    assert_eq!(sheet_id(None, None), "current");

    let mut store: HashMap<String, String> = HashMap::new();
    let key = storage_key("current");
    assert_eq!(state_from_store(&store, &key), empty_state());
    let mut next = empty_state();
    next["activeConnectorId"] = json!("c7");
    assert!(save_to_store(&mut store, &key, &next));
    assert_eq!(state_from_store(&store, &key)["activeConnectorId"], json!("c7"));
    let mut current = state_from_store(&store, &key);
    let audit = current["audit"].as_array_mut();
    let returned = match audit {
        Some(items) => {
            items.push(json!({"id": "a1"}));
            items.len()
        }
        None => 0,
    };
    save_to_store(&mut store, &key, &current);
    assert_eq!(returned, 1);
    assert_eq!(state_from_store(&store, &key)["audit"].as_array().map(|v| v.len()), Some(1));
    assert_eq!(store.len(), 1);

    store.insert(key.clone(), "{not json".to_string());
    assert_eq!(state_from_store(&store, &key), empty_state());
    let core = module_source("66_connect_core.js");
    require_text(&core, "return emptyState();", "corrupt storage fallback");
}

#[test]
fn feed_host_sample_active_parameters_and_sanitize() {
    let feed = module_source("66a_connect_feed.js");
    require_text(&feed, "function hostOf(url)", "host helper");
    require_text(&feed, "vault://", "vault credential check");

    assert_eq!(host_of(&json!("https://data.example.com/feed")), "data.example.com");
    assert_eq!(host_of(&json!("HTTPS://user:pw@Data.Example.COM:8443/a/b")), "data.example.com");
    assert_eq!(host_of(&json!("data.example.com:9000/path")), "data.example.com");
    assert_eq!(host_of(&json!("")), "");
    assert_eq!(host_of(&Value::Null), "");

    let table = sample_feed(Some(&connector("c1", "csv")));
    assert_eq!(table["columns"], json!(["date", "region", "amount", "category"]));
    let rows = table["rows"].as_array().cloned().unwrap_or_default();
    let lineage = table["lineage"].as_array().cloned().unwrap_or_default();
    assert_eq!(rows.len(), 6);
    assert_eq!(lineage.len(), rows.len());
    for (index, row) in rows.iter().enumerate() {
        let row_cells = row.as_array().cloned().unwrap_or_default();
        let line_cells = lineage[index].as_array().cloned().unwrap_or_default();
        assert_eq!(row_cells.len(), 4);
        assert_eq!(line_cells.len(), 4);
        for (cell, column) in line_cells.iter().zip(["date", "region", "amount", "category"]) {
            assert_eq!(cell["stepId"], json!("source"));
            assert_eq!(cell["stepType"], json!("source"));
            assert_eq!(cell["sourceField"], json!(column));
        }
    }
    assert_eq!(table["sourceLabel"], json!("Feed c1"));
    assert_eq!(sample_feed(None)["sourceLabel"], json!("local"));

    let state = empty_state();
    assert!(active_connector(&state).is_none());
    let mut state = empty_state();
    state["connectors"] = json!([connector("c1", "csv"), connector("c2", "csv")]);
    state["activeConnectorId"] = json!("c2");
    assert_eq!(active_connector(&state).map(|c| c["id"].clone()), Some(json!("c2")));
    state["activeConnectorId"] = json!("missing");
    assert!(active_connector(&state).is_none());

    let params = json!([{"key": "region", "value": "south"}, {"key": "blank", "value": ""}]);
    assert_eq!(param_value(Some(&params), "region"), "south");
    assert_eq!(param_value(Some(&params), "missing"), "");
    assert_eq!(apply_parameters(&json!("region={param:region}"), Some(&params)), "region=south");
    assert_eq!(
        apply_parameters(&json!("x={param:blank}&y={param:missing}"), Some(&params)),
        "x={param:blank}&y={param:missing}"
    );
    assert_eq!(apply_parameters(&Value::Null, Some(&params)), "");

    let long_text: String = "x".repeat(600);
    let clean = sanitize_config(&json!({
        "url": "https://data.example.com/feed",
        "credentialRef": "vault://secret/gbo/db",
        "password": "literal-password",
        "api_key": "vault://secret/gbo/api",
        "long": long_text
    }));
    assert_eq!(clean["url"], json!("https://data.example.com/feed"));
    assert_eq!(clean["credentialRef"], json!("vault://secret/gbo/db"));
    assert_eq!(clean["api_key"], json!("vault://secret/gbo/api"));
    assert!(clean.get("password").is_none());
    assert!(clean.get("long").is_none());
}

#[test]
fn feed_definition_mock_scan_refresh_stamp_and_unavailable() {
    let state = target_with_connector();
    let def = definition(&state);
    assert_eq!(def["version"], json!(1));
    assert_eq!(def["kind"], json!("sheet-connect-local-preview"));
    assert_eq!(def["localOnly"], json!(true));
    assert_eq!(def["connector"]["id"], json!("c1"));
    assert_eq!(def["schedule"]["frequency"], json!("daily"));
    let keys: Vec<String> = def["parameters"]
        .as_array()
        .map(|items| items.iter().map(|p| p["key"].as_str().unwrap_or("").to_string()).collect())
        .unwrap_or_default();
    assert_eq!(keys, vec!["dateFrom", "dateTo", "region"]);
    let exported = mock_export(&state);
    assert_eq!(exported["definition"]["localOnly"], json!(true));
    assert_eq!(exported["snapshot"], Value::Null);
    assert_eq!(exported["audit"].as_array().map(|v| v.len()), Some(0));

    let mut safe = target_with_connector();
    safe["connectors"][0]["config"]["credentialRef"] = json!("vault://secret/gbo/db");
    let result = no_credential_scan(&safe);
    assert_eq!(result["pass"], json!(true));
    let mut unsafe_state = target_with_connector();
    unsafe_state["connectors"][0]["config"]["password"] = json!("plaintext-secret");
    let result = no_credential_scan(&unsafe_state);
    assert_eq!(result["pass"], json!(false));
    let findings = result["findings"].as_array().cloned().unwrap_or_default();
    assert!(!findings.is_empty());
    assert!(findings[0].as_str().unwrap_or("").starts_with("workbook:"));

    let daily = json!({"hour": 6, "frequency": "daily"});
    assert_eq!(next_refresh("2026-03-10T10:30:00.000Z", &daily), Some("2026-03-11T06:00:00.000Z".to_string()));
    assert_eq!(next_refresh("2026-03-10T02:00:00.000Z", &daily), Some("2026-03-10T06:00:00.000Z".to_string()));
    assert_eq!(
        next_refresh("2026-03-10T10:00:00.000Z", &json!({"hour": 6, "frequency": "weekly"})),
        Some("2026-03-17T06:00:00.000Z".to_string())
    );
    assert_eq!(
        next_refresh("2026-03-10T10:00:00.000Z", &json!({"hour": 6, "frequency": "monthly"})),
        Some("2026-04-10T06:00:00.000Z".to_string())
    );
    assert_eq!(next_refresh("bad", &daily), None);

    let mut state = empty_state();
    assert_eq!(stamp(&state), "2026-03-01T06:00:00.000Z");
    state["audit"] = json!([{}, {}]);
    assert_eq!(stamp(&state), "2026-03-03T06:00:00.000Z");

    let result = refresh_now(&empty_state());
    assert_eq!(result["ok"], json!(false));
    assert_eq!(result["errorKey"], json!("sheet-connect-refresh-no-connector"));
    assert!(!result["errorFallback"].as_str().unwrap_or("").is_empty());

    let state = target_with_connector();
    let before = serde_json::to_string(&state).unwrap_or_default();
    let result = refresh_now(&state);
    assert_eq!(result["ok"], json!(false));
    assert_eq!(result["errorKey"], json!("sheet-connect-refresh-unavailable"));
    assert!(!result["errorFallback"].as_str().unwrap_or("").is_empty());
    assert_eq!(state["snapshot"], Value::Null);
    assert_eq!(state["audit"].as_array().map(|v| v.len()), Some(0));
    assert_eq!(state["schedule"]["lastStatus"], json!("never"));
    assert_eq!(state["schedule"]["lastRefreshAt"], Value::Null);
    assert_eq!(serde_json::to_string(&state).unwrap_or_default(), before);
}
