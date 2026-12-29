//! Offline codec/parity tests for the shared typed pivot-cache planner
//! (#4838). The JSON fixture is also consumed by the JS/WASM smoke tests so
//! native, WASM and browser-mirror protocol bytes must agree.

use super::{encode_plan_request, encode_validate_request, error_code, process_pivot_text};
use crate::pivot_cache_response::{decode_pivot_response, PivotOutcome};
use crate::types::pivot_cache::{
    plan_pivot_items, PivotCacheError, PivotCacheFieldPlan, PivotCachePlan, PivotCacheRecord,
    PivotCacheValue,
};

fn fixture() -> serde_json::Value {
    serde_json::from_str(include_str!(
        "../pivot-wasm/fixtures/issue_4838_pivot_cache.json"
    ))
    .expect("fixture json")
}

fn fixture_case(case: &str) -> (String, String) {
    let value = fixture();
    let entry = &value[case];
    (
        entry["request"].as_str().expect("request").to_string(),
        entry["response"].as_str().expect("response").to_string(),
    )
}

#[test]
fn fixture_plan_responses_match_native_codec_bytes() {
    for case in ["text_ids", "mixed_types", "bad_index"] {
        let (request, expected) = fixture_case(case);
        let actual = process_pivot_text(&request).expect("valid protocol");
        assert_eq!(actual, expected, "{case} response drifted");
    }
    let malformed = fixture()["malformed"]
        .as_str()
        .expect("malformed fixture")
        .to_string();
    assert!(process_pivot_text(&malformed).is_err());
}

#[test]
fn text_ids_keep_dict_order_indexes_and_groups_across_native_and_fixture() {
    let (request, _) = fixture_case("text_ids");
    let rows = vec![
        vec![
            PivotCacheValue::Text("001".to_string()),
            PivotCacheValue::Number(10.0),
        ],
        vec![
            PivotCacheValue::Text("1".to_string()),
            PivotCacheValue::Number(20.0),
        ],
        vec![
            PivotCacheValue::Text("001".to_string()),
            PivotCacheValue::Number(5.0),
        ],
    ];
    assert_eq!(encode_plan_request(2, &rows), request);
    let response = process_pivot_text(&request).expect("response");
    let PivotOutcome::Plan(plan) = decode_pivot_response(&response).expect("decoded") else {
        panic!("expected plan");
    };
    assert_eq!(
        plan.fields[0].shared_items,
        vec![
            PivotCacheValue::Text("001".to_string()),
            PivotCacheValue::Text("1".to_string()),
        ]
    );
    assert_eq!(
        plan.fields[1].shared_items,
        vec![
            PivotCacheValue::Number(10.0),
            PivotCacheValue::Number(20.0),
            PivotCacheValue::Number(5.0),
        ]
    );
    assert_eq!(
        plan.records.iter().map(|r| r.cells.clone()).collect::<Vec<_>>(),
        vec![
            vec![Some(0), Some(0)],
            vec![Some(1), Some(1)],
            vec![Some(0), Some(2)],
        ]
    );
    let mut groups = std::collections::BTreeMap::new();
    let mut total = 0.0;
    for record in &plan.records {
        let label = match plan.resolve(0, record.cells[0].expect("code")) {
            Some(PivotCacheValue::Text(text)) => text.clone(),
            other => panic!("unexpected code {other:?}"),
        };
        let amount = match plan.resolve(1, record.cells[1].expect("amount")) {
            Some(PivotCacheValue::Number(number)) => *number,
            other => panic!("unexpected amount {other:?}"),
        };
        *groups.entry(label).or_insert(0.0) += amount;
        total += amount;
    }
    assert_eq!(groups["001"], 15.0);
    assert_eq!(groups["1"], 20.0);
    assert_eq!(total, 35.0);
}

#[test]
fn mixed_fixture_metadata_and_bad_index_refusal_are_stable() {
    let (request, _) = fixture_case("mixed_types");
    let response = process_pivot_text(&request).expect("response");
    let PivotOutcome::Plan(plan) = decode_pivot_response(&response).expect("decoded") else {
        panic!("expected plan");
    };
    assert!(plan.fields[0].contains_string);
    assert!(plan.fields[0].contains_number);
    assert!(plan.fields[0].contains_integer);
    assert!(plan.fields[0].contains_mixed_types);
    assert!(plan.fields[1].contains_blank);
    assert!(plan.fields[2].contains_boolean && plan.fields[2].contains_string);
    assert!(plan.fields[2].contains_blank);
    assert!(plan.fields[3].contains_error && plan.fields[3].contains_string);
    assert!(plan.validate().is_ok());

    let bad = PivotCachePlan {
        columns: 1,
        fields: vec![PivotCacheFieldPlan {
            shared_items: vec![PivotCacheValue::Text("001".to_string())],
            ..PivotCacheFieldPlan::default()
        }],
        records: vec![PivotCacheRecord {
            cells: vec![Some(9)],
        }],
    };
    let request = encode_validate_request(&bad);
    let response = process_pivot_text(&request).expect("refusal response");
    assert!(response.contains("STATUS\trefused\tunresolved-item-index\t"));
    let PivotOutcome::Refused { code, detail } =
        decode_pivot_response(&response).expect("decoded refusal")
    else {
        panic!("expected refusal");
    };
    assert_eq!(code, "unresolved-item-index");
    assert!(detail.contains("unresolved shared item 9"));
    assert_eq!(
        error_code(&bad.validate().expect_err("bad index")),
        "unresolved-item-index"
    );
    assert_eq!(
        error_code(&PivotCacheError::UnresolvedItemIndex {
            column: 0,
            record: 0,
            index: 9,
            count: 1,
        }),
        "unresolved-item-index"
    );
}

#[test]
fn legacy_tokens_use_the_shared_cell_classifier_and_nonfinite_fails() {
    let legacy = [
        "gb-pivot-cache-v1",
        "OP\tplan",
        "COLS\t4",
        "ROW\tlegacy:001\tlegacy:1\tlegacy:TRUE\tlegacy:#div/0!",
    ]
    .join("\n")
        + "\n";
    let response = process_pivot_text(&legacy).expect("legacy response");
    let PivotOutcome::Plan(plan) = decode_pivot_response(&response).expect("decoded") else {
        panic!("expected plan");
    };
    assert_eq!(
        plan.fields[0].shared_items,
        vec![PivotCacheValue::Text("001".to_string())]
    );
    assert_eq!(
        plan.fields[1].shared_items,
        vec![PivotCacheValue::Number(1.0)]
    );
    assert_eq!(
        plan.fields[2].shared_items,
        vec![PivotCacheValue::Bool(true)]
    );
    assert_eq!(
        plan.fields[3].shared_items,
        vec![PivotCacheValue::Error("#DIV/0!".to_string())]
    );

    let non_finite = plan_pivot_items(
        1,
        &[vec![PivotCacheValue::Number(f64::NAN)]],
    )
    .expect_err("non-finite rejected");
    assert_eq!(error_code(&non_finite), "non-finite-input");
    let request = encode_plan_request(
        1,
        &[vec![PivotCacheValue::Number(f64::NAN)]],
    );
    let response = process_pivot_text(&request).expect("refusal response");
    assert!(response.contains("STATUS\trefused\tnon-finite-input\t"));
}
