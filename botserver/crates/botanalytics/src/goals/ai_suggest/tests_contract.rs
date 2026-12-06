//! Offline tests of the suggestion JSON contract (#3252).
//!
//! No database, no provider: the parse/validate/dedupe/rank rules are pure, so
//! every refusal reason and the ranking order is pinned here. The repair retry
//! and the provider seam are exercised in `tests_engine.rs`.

use super::*;

use super::context::{ExistingGoals, ExistingKeyResult, ExistingObjective};
use super::contract::{interpret, similarity, ContractError};

fn objective(title: &str) -> ExistingObjective {
    ExistingObjective {
        title: title.to_string(),
        period: "q4-2026".to_string(),
        status: "in_progress".to_string(),
    }
}

fn key_result(title: &str, unit: &str) -> ExistingKeyResult {
    ExistingKeyResult {
        title: title.to_string(),
        target: 2.0,
        unit: Some(unit.to_string()),
    }
}

/// A complete, contract-valid answer with three key results.
fn valid_answer(objective_title: &str) -> String {
    format!(
        r#"{{"suggestions":[{{"objective":{{"title":"{objective_title}","description":"Measured across the support queue."}},"key_results":[
            {{"title":"Median first response time","metric_type":"number","target":2,"unit":"hours","weight":1,"scoring_type":"inverse","start_value":8}},
            {{"title":"Tickets answered inside the SLA","metric_type":"percentage","target":95,"unit":"%","weight":2,"scoring_type":"linear"}},
            {{"title":"Escalations per week","metric_type":"number","target":4,"unit":"count","weight":1,"scoring_type":"inverse","start_value":11}}
        ],"rationale":"Response time is the first driver of satisfaction."}}]}}"#
    )
}

fn contract_error(
    result: Result<super::contract::Interpreted, ContractError>,
) -> Option<ContractError> {
    match result {
        Ok(_) => None,
        Err(error) => Some(error),
    }
}

#[test]
fn a_valid_answer_is_normalized_into_the_wire_types() {
    let existing = ExistingGoals::default();
    let answer = valid_answer("Reduce support first response time");
    let interpreted = match interpret(&answer, &existing, "fake-model", 3) {
        Ok(value) => value,
        Err(error) => panic!("valid answer must parse, got {}", error.reason()),
    };

    assert_eq!(interpreted.suggestions.len(), 1);
    assert_eq!(interpreted.duplicates_filtered, 0);
    let suggestion = &interpreted.suggestions[0];
    assert_eq!(
        suggestion.objective.title,
        "Reduce support first response time"
    );
    assert_eq!(suggestion.key_results.len(), 3);
    assert_eq!(suggestion.source, "fake-model");
    assert!(suggestion.confidence > 0.0 && suggestion.confidence <= 1.0);
    let first = &suggestion.key_results[0];
    assert_eq!(first.metric_type, MetricType::Number);
    assert_eq!(first.suggested_target, Some(2.0));
    assert_eq!(first.unit.as_deref(), Some("hours"));
    assert_eq!(first.scoring_type, Some(ScoringType::Inverse));
    assert_eq!(first.start_value, Some(8.0));
    assert_eq!(
        suggestion.key_results[1].metric_type,
        MetricType::Percentage
    );
    assert_eq!(suggestion.key_results[1].weight, Some(2.0));
}

#[test]
fn a_fenced_or_chatty_answer_is_still_read() {
    let existing = ExistingGoals::default();
    let fenced = format!(
        "Here is the plan:\n```json\n{}\n```\nAnything else?",
        valid_answer("Cut the first response time")
    );
    assert!(interpret(&fenced, &existing, "fake-model", 3).is_ok());

    let bare = format!(
        "[{}]",
        valid_answer("Cut the first response time")
            .trim_start_matches("{\"suggestions\":[")
            .trim_end_matches("]}")
    );
    assert!(interpret(&bare, &existing, "fake-model", 3).is_ok());
}

#[test]
fn a_percentage_key_result_without_a_unit_is_rejected() {
    let existing = ExistingGoals::default();
    let answer = r#"{"suggestions":[{"objective":{"title":"Raise quality","description":"d"},"key_results":[
        {"title":"Defect rate","metric_type":"percentage","target":2},
        {"title":"Coverage","metric_type":"percentage","target":80,"unit":"%"},
        {"title":"Reviews","metric_type":"number","target":12,"unit":"count"}
    ],"rationale":"r"}]}"#;
    let error = contract_error(interpret(answer, &existing, "fake-model", 3));
    assert_eq!(error.map(|value| value.reason()), Some("unit_missing"));
}

