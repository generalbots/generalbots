//! #4427 — pure policy checks for ticket reply idempotency and SLA timing.
use super::*;
use chrono::{DateTime, TimeZone};

fn ts(hour: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 17, hour, 0, 0)
        .single()
        .expect("valid test timestamp")
}

fn ticket(created_at: DateTime<Utc>) -> SupportTicket {
    SupportTicket {
        id: Uuid::new_v4(),
        org_id: Uuid::nil(),
        bot_id: Uuid::nil(),
        ticket_number: "T-4427".to_string(),
        subject: "Reply clock".to_string(),
        description: None,
        status: "open".to_string(),
        priority: "medium".to_string(),
        category: None,
        source: "web".to_string(),
        requester_id: None,
        requester_email: None,
        requester_name: None,
        assignee_id: None,
        team_id: None,
        due_date: None,
        first_response_at: None,
        resolved_at: None,
        closed_at: None,
        satisfaction_rating: None,
        tags: Vec::new(),
        custom_fields: serde_json::Value::Null,
        created_at,
        updated_at: created_at,
        branch_id: Some(Uuid::new_v4()),
        record_type: "ticket".to_string(),
    }
}

#[test]
fn internal_note_leaves_first_response_unset_and_public_replies_set_it_once() {
    let base = ts(10);
    let mut state = ticket(base);

    let note = ticket_timestamps_for_comment(&state, ts(11), false, true);
    assert_eq!(note.0, None, "private note must not start the response clock");
    assert_eq!(note.1, ts(11), "private note still advances last update");

    let first = ticket_timestamps_for_comment(&state, ts(12), true, false);
    assert_eq!(first.0, Some(ts(12)), "first public reply sets first response");
    assert_eq!(first.1, ts(12));
    state.first_response_at = first.0;
    state.updated_at = first.1;

    let later = ticket_timestamps_for_comment(&state, ts(13), true, false);
    assert_eq!(later.0, Some(ts(12)), "first response timestamp stays stable");
    assert_eq!(later.1, ts(13), "later public reply advances only last update");
}

#[test]
fn unrelated_activity_is_private_and_never_a_public_response() {
    assert_eq!(activity_comment_flags("comment"), (false, true));
    for activity in ["note", "internal_note", "email", "ticket_created", ""] {
        assert_eq!(
            activity_comment_flags(activity),
            (true, false),
            "{activity:?} must stay internal and off the response clock"
        );
    }
    let state = ticket(ts(9));
    let (first, _) = ticket_timestamps_for_comment(&state, ts(14), true, true);
    assert_eq!(first, None, "an internal comment cannot start the clock");
}

#[test]
fn client_request_id_is_trimmed_bounded_and_rejects_unsafe_values() {
    assert_eq!(
        normalize_client_request_id(Some("  reply-1_a.b:c  ")).expect("normalizes"),
        Some("reply-1_a.b:c".to_string())
    );
    assert_eq!(
        normalize_client_request_id(Some("   ")).expect("blank is absent"),
        None
    );
    assert_eq!(normalize_client_request_id(None).expect("absent"), None);

    let long = "a".repeat(129);
    assert_eq!(
        normalize_client_request_id(Some(&long)).expect_err("too long").0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        normalize_client_request_id(Some("reply/../../etc")).expect_err("bad chars").0,
        StatusCode::BAD_REQUEST
    );
}

#[test]
fn idempotency_lookup_is_scoped_to_the_ticket_and_request_key() {
    let ticket_id = Uuid::new_v4();
    let key = "reply-ticket-4427";
    let sql = diesel::debug_query::<diesel::pg::Pg, _>(
        &scoped_ticket_comment_request(ticket_id, key).select(ticket_comments::all_columns),
    )
    .to_string();

    assert!(
        sql.contains("\"ticket_comments\".\"ticket_id\" = $1"),
        "retry lookup lost its ticket scope: {sql}"
    );
    assert!(
        sql.contains("\"ticket_comments\".\"client_request_id\" = $2"),
        "retry lookup lost its idempotency key predicate: {sql}"
    );
    assert!(
        sql.contains(&ticket_id.to_string()) && sql.contains(key),
        "ticket id and retry key must both be bind values: {sql}"
    );
}
