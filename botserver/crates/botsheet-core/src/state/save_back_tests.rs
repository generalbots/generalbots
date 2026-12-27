//! #3272 — policy, journal and typed-state unit tests.

use super::*;

#[test]
fn backoff_doubles_and_is_capped() {
    let policy = SaveBackPolicy {
        max_attempts: 5,
        base_delay_ms: 500,
        max_delay_ms: 2_000,
        attempt_timeout: Duration::from_secs(1),
    };
    assert_eq!(policy.delay_ms(1), 500);
    assert_eq!(policy.delay_ms(2), 1_000);
    assert_eq!(policy.delay_ms(3), 2_000);
    assert_eq!(policy.delay_ms(9), 2_000, "the delay never exceeds the cap");
}

#[test]
fn only_transport_failures_are_retryable() {
    assert!(SaveBackCode::StorageFailed.is_retryable());
    assert!(SaveBackCode::TimedOut.is_retryable());
    for code in [
        SaveBackCode::WriteDenied,
        SaveBackCode::ProduceFailed,
        SaveBackCode::LinkRevokeFailed,
        SaveBackCode::Conflict,
        SaveBackCode::RetryExhausted,
    ] {
        assert!(
            !code.is_retryable(),
            "{} must not be retried",
            code.as_str()
        );
    }
    assert_eq!(SaveBackCode::Conflict.as_str(), "conflict");
}

#[test]
fn older_pending_records_without_identity_fields_still_deserialize() {
    let old = r#"{
        "sheet_id":"s1",
        "owner_id":"alice",
        "bucket":"gbo",
        "path":"drive/budget.xlsx",
        "code":"storage_failed",
        "attempts":1,
        "terminal":false,
        "updated_at":"2026-12-23T12:00:00Z"
    }"#;
    let record: PendingWriteRecord = serde_json::from_str(old).expect("old marker");
    assert!(record.source_revision.is_none());
    assert!(record.operation_id.is_none());
    assert!(!record.target_in_place);
    let encoded = serde_json::to_value(&record).expect("serialize");
    assert_eq!(encoded["sheet_id"], "s1");
}

#[test]
fn the_state_round_trips_as_a_tagged_object() {
    let state = SaveBackState::PendingRetry {
        code: SaveBackCode::StorageFailed,
        attempts: 2,
        next_retry_in_ms: 1_000,
        path: "drive/budget.xlsx".to_string(),
    };
    let json = serde_json::to_value(&state).expect("serialize");
    assert_eq!(json["state"], "pending_retry");
    assert_eq!(json["code"], "storage_failed");
    assert_eq!(json["attempts"], 2);
    let back: SaveBackState = serde_json::from_value(json).expect("deserialize");
    assert_eq!(back, state);
}

#[test]
fn a_clean_save_keeps_the_existing_message() {
    assert_eq!(SaveBackState::NoTarget.message_suffix(), None);
    assert_eq!(SaveBackState::ok(1, "a.xlsx", true).message_suffix(), None);
    assert_eq!(SaveBackState::NoTarget.response_code(), None);
}

#[test]
fn a_failed_write_names_its_code_and_retry_state() {
    let pending = SaveBackState::PendingRetry {
        code: SaveBackCode::StorageFailed,
        attempts: 1,
        next_retry_in_ms: 500,
        path: "drive/budget.xlsx".to_string(),
    };
    let message = pending.message_suffix().expect("pending names the retry");
    assert!(message.contains("storage_failed"), "{message}");
    assert!(message.contains("attempt 1"), "{message}");
    assert_eq!(pending.response_code(), Some("sheet_write_back_pending"));
    assert!(pending.is_pending());
    assert!(!pending.is_ok());

    let failed = SaveBackState::Failed {
        code: SaveBackCode::RetryExhausted,
        attempts: 4,
        path: "drive/budget.xlsx".to_string(),
    };
    assert!(failed
        .message_suffix()
        .expect("failed names the code")
        .contains("retry_exhausted"));
    assert_eq!(failed.response_code(), Some("sheet_write_back_failed"));
    assert!(failed.is_failed());
}

#[test]
fn the_marker_key_stays_inside_the_workbook_prefix() {
    assert_eq!(
        SaveBackJournal::marker_key("alice", "s1"),
        "users/alice/sheets/s1.pending-write"
    );
}