#[test]
fn fewer_than_three_key_results_is_rejected() {
    let existing = ExistingGoals::default();
    let answer = r#"{"suggestions":[{"objective":{"title":"Raise quality","description":"d"},"key_results":[
        {"title":"Coverage","metric_type":"percentage","target":80,"unit":"%"},
        {"title":"Reviews","metric_type":"number","target":12,"unit":"count"}
    ],"rationale":"r"}]}"#;
    let error = contract_error(interpret(answer, &existing, "fake-model", 3));
    assert_eq!(
        error.map(|value| value.reason()),
        Some("too_few_key_results")
    );
}

#[test]
fn an_unknown_metric_label_is_refused_instead_of_defaulting_to_number() {
    let existing = ExistingGoals::default();
    let answer = r#"{"suggestions":[{"objective":{"title":"Raise quality","description":"d"},"key_results":[
        {"title":"Coverage","metric_type":"score","target":80,"unit":"%"},
        {"title":"Reviews","metric_type":"number","target":12,"unit":"count"},
        {"title":"Bugs","metric_type":"number","target":1,"unit":"count"}
    ],"rationale":"r"}]}"#;
    let error = contract_error(interpret(answer, &existing, "fake-model", 3));
    assert_eq!(
        error.map(|value| value.reason()),
        Some("metric_type_unknown")
    );
}

#[test]
fn a_boolean_target_must_be_binary() {
    let existing = ExistingGoals::default();
    let answer = r#"{"suggestions":[{"objective":{"title":"Ship the migration","description":"d"},"key_results":[
        {"title":"Migration live","metric_type":"boolean","target":1,"scoring_type":"binary"},
        {"title":"Rollback plan","metric_type":"boolean","target":1,"scoring_type":"binary"},
        {"title":"Cutover","metric_type":"boolean","target":5,"scoring_type":"binary"}
    ],"rationale":"r"}]}"#;
    let error = contract_error(interpret(answer, &existing, "fake-model", 3));
    assert_eq!(error.map(|value| value.reason()), Some("target_invalid"));
}

#[test]
fn an_answer_without_suggestions_is_rejected() {
    let existing = ExistingGoals::default();
    let error = contract_error(interpret(
        "{\"suggestions\":[]}",
        &existing,
        "fake-model",
        3,
    ));
    assert_eq!(error.map(|value| value.reason()), Some("no_suggestions"));
    let error = contract_error(interpret("not json at all", &existing, "fake-model", 3));
    assert_eq!(error.map(|value| value.reason()), Some("unreadable_json"));
}

#[test]
fn an_objective_already_tracked_is_dropped_as_a_duplicate() {
    let existing = ExistingGoals {
        objectives: vec![objective("Reduce support first response time")],
        key_results: vec![key_result("Median first response time", "hours")],
    };
    let answer = valid_answer("Reduce support first response time");
    let interpreted = match interpret(&answer, &existing, "fake-model", 3) {
        Ok(value) => value,
        Err(error) => panic!("answer must parse, got {}", error.reason()),
    };
    assert!(interpreted.suggestions.is_empty());
    assert_eq!(interpreted.duplicates_filtered, 1);
}

#[test]
fn a_batch_repeat_is_kept_once() {
    let existing = ExistingGoals::default();
    let single = valid_answer("Cut the first response time");
    let inner = single
        .trim_start_matches("{\"suggestions\":[")
        .trim_end_matches("]}");
    let answer = format!("{{\"suggestions\":[{inner},{inner}]}}");
    let interpreted = match interpret(&answer, &existing, "fake-model", 3) {
        Ok(value) => value,
        Err(error) => panic!("answer must parse, got {}", error.reason()),
    };
    assert_eq!(interpreted.suggestions.len(), 1);
    assert_eq!(interpreted.duplicates_filtered, 1);
}

#[test]
fn ranking_puts_the_measurable_and_complete_suggestion_first() {
    let existing = ExistingGoals::default();
    let answer = format!(
        r#"{{"suggestions":[
            {{"objective":{{"title":"Cut the first response time","description":"Queue health."}},"key_results":[
                {{"title":"Median first response","metric_type":"number","target":2,"unit":"hours","scoring_type":"inverse","start_value":8}},
                {{"title":"SLA hit rate","metric_type":"percentage","target":95,"unit":"%","scoring_type":"linear"}},
                {{"title":"Escalations","metric_type":"number","target":4,"unit":"count","scoring_type":"inverse","start_value":11}}
            ],"rationale":"Directly visible to the customer."}},
            {{"objective":{{"title":"Be more customer centric","description":""}},"key_results":[
                {{"title":"Vibes","metric_type":"number","target":1}},
                {{"title":"More vibes","metric_type":"number","target":2}},
                {{"title":"Even more vibes","metric_type":"number","target":3}}
            ],"rationale":""}}
        ]}}"#
    );
    let interpreted = match interpret(&answer, &existing, "fake-model", 3) {
        Ok(value) => value,
        Err(error) => panic!("answer must parse, got {}", error.reason()),
    };
    assert_eq!(interpreted.suggestions.len(), 2);
    assert_eq!(
        interpreted.suggestions[0].objective.title,
        "Cut the first response time"
    );
    assert!(
        interpreted.suggestions[0].confidence > interpreted.suggestions[1].confidence,
        "higher-confidence suggestion must rank first"
    );
}

