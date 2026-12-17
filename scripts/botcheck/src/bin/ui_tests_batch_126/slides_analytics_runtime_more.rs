//! Port of `botui/ui/suite/tests/webtest-slides-analytics/10_analytics.js`
//! (poll and Q&A assertions).

use super::analytics_polls_model::{
    poll_by_status, poll_close, poll_create, poll_get, poll_launch, poll_respond, poll_results,
    poll_results_csv, poll_responses_csv,
};
use super::analytics_qa_model::{
    qa_answer, qa_approved, qa_archive, qa_attribution, qa_count, qa_get, qa_moderate, qa_queue,
    qa_submit, qa_upvote,
};
use super::analytics_state_model::fresh_state;
use super::slides_analytics_test_support::{
    choice_poll, field_num, field_text, ids_csv, json_string, push_raw_response, qa_state, rows_of,
};
use super::support::{forbid_text, regex, require_text, suite};
use serde_json::{json, Value};

#[test]
fn poll_create_validates_question_and_options_rating_has_five() {
    let mut state = fresh_state();
    let empty = poll_create(&mut state, &json!({ "question": "", "options": ["a", "b"] }));
    assert!(empty.is_none(), "empty question rejected");
    let single = poll_create(&mut state, &json!({ "question": "q", "options": ["a"] }));
    assert!(single.is_none(), "single option rejected");
    let rating_id = poll_create(&mut state, &json!({ "question": "q", "type": "rating" }));
    match rating_id {
        Some(id) => {
            let rating = match poll_get(&state, &id) {
                Some(row) => row,
                None => json!({}),
            };
            let options = rows_of(&rating, "options");
            assert_eq!(options.len(), 5, "rating options are 1..5");
            assert_eq!(field_text(&rating, "status"), "draft", "new poll is draft");
        }
        None => assert!(false, "rating poll created"),
    }
}

#[test]
fn poll_launch_and_close_transitions_are_one_way_and_guarded() {
    let (mut state, id) = choice_poll();
    assert!(!poll_close(&mut state, &id, 2000.0), "draft poll cannot close");
    assert!(poll_launch(&mut state, &id, 5000.0), "draft poll launched");
    assert!(!poll_launch(&mut state, &id, 6000.0), "live poll cannot relaunch");
    assert!(poll_close(&mut state, &id, 7000.0), "live poll closed");
    let poll = poll_get(&state, &id);
    if let Some(row) = poll {
        assert_eq!(field_text(&row, "status"), "closed", "close state persisted");
        assert_eq!(field_num(&row, "closedAt"), 7000.0, "closedAt persisted");
    } else {
        assert!(false, "closed poll present");
    }
    assert_eq!(poll_by_status(&state, "closed").len(), 1, "byStatus closed");
}

#[test]
fn poll_response_requires_live_poll_and_known_option() {
    let (mut state, id) = choice_poll();
    assert!(!poll_respond(&mut state, &id, &json!({ "value": "opt-a" })), "draft rejects response");
    poll_launch(&mut state, &id, 5000.0);
    assert!(
        !poll_respond(&mut state, &id, &json!({ "value": "bogus", "viewerId": "viewer-x" })),
        "unknown option rejected"
    );
    assert!(
        poll_respond(&mut state, &id, &json!({ "value": "opt-a", "viewerId": "viewer-1", "ts": 5500 })),
        "valid response accepted"
    );
}

#[test]
fn poll_tally_counts_each_option_and_ignores_malformed_ballots() {
    let (mut state, id) = choice_poll();
    poll_launch(&mut state, &id, 5000.0);
    for (viewer, value, ts) in [
        ("viewer-1", "opt-a", 5500.0),
        ("viewer-2", "opt-a", 5600.0),
        ("viewer-3", "opt-b", 5700.0),
    ] {
        poll_respond(&mut state, &id, &json!({ "viewerId": viewer, "value": value, "ts": ts }));
    }
    push_raw_response(&mut state, &id, json!({ "id": "bad-1", "viewerId": "viewer-x", "value": "bogus", "ts": 5800 }));
    push_raw_response(&mut state, &id, json!({ "id": "bad-2", "viewerId": "viewer-y", "ts": 5900 }));
    let result = match poll_results(&state, &id) {
        Some(value) => value,
        None => json!({}),
    };
    let options = rows_of(&result, "options");
    let counts: Vec<String> = options.iter().map(|row| field_num(row, "count").to_string()).collect();
    assert_eq!(counts.join(","), "2,1,0", "option tally");
    for row in options {
        let percent = field_num(row, "percent");
        assert!(percent.is_finite(), "percent finite for {}", field_text(row, "label"));
    }
    if let Some(first_option) = options.first() {
        assert_eq!(field_num(first_option, "percent"), 40.0, "first percentage");
    } else {
        assert!(false, "first poll option row present");
    }
    if let Some(second_option) = options.get(1) {
        assert_eq!(field_num(second_option, "percent"), 20.0, "second percentage");
    } else {
        assert!(false, "second poll option row present");
    }
}

