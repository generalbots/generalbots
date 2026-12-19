//! Port of `webtest-sheet-connect/11_sheets_connect.js` (10 JS tests).

use super::connect_core_model::{empty_state, js_string, STEP_TYPES, CONNECTOR_TYPES};
use super::connect_harness::module_source;
use super::connect_ui_model::{
    activate, add_step, approve, config_of, create, move_step, new_draft, query_defaults, remove,
    remove_step, reorder, unapprove, validate_connector, Ctx, CONNECTOR_TYPES_LIST, QUERY_TYPES,
    VAULT_TYPES,
};
use super::support::require_text;
use serde_json::{json, Value};

const NOW: i64 = 1_768_478_400_000;

fn error_keys(result: &Value) -> Vec<String> {
    result["errors"]
        .as_array()
        .map(|items| items.iter().map(|e| js_string(&e["key"])).collect())
        .unwrap_or_default()
}

#[test]
fn connectors_gallery_vault_types_and_draft() {
    let values: Vec<&str> = CONNECTOR_TYPES_LIST.iter().map(|item| item.0).collect();
    assert_eq!(values.as_slice(), CONNECTOR_TYPES);
    assert_eq!(VAULT_TYPES, ["postgres", "mysql"].as_slice());
    assert_eq!(
        new_draft(None),
        json!({
            "name": "", "type": "csv", "url": "", "param": "page", "path": "",
            "sheet": "", "credentialRef": "", "host": ""
        })
    );
    assert_eq!(new_draft(Some("rest"))["type"], json!("rest"));
    let source = module_source("67_connect_connectors.js");
    require_text(&source, "var VAULT_TYPES = [\"postgres\", \"mysql\"];", "vault types");
    require_text(&source, "function validateConnector(fields, target)", "validator");
    require_text(&source, "function configOf(fields)", "config helper");
}

#[test]
fn connectors_validate_name_type_url_allowlist() {
    let mut state = empty_state();
    let empty = validate_connector(&json!({}), &state);
    assert_eq!(empty["ok"], json!(false));
    let keys = error_keys(&empty);
    assert!(keys.iter().any(|key| key == "sheet-connect-validation-name"));
    assert!(keys.iter().any(|key| key == "sheet-connect-validation-type"));

    let good = json!({"name": "Local CSV", "type": "csv", "url": "https://data.example.com/feed"});
    assert_eq!(validate_connector(&good, &state)["ok"], json!(true));
    let bad_url = validate_connector(&json!({"name": "X", "type": "csv", "url": "not-a-url"}), &state);
    assert_eq!(bad_url["ok"], json!(false));
    assert!(error_keys(&bad_url).iter().any(|key| key == "sheet-connect-validation-url"));

    let blocked = validate_connector(
        &json!({"name": "X", "type": "rest", "url": "https://evil.example.org/p"}),
        &state,
    );
    assert_eq!(blocked["ok"], json!(false));
    let errors = blocked["errors"].as_array().cloned().unwrap_or_default();
    assert_eq!(errors.len(), 2);
    assert_eq!(errors[0]["key"], json!("sheet-connect-allowlist-required"));
    assert_eq!(errors[0]["host"], json!("evil.example.org"));
    assert_eq!(errors[1]["key"], json!("sheet-connect-host-blocked"));
    if let Some(items) = state["allowlist"].as_array_mut() {
        items.push(json!("evil.example.org"));
    }
    assert_eq!(
        validate_connector(&json!({"name": "X", "type": "rest", "url": "https://evil.example.org/p"}), &state)["ok"],
        json!(true)
    );
}

