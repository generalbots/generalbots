use super::conditional_render_model::*;
use std::collections::HashMap;

#[test]
fn conditional_render_full_chain_consumes_producer_payloads() {
    let payloads = vec![
        serde_json::json!({
            "start_row": 0, "start_col": 0, "end_row": 0, "end_col": 11,
            "rule_type": "cellValue", "condition": "<0",
            "style": { "background": RED.0, "color": RED.1 }
        }),
        serde_json::json!({
            "start_row": 0, "start_col": 0, "end_row": 0, "end_col": 11,
            "rule_type": "cellValue", "condition": ">0",
            "style": { "background": GREEN.0, "color": GREEN.1 }
        }),
    ];
    assert_eq!(payloads.len(), 2);
    let rules: Vec<Rule> = payloads.iter().map(rule_from_payload).collect();
    let values = [-120, 80, -1, 0, 340, -55, 12, 0, 99, -7, 410, 3];
    let mut grid = make_grid(1, 12, 1);
    for (col, value) in values.iter().enumerate() {
        set_cell(&mut grid, 0, col as i64, &value.to_string());
    }
    let empty = HashMap::new();
    apply_rules(&mut grid, &rules, &empty);
    for (col, value) in values.iter().enumerate() {
        let expected = if *value < 0 {
            s(RED.0)
        } else if *value > 0 {
            s(GREEN.0)
        } else {
            None
        };
        assert_eq!(bg(&grid, 0, col as i64), expected, "col {col}");
    }
}