#[test]
fn the_limit_caps_the_ranked_list() {
    let existing = ExistingGoals::default();
    let one = valid_answer("Cut the first response time");
    let inner = one
        .trim_start_matches("{\"suggestions\":[")
        .trim_end_matches("]}");
    let second = valid_answer("Increase the self-service deflection rate");
    let second_inner = second
        .trim_start_matches("{\"suggestions\":[")
        .trim_end_matches("]}");
    let answer = format!("{{\"suggestions\":[{inner},{second_inner}]}}");
    let interpreted = match interpret(&answer, &existing, "fake-model", 1) {
        Ok(value) => value,
        Err(error) => panic!("answer must parse, got {}", error.reason()),
    };
    assert_eq!(interpreted.suggestions.len(), 1);
}

#[test]
fn similarity_compares_title_words() {
    assert!(similarity("cut the first response time", "Cut first response time") > 0.6);
    assert!(similarity("grow revenue", "reduce support response") < 0.2);
}

#[test]
fn json_after_prose_and_trailing_commentary_is_recovered() {
    let existing = ExistingGoals::default();
    let answer = valid_answer("Cut the support first response time");
    let chatty = format!(
        "Step 1: the queue is the bottleneck.\nHere is the draft:\n{answer}\nThat should help the team."
    );
    let interpreted = match interpret(&chatty, &existing, "fake-model", 3) {
        Ok(value) => value,
        Err(error) => panic!(
            "JSON surrounded by prose must validate, got {}",
            error.reason()
        ),
    };
    assert_eq!(interpreted.suggestions.len(), 1);
    assert_eq!(
        interpreted.suggestions[0].objective.title,
        "Cut the support first response time"
    );
}

#[test]
fn nested_braces_inside_string_values_do_not_break_extraction() {
    let existing = ExistingGoals::default();
    let answer = r#"{"suggestions":[{"objective":{"title":"Cut the support first response time","description":"Use the {team} rubric {note: 42} across the queue."},"key_results":[
        {"title":"Median first response time","metric_type":"number","target":2,"unit":"hours","scoring_type":"inverse","start_value":8},
        {"title":"SLA hit rate","metric_type":"percentage","target":95,"unit":"%"},
        {"title":"Escalations","metric_type":"number","target":4,"unit":"count","scoring_type":"inverse","start_value":11}
    ],"rationale":"Reasoning {a: {b: 1}} braces stay inside the string."}]}"#;
    let chatty = format!("Thinking it through…\n{answer}\nDone.");
    let interpreted = match interpret(&chatty, &existing, "fake-model", 3) {
        Ok(value) => value,
        Err(error) => panic!(
            "braces inside strings must not split the JSON, got {}",
            error.reason()
        ),
    };
    assert_eq!(
        interpreted.suggestions[0].objective.description,
        "Use the {team} rubric {note: 42} across the queue."
    );
    assert_eq!(interpreted.suggestions[0].key_results.len(), 3);
}

#[test]
fn a_fenced_block_is_preferred_over_a_prose_object() {
    let existing = ExistingGoals::default();
    let answer = valid_answer("Cut the support first response time");
    let chatty = format!("Context: {{\"step\": 1}}\n```json\n{answer}\n```\n");
    let interpreted = match interpret(&chatty, &existing, "fake-model", 3) {
        Ok(value) => value,
        Err(error) => panic!(
            "the fenced draft must win over the prose object, got {}",
            error.reason()
        ),
    };
    assert_eq!(interpreted.suggestions.len(), 1);
}

#[test]
fn prose_without_any_json_is_still_unreadable() {
    let existing = ExistingGoals::default();
    let error = contract_error(interpret(
        "I am not able to draft objectives for that request.",
        &existing,
        "fake-model",
        3,
    ));
    assert_eq!(error.map(|value| value.reason()), Some("unreadable_json"));
}