#[test]
fn connectors_vault_refs_reject_secret_values_and_config_fields() {
    let state = empty_state();
    let vault = json!({"name": "DB", "type": "postgres", "credentialRef": "vault://secret/gbo/db"});
    assert_eq!(validate_connector(&vault, &state)["ok"], json!(true));
    let literal = json!({"name": "DB", "type": "postgres", "credentialRef": "plaintext"});
    assert_eq!(validate_connector(&literal, &state)["ok"], json!(false));
    let with_secret = json!({
        "name": "DB", "type": "mysql", "credentialRef": "vault://secret/gbo/db", "password": "plaintext"
    });
    let result = validate_connector(&with_secret, &state);
    assert_eq!(result["ok"], json!(false));
    assert!(error_keys(&result).iter().any(|key| key == "sheet-connect-validation-secret-value"));
    assert_eq!(validate_connector(&json!({"name": "File", "type": "drive"}), &state)["ok"], json!(false));
    assert_eq!(
        validate_connector(&json!({"name": "File", "type": "drive", "path": "/a.csv"}), &state)["ok"],
        json!(true)
    );

    assert_eq!(
        config_of(&json!({"type": "rest", "url": " https://data.example.com/f ", "param": "page"})),
        json!({"url": "https://data.example.com/f", "param": "page", "host": "data.example.com"})
    );
    assert_eq!(
        config_of(&json!({"type": "postgres", "credentialRef": "vault://secret/gbo/db"})),
        json!({"credentialRef": "vault://secret/gbo/db"})
    );
    assert_eq!(
        config_of(&json!({"type": "gsheet", "path": "/sheet", "sheet": "Tab1"})),
        json!({"path": "/sheet", "sheet": "Tab1"})
    );
}

#[test]
fn connectors_create_edit_activate_remove_and_allowlist() {
    let mut state = empty_state();
    let mut ctx = Ctx::default();
    let fields = json!({"name": " Local CSV ", "type": "csv", "url": "https://data.example.com/feed"});
    let created = create(&fields, None, &mut state, &mut ctx, NOW, 0.0);
    assert_eq!(created["ok"], json!(true));
    assert_eq!(state["connectors"].as_array().map(|v| v.len()), Some(1));
    let created_id = js_string(&created["connector"]["id"]);
    assert!(created_id.starts_with("conn-"));
    assert_eq!(created["connector"]["name"], json!("Local CSV"));
    assert_eq!(state["activeConnectorId"], json!(created_id));
    assert_eq!(ctx.renders, 1);
    assert!(ctx.statuses[0].message.starts_with("{sheet-connect-connector-saved}"));

    let mut state = empty_state();
    let mut ctx = Ctx::default();
    assert_eq!(create(&json!({}), None, &mut state, &mut ctx, NOW, 0.0)["ok"], json!(false));
    assert_eq!(state["connectors"].as_array().map(|v| v.len()), Some(0));
    assert_eq!(ctx.renders, 0);
    assert!(ctx.statuses[0].is_error);

    let mut state = empty_state();
    let mut ctx = Ctx::default();
    create(&json!({"name": "A", "type": "csv", "url": "https://data.example.com/a"}), None, &mut state, &mut ctx, NOW, 0.0);
    create(&json!({"name": "B", "type": "csv", "url": "https://data.example.com/b"}), None, &mut state, &mut ctx, NOW, 0.5);
    let ids: Vec<String> = state["connectors"]
        .as_array()
        .map(|items| items.iter().map(|item| js_string(&item["id"])).collect())
        .unwrap_or_default();
    assert_eq!(ids.len(), 2);
    assert_ne!(ids[0], ids[1]);
    activate(&ids[1], &mut state, &mut ctx);
    assert_eq!(state["activeConnectorId"], json!(ids[1].clone()));
    create(
        &json!({"name": "B2", "type": "csv", "url": "https://data.example.com/b"}),
        Some(ids[1].as_str()),
        &mut state,
        &mut ctx,
        NOW,
        0.0,
    );
    assert_eq!(state["connectors"].as_array().map(|v| v.len()), Some(2));
    assert_eq!(state["connectors"][1]["name"], json!("B2"));
    remove(&ids[1], &mut state, &mut ctx);
    assert_eq!(state["connectors"].as_array().map(|v| v.len()), Some(1));
    assert_eq!(state["activeConnectorId"], json!(ids[0].clone()));
    remove(&ids[0], &mut state, &mut ctx);
    assert_eq!(state["activeConnectorId"], Value::Null);

    let mut state = empty_state();
    let mut ctx = Ctx::default();
    assert!(approve("HTTPS://Data.Example.ORG/x", &mut state, &mut ctx));
    assert_eq!(state["allowlist"], json!(["data.example.com", "data.example.org"]));
    assert!(!approve("data.example.org", &mut state, &mut ctx));
    assert_eq!(state["allowlist"].as_array().map(|v| v.len()), Some(2));
    unapprove("data.example.org", &mut state, &mut ctx);
    assert_eq!(state["allowlist"], json!(["data.example.com"]));
    assert!(!approve("", &mut state, &mut ctx));
    assert!(ctx.statuses.last().map(|s| s.is_error).unwrap_or(false));
}

