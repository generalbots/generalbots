use super::*;
use chrono::{TimeZone, Utc};

fn at(hour: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 1, hour, 0, 0).single().expect("timestamp")
}

#[test]
fn tags_are_trimmed_deduplicated_and_bounded() {
    let raw = vec![
        " billing ".to_string(),
        "Billing".to_string(),
        "".to_string(),
        "bug".to_string(),
    ];
    assert_eq!(normalize_tags(&raw), vec!["billing".to_string(), "bug".to_string()]);

    let many: Vec<String> = (0..30).map(|i| format!("tag-{i}")).collect();
    assert_eq!(normalize_tags(&many).len(), MAX_TAGS);
}

#[test]
fn dates_accept_rfc3339_dates_and_local_datetimes() {
    assert_eq!(parse_due_date("").expect("empty is clear"), None);
    assert_eq!(
        parse_due_date("2026-12-15").expect("date"),
        Some(
            Utc.with_ymd_and_hms(2026, 12, 15, 0, 0, 0)
                .single()
                .expect("instant")
        )
    );
    assert_eq!(
        parse_due_date("2026-12-15T09:30").expect("local datetime"),
        Some(
            Utc.with_ymd_and_hms(2026, 12, 15, 9, 30, 0)
                .single()
                .expect("instant")
        )
    );
    assert!(parse_due_date("2026-12-15T09:30:00Z").is_ok());
    assert_eq!(parse_due_date("tomorrow").expect_err("bad date").0, StatusCode::BAD_REQUEST);
}

#[test]
fn statuses_and_priorities_normalize_aliases_and_reject_unknown() {
    assert_eq!(normalize_status("in-progress").expect("alias"), "in_progress");
    assert_eq!(normalize_status("CLOSED").expect("case"), "closed");
    assert_eq!(normalize_status("bogus").expect_err("bad").0, StatusCode::BAD_REQUEST);
    assert_eq!(normalize_priority("critical").expect("alias"), "urgent");
    assert_eq!(normalize_priority("normal").expect("alias"), "medium");
    assert_eq!(normalize_priority("bogus").expect_err("bad").0, StatusCode::BAD_REQUEST);
}

#[test]
fn reopening_clears_terminal_timestamps_while_terminal_states_keep_them() {
    let now = at(12);
    assert_eq!(status_timestamps("resolved", now, None, None), (Some(now), None));
    assert_eq!(status_timestamps("closed", now, None, None), (Some(now), Some(now)));
    assert_eq!(
        status_timestamps("closed", now, Some(at(8)), None),
        (Some(at(8)), Some(now))
    );
    assert_eq!(status_timestamps("open", now, Some(at(8)), Some(at(9))), (None, None));
    assert_eq!(status_timestamps("pending", now, Some(at(8)), None), (None, None));
}

#[test]
fn attachments_require_safe_urls_names_and_bounds() {
    let empty = normalize_attachments(None).expect("empty");
    assert_eq!(empty, serde_json::json!([]));

    let valid = serde_json::json!([{
        "name": "notes.txt",
        "url": "data:text/plain;base64,aGVsbG8=",
        "content_type": "text/plain",
        "size": 5
    }]);
    let normalized = normalize_attachments(Some(&valid)).expect("valid");
    assert_eq!(normalized[0]["name"], "notes.txt");
    assert_eq!(normalized[0]["kind"], "file");

    let unsafe_url = serde_json::json!([{"name": "x", "url": "javascript:alert(1)"}]);
    assert_eq!(
        normalize_attachments(Some(&unsafe_url)).expect_err("unsafe").0,
        StatusCode::BAD_REQUEST
    );

    let no_name = serde_json::json!([{"name": "  ", "url": "https://example.com/a"}]);
    assert_eq!(
        normalize_attachments(Some(&no_name)).expect_err("name").0,
        StatusCode::BAD_REQUEST
    );

    let too_many: Vec<serde_json::Value> = (0..=MAX_COMMENT_ATTACHMENTS)
        .map(|i| serde_json::json!({"name": format!("f{i}"), "url": "https://example.com/f"}))
        .collect();
    assert_eq!(
        normalize_attachments(Some(&serde_json::json!(too_many)))
            .expect_err("too many")
            .0,
        StatusCode::BAD_REQUEST
    );

    let too_big = serde_json::json!([{
        "name": "big.bin",
        "url": "https://example.com/big",
        "size": MAX_ATTACHMENT_BYTES + 1
    }]);
    assert_eq!(
        normalize_attachments(Some(&too_big)).expect_err("size").0,
        StatusCode::BAD_REQUEST
    );
}

#[test]
fn kb_ids_are_deduplicated_in_order() {
    let first = Uuid::new_v4();
    let second = Uuid::new_v4();
    assert_eq!(normalize_kb_ids(&[first, second, first]), vec![first, second]);
}