#[test]
fn observed_poll_total_counts_every_stored_ballot() {
    let (mut state, id) = choice_poll();
    poll_launch(&mut state, &id, 5000.0);
    poll_respond(&mut state, &id, &json!({ "value": "opt-a", "ts": 5500 }));
    push_raw_response(&mut state, &id, json!({ "id": "bad-1", "viewerId": "viewer-x", "value": "bogus", "ts": 5800 }));
    let result = match poll_results(&state, &id) {
        Some(value) => value,
        None => json!({}),
    };
    let options = rows_of(&result, "options");
    assert_eq!(field_num(&result, "total"), 2.0, "stored ballots counted");
    if let Some(first_option) = options.first() {
        assert_eq!(field_num(first_option, "percent"), 50.0, "observed denominator");
    } else {
        assert!(false, "observed poll option row present");
    }
}

#[test]
fn poll_result_reports_finite_zeros_before_any_response() {
    let (state, id) = choice_poll();
    let result = match poll_results(&state, &id) {
        Some(value) => value,
        None => json!({}),
    };
    assert_eq!(field_num(&result, "total"), 0.0, "empty total");
    assert_eq!(field_num(&result, "latencyMs"), 0.0, "empty latency");
    assert_eq!(result.get("withinBudget").and_then(Value::as_bool), Some(false), "empty budget flag");
    for row in rows_of(&result, "options") {
        let percent = field_num(row, "percent");
        assert_eq!(percent, 0.0, "empty poll percent zero");
        assert!(percent.is_finite(), "empty poll percent finite");
    }
}

#[test]
fn poll_response_latency_budget_is_computed_from_first_response() {
    let (mut state, id) = choice_poll();
    poll_launch(&mut state, &id, 5000.0);
    poll_respond(&mut state, &id, &json!({ "value": "opt-a", "ts": 5500 }));
    let within = match poll_results(&state, &id) {
        Some(value) => value,
        None => json!({}),
    };
    assert_eq!(field_num(&within, "latencyMs"), 500.0, "within-budget latency");
    assert_eq!(within.get("withinBudget").and_then(Value::as_bool), Some(true), "within budget");
    let mut late = fresh_state();
    let slow_id = match poll_create(&mut late, &json!({ "question": "q", "options": ["a", "b"] })) {
        Some(id) => id,
        None => String::new(),
    };
    poll_launch(&mut late, &slow_id, 5000.0);
    poll_respond(&mut late, &slow_id, &json!({ "value": "a", "ts": 8000 }));
    let over = match poll_results(&late, &slow_id) {
        Some(value) => value,
        None => json!({}),
    };
    assert_eq!(field_num(&over, "latencyMs"), 3000.0, "over-budget latency");
    assert_eq!(over.get("withinBudget").and_then(Value::as_bool), Some(false), "over budget flagged");
}

#[test]
fn poll_csv_exports_are_anonymised_by_default_and_stable() {
    let (mut state, id) = choice_poll();
    poll_launch(&mut state, &id, 5000.0);
    poll_respond(&mut state, &id, &json!({ "viewerId": "viewer-1", "value": "opt-a", "ts": 5500 }));
    let csv = poll_results_csv(&state, &id);
    let rows = csv.trim().split('\n').count();
    assert_eq!(rows, 4, "results CSV row count");
    let responses = poll_responses_csv(&state, &id, Some(true));
    assert!(!responses.contains("viewer-1"), "viewer id leaked from responses CSV");
    assert!(responses.contains("anon-"), "pseudonym missing from responses CSV");
    assert_eq!(responses, poll_responses_csv(&state, &id, Some(true)), "responses CSV reproducible");
}

#[test]
fn qa_submit_validates_text_and_records_policy() {
    let (mut state, first_id, second_id) = qa_state();
    assert!(qa_submit(&mut state, &json!({ "text": "  " })).is_none(), "blank question rejected");
    let first = match qa_get(&state, &first_id) {
        Some(row) => row,
        None => json!({}),
    };
    let second = match qa_get(&state, &second_id) {
        Some(row) => row,
        None => json!({}),
    };
    assert_eq!(first.get("anonymous").and_then(Value::as_bool), Some(false), "attributable policy");
    assert_eq!(
        first.get("submittedBy").and_then(|by| by.get("viewerId")).and_then(Value::as_str),
        Some("viewer-1"),
        "viewer attribution kept"
    );
    assert_eq!(second.get("anonymous").and_then(Value::as_bool), Some(true), "anonymous policy");
    assert!(matches!(second.get("submittedBy"), Some(Value::Null)), "anonymous submittedBy null");
    assert_eq!(field_num(&first, "votes"), 0.0, "initial votes zero");
    assert!(matches!(first.get("voters"), Some(Value::Array(_))), "voters array");
}