#[test]
fn query_types_reorder_and_handlers() {
    let values: Vec<&str> = QUERY_TYPES.iter().map(|item| item.0).collect();
    assert_eq!(values.as_slice(), STEP_TYPES);
    assert_eq!(
        query_defaults(),
        json!({
            "select": {"columns": "date,region,amount"},
            "filter": {"field": "amount", "op": "gt", "value": "100"},
            "rename": {"from": "amount", "to": "total"},
            "type": {"field": "amount", "to": "number"},
            "unpivot": {"columns": "amount", "categoryHeader": "series", "valueHeader": "value"},
            "group": {"by": "region", "aggField": "amount", "agg": "sum"}
        })
    );
    let source = module_source("68_connect_query.js");
    require_text(&source, "function reorder(steps, id, delta)", "reorder helper");

    let mut steps = vec![json!({"id": "a"}), json!({"id": "b"}), json!({"id": "c"})];
    assert!(reorder(&mut steps, "c", -1));
    let ids = |list: &[Value]| -> Vec<String> {
        list.iter().map(|s| js_string(&s["id"])).collect()
    };
    assert_eq!(ids(&steps), vec!["a", "c", "b"]);
    assert!(reorder(&mut steps, "a", 1));
    assert_eq!(ids(&steps), vec!["c", "a", "b"]);
    assert!(!reorder(&mut steps, "c", -1));
    assert!(!reorder(&mut steps, "b", 1));
    assert_eq!(ids(&steps), vec!["c", "a", "b"]);

    let mut state = empty_state();
    let mut ctx = Ctx::default();
    let added = add_step("filter", &mut state, &mut ctx, NOW, 0.0);
    let added_id = js_string(&added["id"]);
    assert!(added_id.starts_with("step-"));
    assert_eq!(state["steps"][0]["enabled"], json!(true));
    assert_eq!(state["steps"][0]["config"], query_defaults()["filter"]);
    assert!(ctx.statuses[0].message.starts_with("{sheet-connect-step-saved}"));
    add_step("select", &mut state, &mut ctx, NOW, 0.5);
    let step_ids: Vec<String> = state["steps"]
        .as_array()
        .map(|items| items.iter().map(|step| js_string(&step["id"])).collect())
        .unwrap_or_default();
    assert_eq!(step_ids.len(), 2);
    assert_ne!(step_ids[0], step_ids[1]);
    assert!(move_step(&step_ids[1], -1, &mut state, &mut ctx));
    assert_eq!(state["steps"][0]["id"], json!(step_ids[1].clone()));
    assert_eq!(
        ctx.statuses.last().map(|s| s.message.clone()),
        Some("{sheet-connect-step-moved}".to_string())
    );
    remove_step(&step_ids[1], &mut state, &mut ctx);
    assert_eq!(state["steps"].as_array().map(|v| v.len()), Some(1));
    assert_eq!(
        ctx.statuses.last().map(|s| s.message.clone()),
        Some("{sheet-connect-step-removed}".to_string())
    );
    for key in [
        "sheet-connect-step-filter",
        "sheet-connect-step-select",
        "sheet-connect-step-up",
        "sheet-connect-step-delete",
    ] {
        require_text(&source, key, "query DOM key");
    }
}
