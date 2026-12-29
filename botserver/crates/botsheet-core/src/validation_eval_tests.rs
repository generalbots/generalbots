//! Pure evaluator and codec tests (#4834): parity fixtures shared with the
//! WASM leaf crate and browser worker.

use super::validation::{
    evaluate_cell_rule, normalize_kind, normalize_operator, NormalizedRule, RuleKind, RuleOperator,
    RuleOutcome, RuleValue,
};
use super::validation_codec::{
    decode_validation_response, encode_validation_batch, encode_validation_request,
    evaluate_validation_batch_text, ValidationRequest,
};

fn list_rule(allowed: &[&str], allow_blank: bool) -> NormalizedRule {
    NormalizedRule {
        kind: RuleKind::List {
            allowed: allowed.iter().map(|value| value.to_string()).collect(),
        },
        operator: RuleOperator::Any,
        value1: None,
        value2: None,
        advisory: false,
        error_message: None,
    }
}

fn number_rule(operator: &str, value1: Option<&str>, value2: Option<&str>) -> NormalizedRule {
    NormalizedRule {
        kind: RuleKind::Number,
        operator: normalize_operator(Some(operator)),
        value1: value1.map(str::to_string),
        value2: value2.map(str::to_string),
        advisory: false,
        error_message: None,
    }
}

#[test]
fn literal_list_accepts_allowed_values_and_refuses_others() {
    let rule = list_rule(&["Open", "Closed"], false);
    assert_eq!(
        evaluate_cell_rule(&rule, &RuleValue::Text("Open".into()), false),
        RuleOutcome::Accepted
    );
    assert_eq!(
        evaluate_cell_rule(&rule, &RuleValue::Text("Closed".into()), false),
        RuleOutcome::Accepted
    );
    assert!(matches!(
        evaluate_cell_rule(&rule, &RuleValue::Text("Pending".into()), false),
        RuleOutcome::Rejected { reason: "not_in_list", .. }
    ));
    assert!(matches!(
        evaluate_cell_rule(&rule, &RuleValue::Empty, false),
        RuleOutcome::Rejected { reason: "blank_not_allowed", .. }
    ));
    assert_eq!(
        evaluate_cell_rule(&rule, &RuleValue::Empty, true),
        RuleOutcome::Accepted
    );
}

#[test]
fn bounded_number_checks_endpoints_formula_result_and_finiteness() {
    let rule = number_rule("between", Some("1"), Some("10"));
    assert_eq!(
        evaluate_cell_rule(&rule, &RuleValue::Number(1.0), false),
        RuleOutcome::Accepted
    );
    assert_eq!(
        evaluate_cell_rule(&rule, &RuleValue::Number(10.0), false),
        RuleOutcome::Accepted
    );
    assert!(matches!(
        evaluate_cell_rule(&rule, &RuleValue::Number(11.0), false),
        RuleOutcome::Rejected { reason: "out_of_range", .. }
    ));
    assert!(matches!(
        evaluate_cell_rule(&rule, &RuleValue::Text("=5+6".into()), false),
        RuleOutcome::Unresolved { reason: "formula_requires_native", .. }
    ));
    assert!(matches!(
        evaluate_cell_rule(&rule, &RuleValue::Text("NaN".into()), false),
        RuleOutcome::Rejected { reason: "not_a_number", .. }
    ));
    assert!(matches!(
        evaluate_cell_rule(&rule, &RuleValue::Number(f64::NAN), false),
        RuleOutcome::Rejected { reason: "not_a_number", .. }
    ));
}

#[test]
fn unsupported_kinds_and_missing_data_are_unresolved_never_pass() {
    let unsupported = NormalizedRule {
        kind: normalize_kind("custom", None, None),
        ..NormalizedRule::default()
    };
    assert!(matches!(
        evaluate_cell_rule(&unsupported, &RuleValue::Text("x".into()), false),
        RuleOutcome::Unresolved { reason: "unsupported_rule_kind", .. }
    ));
    let missing_list = NormalizedRule {
        kind: normalize_kind("list", None, None),
        ..NormalizedRule::default()
    };
    assert!(matches!(
        evaluate_cell_rule(&missing_list, &RuleValue::Text("x".into()), true),
        RuleOutcome::Unresolved { reason: "list_unresolved", .. }
    ));
    let dynamic = NormalizedRule {
        kind: normalize_kind("list", Some(&["x".to_string()]), Some("range")),
        ..NormalizedRule::default()
    };
    assert!(matches!(
        evaluate_cell_rule(&dynamic, &RuleValue::Text("x".into()), false),
        RuleOutcome::Unresolved { reason: "list_unresolved", .. }
    ));
    let missing_bound = number_rule(">", None, None);
    assert!(matches!(
        evaluate_cell_rule(&missing_bound, &RuleValue::Number(5.0), false),
        RuleOutcome::Unresolved { reason: "missing_bound", .. }
    ));
}

#[test]
fn codec_round_trip_matches_native_evaluator() {
    let requests = [
        ValidationRequest {
            address: "B2".to_string(),
            allow_blank: false,
            rule: list_rule(&["Open", "Closed"], false),
            value: RuleValue::Text("Pending".to_string()),
        },
        ValidationRequest {
            address: "C2".to_string(),
            allow_blank: false,
            rule: number_rule("between", Some("1"), Some("10")),
            value: RuleValue::Number(11.0),
        },
        ValidationRequest {
            address: "C3".to_string(),
            allow_blank: false,
            rule: number_rule("between", Some("1"), Some("10")),
            value: RuleValue::Number(10.0),
        },
        ValidationRequest {
            address: "D2".to_string(),
            allow_blank: false,
            rule: NormalizedRule {
                kind: RuleKind::Unresolved {
                    code: "unsupported_rule_kind",
                    detail: "unsupported validation rule type",
                },
                ..NormalizedRule::default()
            },
            value: RuleValue::Text("x".to_string()),
        },
        ValidationRequest {
            address: "C2".to_string(),
            allow_blank: false,
            rule: number_rule("between", Some("1"), Some("10")),
            value: RuleValue::Text("=5+6".to_string()),
        },
    ];
    for request in &requests {
        let line = encode_validation_request(request);
        assert_eq!(line.matches('\t').count(), 13);
    }
    let batch = encode_validation_batch(&requests);
    let output = evaluate_validation_batch_text(&batch).expect("batch evaluates");
    let lines: Vec<&str> = output.lines().skip(1).collect();
    assert_eq!(lines.len(), requests.len());
    for (line, request) in lines.iter().zip(requests.iter()) {
        let response = decode_validation_response(line).expect("response decodes");
        assert_eq!(response.address, request.address);
        assert_eq!(
            response.outcome,
            evaluate_cell_rule(&request.rule, &request.value, request.allow_blank)
        );
    }
    let pending = decode_validation_response(lines[0]).expect("first response");
    assert!(matches!(
        pending.outcome,
        RuleOutcome::Rejected { reason: "not_in_list", .. }
    ));
    let eleven = decode_validation_response(lines[1]).expect("second response");
    assert!(eleven.outcome.is_blocking());
    let ten = decode_validation_response(lines[2]).expect("third response");
    assert!(ten.outcome.is_accepted());
    let unresolved = decode_validation_response(lines[3]).expect("fourth response");
    assert!(matches!(unresolved.outcome, RuleOutcome::Unresolved { .. }));
    let formula = decode_validation_response(lines[4]).expect("fifth response");
    assert!(matches!(
        formula.outcome,
        RuleOutcome::Unresolved {
            reason: "formula_requires_native",
            ..
        }
    ));
    assert!(formula.outcome.is_blocking());
}
