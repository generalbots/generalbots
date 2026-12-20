//! Steps half of `webtest-sheet-connect/10_connect.js` (split for file budget).

use super::connect::connector;
use super::connect_core_model::{empty_state, normalize};
use super::connect_feed_model::sample_feed;
use super::connect_steps_model::{apply_all, apply_step, columns_list, compare, preview};
use serde_json::{json, Value};

#[test]
fn core_normalize_drops_simulated_snapshots_and_steps_behave() {
    let mut raw = empty_state();
    raw["snapshot"] = json!({"simulated": true, "rowCount": 6, "columns": [], "rows": []});
    raw["audit"] = json!([{"id": "old", "status": "success", "rows": 6}]);
    let normalized = normalize(&raw);
    assert_eq!(normalized["snapshot"], Value::Null);
    assert_eq!(normalized["audit"].as_array().map(|v| v.len()), Some(0));
    let mut real = empty_state();
    real["snapshot"] = json!({"simulated": false, "rowCount": 2, "columns": ["a"], "rows": [[1]]});
    real["audit"] = json!([{"id": "real", "status": "success", "rows": 2}]);
    assert_eq!(normalize(&real)["snapshot"]["rowCount"], json!(2));
    assert_eq!(normalize(&real)["audit"].as_array().map(|v| v.len()), Some(1));

    assert_eq!(columns_list(" date , region ,, amount "), vec!["date", "region", "amount"]);
    assert!(columns_list("").is_empty());
    let forty = vec!["c"; 40].join(",");
    assert_eq!(columns_list(&forty).len(), 30);

    assert!(compare(&json!("North"), "north", "eq"));
    assert!(compare(&json!("a"), "b", "neq"));
    assert!(compare(&json!("supplies"), "supp", "contains"));
    assert!(compare(&json!(120), "100", "gt"));
    assert!(compare(&json!(5), "10", "lt"));
    assert!(compare(&json!("abc"), "abb", "gt"));
    assert!(!compare(&json!("a"), "b", "unknown"));
}