#[test]
fn qa_attribution_is_opaque_for_anonymous_submitters() {
    let (state, first_id, second_id) = qa_state();
    let first = match qa_get(&state, &first_id) {
        Some(row) => row,
        None => json!({}),
    };
    let second = match qa_get(&state, &second_id) {
        Some(row) => row,
        None => json!({}),
    };
    assert_eq!(qa_attribution(&first), "name-1", "attributed name used");
    let anonymous = qa_attribution(&second);
    assert!(!anonymous.is_empty(), "anonymous fallback label present");
    assert!(!anonymous.contains("viewer-"), "anonymous attribution leaks no id");
}

#[test]
fn qa_upvotes_are_deduped_per_viewer_and_deterministic() {
    let (mut state, first_id, second_id) = qa_state();
    assert!(qa_upvote(&mut state, &first_id, "viewer-9"), "first upvote accepted");
    assert!(!qa_upvote(&mut state, &first_id, "viewer-9"), "duplicate upvote rejected");
    let first = match qa_get(&state, &first_id) {
        Some(row) => row,
        None => json!({}),
    };
    assert_eq!(field_num(&first, "votes"), 1.0, "vote count drifted");
    assert_eq!(rows_of(&first, "voters").len(), 1, "voter list length");
    assert!(qa_upvote(&mut state, &second_id, "viewer-9"), "second question upvote accepted");
    let voter_value = match rows_of(&first, "voters").first().and_then(Value::as_str) {
        Some(value) => value.to_string(),
        None => String::new(),
    };
    if let Some(rx) = regex("^anon-[0-9a-z]+$", "voter pseudonym") {
        assert!(rx.is_match(&voter_value), "voter id is pseudonym");
    }
}

#[test]
fn qa_ordering_helpers_preserve_insertion_order() {
    let (state, first_id, second_id) = qa_state();
    let queue = qa_queue(&state);
    assert_eq!(ids_csv(&queue), format!("{first_id},{second_id}"), "queue order");
    assert!(qa_archive(&state).is_empty(), "archive empty for new questions");
    if let Some(queue0) = queue.first() {
        assert_eq!(field_num(queue0, "ts"), 100.0, "first timestamp order");
    } else {
        assert!(false, "first queued question present");
    }
    if let Some(queue1) = queue.get(1) {
        assert_eq!(field_num(queue1, "ts"), 200.0, "second timestamp order");
    } else {
        assert!(false, "second queued question present");
    }
    assert_eq!(
        json_string(&Value::Array(qa_queue(&state))),
        json_string(&Value::Array(qa_queue(&state))),
        "queue reproducible"
    );
}

#[test]
fn qa_moderation_moves_questions_through_buckets() {
    let (mut state, first_id, second_id) = qa_state();
    assert!(qa_moderate(&mut state, &second_id, "reject"), "reject works");
    assert!(qa_moderate(&mut state, &first_id, "approve"), "approve works");
    assert!(!qa_moderate(&mut state, &first_id, "unknown"), "unknown decision rejected");
    assert_eq!(qa_count(&state), 1, "rejected question not counted");
    assert!(qa_queue(&state).is_empty(), "queue emptied");
    assert_eq!(qa_approved(&state).len(), 1, "approved bucket has item");
    assert!(!qa_upvote(&mut state, &second_id, "viewer-3"), "rejected cannot be upvoted");
    assert!(!qa_answer(&mut state, &second_id, "answer"), "rejected cannot be answered");
    assert!(qa_answer(&mut state, &first_id, "answer"), "approved answer accepted");
    assert_eq!(qa_archive(&state).len(), 1, "answered archive has item");
    assert!(qa_get(&state, "missing-id").is_none(), "unknown id unresolved");
}

#[test]
fn static_gap_no_qa_votes_or_timestamp_ranking_helper_ships() {
    let src = suite("slides/modules/68_analytics_qa.js");
    forbid_text(&src, ".sort(", "sort helper absent — replace static gap with ranking tests");
    require_text(&src, "QA.queue", "shipped queue helper present");
    require_text(&src, "QA.filter", "shipped filter helper present");
}
