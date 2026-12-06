use super::*;
use crate::admission::policy::WorkClass;

#[test]
fn a_refusal_survives_the_wire_round_trip() {
    let refusal = AdmissionRefusal::new(
        WorkClass::Interactive,
        RefusalReason::QueueFull,
        3,
        5_000,
    );
    let wire = refusal.to_wire();
    assert!(wire.starts_with(BUSY_CODE));
    let decoded = AdmissionRefusal::parse(&wire);
    assert_eq!(decoded, Some(refusal));
}

#[test]
fn a_refusal_inside_a_prefixed_error_is_decoded() {
    let refusal = AdmissionRefusal::new(
        WorkClass::Agent,
        RefusalReason::WaitTimeout,
        0,
        5_000,
    );
    let error = format!("LLM error: {refusal}");
    assert_eq!(AdmissionRefusal::parse(&error), Some(refusal));
}

#[test]
fn other_errors_are_not_refusals() {
    assert_eq!(AdmissionRefusal::parse("connection refused"), None);
    assert_eq!(AdmissionRefusal::parse("local_llm_busy:"), None);
    assert_eq!(AdmissionRefusal::parse("local_llm_busy:{not json}"), None);
    assert_eq!(
        AdmissionRefusal::parse("local_llm_busy:{\"reason\":\"unknown\"}"),
        None
    );
}

#[test]
fn the_reason_selects_the_http_status() {
    assert_eq!(RefusalReason::QueueFull.http_status(), 429);
    assert_eq!(RefusalReason::WaitTimeout.http_status(), 503);
    assert_eq!(RefusalReason::from_code("queue_full"), Some(RefusalReason::QueueFull));
    assert_eq!(RefusalReason::from_code("wait_timeout"), Some(RefusalReason::WaitTimeout));
    assert_eq!(RefusalReason::from_code("other"), None);
}

#[test]
fn client_params_carry_the_reason_and_the_queue_depth() {
    let refusal = AdmissionRefusal::new(
        WorkClass::Interactive,
        RefusalReason::QueueFull,
        7,
        5_000,
    );
    let params = refusal.client_params();
    assert_eq!(params["reason"], "queue_full");
    assert_eq!(params["class"], "interactive");
    assert_eq!(params["queue_depth"], 7);
    assert_eq!(params["retry_after_ms"], 5_000);
    assert_eq!(refusal.http_status(), 429);
    assert!(!refusal.english_message().is_empty());
}