#[test]
fn steps_select_filter_rename_type_unpivot_group_apply_all_preview() {
    let table = sample_feed(None);
    let selected = apply_step(
        &table,
        &json!({"id": "st", "type": "select", "config": {"columns": "region,amount"}}),
        None,
    );
    assert_eq!(selected["columns"], json!(["region", "amount"]));
    assert_eq!(selected["rows"][0], json!(["north", 120.5]));
    assert_eq!(selected["lineage"][0][0]["sourceField"], json!("region"));
    let missing = apply_step(
        &table,
        &json!({"id": "st", "type": "select", "config": {"columns": "missing"}}),
        None,
    );
    assert_eq!(missing, table);

    let eq = apply_step(
        &table,
        &json!({"id": "f1", "type": "filter", "config": {"field": "region", "op": "eq", "value": "north"}}),
        None,
    );
    assert_eq!(eq["rows"].as_array().map(|v| v.len()), Some(2));
    let gt = apply_step(
        &table,
        &json!({"id": "f2", "type": "filter", "config": {"field": "amount", "op": "gt", "value": "100"}}),
        None,
    );
    assert_eq!(gt["rows"].as_array().map(|v| v.len()), Some(3));
    let bound = apply_step(
        &table,
        &json!({"id": "f3", "type": "filter", "config": {"field": "region", "op": "eq", "value": "{param:region}"}}),
        Some(&json!([{"key": "region", "value": "south"}])),
    );
    assert_eq!(bound["rows"].as_array().map(|v| v.len()), Some(2));
    assert_eq!(bound["rows"][0], json!(["2026-03-02", "south", 80, "travel"]));

    let renamed = apply_step(
        &table,
        &json!({"id": "rn", "type": "rename", "config": {"from": "amount", "to": "total"}}),
        None,
    );
    assert_eq!(renamed["columns"], json!(["date", "region", "total", "category"]));
    assert_eq!(renamed["lineage"][0][2]["stepId"], json!("rn"));
    let typed = apply_step(
        &table,
        &json!({"id": "ty", "type": "type", "config": {"field": "amount", "to": "number"}}),
        None,
    );
    assert_eq!(typed["lineage"][0][2]["stepId"], json!("ty"));
    let manual = json!({
        "columns": ["amount"], "rows": [["12.5"]],
        "lineage": [[{"stepId": "source", "sourceField": "amount"}]]
    });
    let coerced = apply_step(
        &manual,
        &json!({"id": "ty2", "type": "type", "config": {"field": "amount", "to": "number"}}),
        None,
    );
    assert_eq!(coerced["rows"][0][0], json!(12.5));

    let unpivoted = apply_step(
        &table,
        &json!({"id": "up", "type": "unpivot", "config": {"columns": "amount", "categoryHeader": "series", "valueHeader": "value"}}),
        None,
    );
    assert_eq!(unpivoted["columns"], json!(["date", "region", "category", "series", "value"]));
    assert_eq!(unpivoted["rows"].as_array().map(|v| v.len()), Some(6));
    assert_eq!(unpivoted["rows"][0], json!(["2026-03-01", "north", "supplies", "amount", 120.5]));
    assert_eq!(unpivoted["lineage"][0][3]["stepId"], json!("up"));
    assert_eq!(unpivoted["lineage"][0][4]["sourceField"], json!("amount"));

    let sum = apply_step(
        &table,
        &json!({"id": "gr", "type": "group", "config": {"by": "region", "aggField": "amount", "agg": "sum"}}),
        None,
    );
    assert_eq!(sum["columns"], json!(["region", "total"]));
    assert_eq!(sum["rows"], json!([["north", 371.25], ["south", 390], ["east", 105.6]]));
    assert_eq!(sum["lineage"][0][0]["stepId"], json!("gr"));
    assert_eq!(sum["lineage"][0][1]["stepType"], json!("group"));
    let count = apply_step(
        &table,
        &json!({"id": "gc", "type": "group", "config": {"by": "region", "aggField": "amount", "agg": "count"}}),
        None,
    );
    assert_eq!(count["columns"], json!(["region", "count"]));
    assert_eq!(count["rows"], json!([["north", 2], ["south", 2], ["east", 2]]));

    let rows = json!([
        ["north", 10], ["constructor", 5], ["__proto__", 3], ["toString", 7], ["north", 20]
    ]);
    let lineage: Vec<Value> = (0..5)
        .map(|_| json!([
            {"stepId": "source", "stepType": "source", "sourceField": "grp"},
            {"stepId": "source", "stepType": "source", "sourceField": "amount"}
        ]))
        .collect();
    let manual = json!({"columns": ["grp", "amount"], "rows": rows, "lineage": lineage});
    let out = apply_step(
        &manual,
        &json!({"id": "gr", "type": "group", "config": {"by": "grp", "aggField": "amount", "agg": "sum"}}),
        None,
    );
    assert_eq!(
        out["rows"],
        json!([["north", 30], ["constructor", 5], ["__proto__", 3], ["toString", 7]])
    );
    assert_eq!(out["lineage"].as_array().map(|v| v.len()), Some(4));

    let disabled = json!({"id": "x", "type": "filter", "enabled": false, "config": {}});
    assert_eq!(apply_step(&table, &disabled, None), table);
    let unknown = json!({"id": "x", "type": "unknown", "config": {}});
    assert_eq!(apply_step(&table, &unknown, None), table);

    let mut state = empty_state();
    state["steps"] = json!([
        {"id": "s1", "type": "filter", "enabled": true, "config": {"field": "amount", "op": "gt", "value": "100"}},
        {"id": "s2", "type": "select", "enabled": true, "config": {"columns": "region,amount"}},
        {"id": "s3", "type": "group", "enabled": true, "config": {"by": "region", "aggField": "amount", "agg": "sum"}},
        {"id": "s4", "type": "select", "enabled": false, "config": {"columns": "region"}}
    ]);
    let conn = connector("c1", "csv");
    let (result_table, applied) = apply_all(&state, Some(&conn));
    assert_eq!(applied, 3);
    assert_eq!(result_table["columns"], json!(["region", "total"]));
    assert_eq!(result_table["rows"], json!([["north", 371.25], ["south", 310]]));
    let (again_table, again_applied) = apply_all(&state, Some(&conn));
    assert_eq!(again_applied, 3);
    assert_eq!(again_table, result_table);

    let mut preview_state = empty_state();
    preview_state["steps"] = json!([
        {"id": "s1", "type": "filter", "enabled": true, "config": {"field": "region", "op": "eq", "value": "north"}},
        {"id": "s2", "type": "select", "enabled": true, "config": {"columns": "region,amount"}}
    ]);
    let one = preview(&preview_state, Some(&conn), Some(1));
    assert_eq!(one["rows"].as_array().map(|v| v.len()), Some(2));
    assert_eq!(one["columns"], json!(["date", "region", "amount", "category"]));
    let both = preview(&preview_state, Some(&conn), Some(2));
    assert_eq!(both["columns"], json!(["region", "amount"]));
    assert_eq!(both["rows"].as_array().map(|v| v.len()), Some(2));
}
