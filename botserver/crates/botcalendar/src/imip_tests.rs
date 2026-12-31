//! iMIP serialization: the bytes a Gmail/Outlook guest receives must be a
//! valid RFC 5545 VCALENDAR carrying an RFC 5546 METHOD, a stable UID and a
//! monotonic SEQUENCE (issue #3117).
use super::*;

fn event(title: &str) -> CalendarEvent {
    CalendarEvent {
        id: Uuid::parse_str("3f2504e0-4f89-11d3-9a0c-0305e82c3301").expect("fixture uuid"),
        calendar_id: Uuid::parse_str("3f2504e0-4f89-11d3-9a0c-0305e82c3310").expect("calendar"),
        title: title.to_string(),
        description: Some("Numbers & plans".to_string()),
        start_time: Utc
            .with_ymd_and_hms(2026, 9, 1, 9, 0, 0)
            .single()
            .expect("start"),
        end_time: Utc
            .with_ymd_and_hms(2026, 9, 1, 10, 30, 0)
            .single()
            .expect("end"),
        location: Some("Room 3".to_string()),
        attendees: vec!["ana@example.com".to_string(), "bo@example.com".to_string()],
        organizer: "owner@example.com".to_string(),
        sequence: 0,
        reminder_minutes: Some(15),
        recurrence: Some("FREQ=WEEKLY;COUNT=4".to_string()),
        all_day: false,
        status: "confirmed".to_string(),
        color: None,
        visibility: default_event_visibility(),
        created_at: Utc::now(),
        updated_at: Utc::now(),
        recurrence_id: None,
        recurrence_original_start: None,
        timezone: None,
    }
}

fn organizer() -> Organizer {
    Organizer::new("owner@example.com")
        .expect("organizer")
        .with_name(Some("Owner Name"))
}

fn stamp() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 8, 20, 12, 0, 0)
        .single()
        .expect("stamp")
}

fn guests() -> Vec<String> {
    vec!["ana@example.com".to_string(), "bo@example.com".to_string()]
}

fn request_ical() -> String {
    build_ical(
        &event("Quarterly review"),
        &organizer(),
        ImipMethod::Request,
        0,
        &guests(),
        stamp(),
    )
}

/// RFC 5545 §3.1: content lines end in CRLF, never a bare LF.
fn assert_crlf_only(ical: &str) {
    assert!(!ical.is_empty(), "calendar must not be empty");
    let bytes = ical.as_bytes();
    for (index, byte) in bytes.iter().enumerate() {
        if *byte == b'\n' {
            assert!(
                index > 0 && bytes.get(index - 1) == Some(&b'\r'),
                "bare LF at byte {index}"
            );
        }
    }
    assert!(ical.ends_with("\r\n"), "calendar must end with CRLF");
}

#[test]
fn request_carries_every_field_a_client_needs() {
    let ical = request_ical();

    assert!(ical.starts_with("BEGIN:VCALENDAR\r\n"), "{ical}");
    assert!(ical.contains("VERSION:2.0\r\n"));
    assert!(ical.contains("PRODID:-//GeneralBots//Calendar//EN\r\n"));
    assert!(ical.contains("CALSCALE:GREGORIAN\r\n"));
    assert!(ical.contains("METHOD:REQUEST\r\n"));
    assert!(ical.contains("BEGIN:VEVENT\r\n"));
    assert!(ical.contains("UID:3f2504e0-4f89-11d3-9a0c-0305e82c3301\r\n"));
    assert!(ical.contains("DTSTAMP:20260820T120000Z\r\n"));
    assert!(ical.contains("DTSTART:20260901T090000Z\r\n"));
    assert!(ical.contains("DTEND:20260901T103000Z\r\n"));
    assert!(ical.contains("SEQUENCE:0\r\n"));
    assert!(ical.contains("SUMMARY:Quarterly review\r\n"));
    assert!(ical.contains("STATUS:CONFIRMED\r\n"));
    assert!(ical.contains("TRANSP:OPAQUE\r\n"));
    assert!(ical.contains("RRULE:FREQ=WEEKLY;COUNT=4\r\n"));
    assert!(ical.contains("ORGANIZER;CN=Owner Name:mailto:owner@example.com\r\n"));
    assert!(ical.contains("END:VEVENT\r\n"));
    assert!(ical.contains("END:VCALENDAR\r\n"));
    assert_crlf_only(&ical);
}

#[test]
fn attendees_are_rsvp_capable_and_all_listed() {
    let ical = request_ical();

    assert_eq!(ical.matches("ATTENDEE;").count(), 2, "{ical}");
    assert!(ical.contains("ROLE=REQ-PARTICIPANT"));
    assert!(ical.contains("PARTSTAT=NEEDS-ACTION"));
    assert!(ical.contains("RSVP=TRUE"));
    assert!(ical.contains("mailto:ana@ex"), "{ical}");
    assert!(ical.contains("mailto:bo@exa"), "{ical}");
}

#[test]
fn the_reminder_is_a_nested_valarm_component() {
    let ical = request_ical();

    assert!(ical.contains("BEGIN:VALARM\r\n"), "{ical}");
    assert!(ical.contains("ACTION:DISPLAY\r\n"));
    assert!(ical.contains("TRIGGER:-PT900S"), "{ical}");
    assert!(ical.contains("END:VALARM\r\n"));
    // The invalid top-level property this replaced (#3117): `VALARM:-PT15M`.
    assert!(
        !ical.contains("VALARM:-PT"),
        "VALARM must not be a top-level property"
    );
}

#[test]
fn a_cancel_carries_method_cancel_and_status_cancelled() {
    let ical = build_ical(
        &event("Quarterly review"),
        &organizer(),
        ImipMethod::Cancel,
        1,
        &guests(),
        stamp(),
    );

    assert!(ical.contains("METHOD:CANCEL\r\n"), "{ical}");
    assert!(ical.contains("STATUS:CANCELLED\r\n"));
    assert!(ical.contains("SEQUENCE:1\r\n"));
    assert!(ical.contains("RSVP=FALSE"));
    assert!(!ical.contains("BEGIN:VALARM"), "a cancel needs no alarm");
    assert_crlf_only(&ical);
}

#[test]
fn sequence_is_written_verbatim() {
    let ical = build_ical(
        &event("Quarterly review"),
        &organizer(),
        ImipMethod::Request,
        7,
        &guests(),
        stamp(),
    );

    assert!(ical.contains("SEQUENCE:7\r\n"));
}

#[test]
fn long_content_lines_are_folded_at_75_octets() {
    let long_title = "A".repeat(120);
    let mut long_event = event(&long_title);
    long_event.description = Some("z".repeat(120));

    let ical = build_ical(
        &long_event,
        &organizer(),
        ImipMethod::Request,
        0,
        &guests(),
        stamp(),
    );

    assert!(
        ical.contains("\r\n "),
        "expected a folded continuation line"
    );
    for line in ical.split("\r\n") {
        assert!(
            line.len() <= 76,
            "line exceeds 75 octets + CRLF: {} bytes",
            line.len()
        );
    }
    // Unfolding is what the receiving client does; the value must survive.
    let unfolded = ical.replace("\r\n ", "");
    assert!(unfolded.contains(&format!("SUMMARY:{long_title}")));
    assert_crlf_only(&ical);
}

#[test]
fn text_values_are_escaped() {
    let mut special = event("Planning, review; Q3");
    special.description = Some("Line one\nLine two".to_string());
    special.location = Some("Room 3; floor 2".to_string());

    let ical = build_ical(
        &special,
        &organizer(),
        ImipMethod::Request,
        0,
        &guests(),
        stamp(),
    );

    assert!(
        ical.contains("SUMMARY:Planning\\, review\\; Q3\r\n"),
        "{ical}"
    );
    assert!(ical.contains("DESCRIPTION:Line one\\nLine two\r\n"));
    assert!(ical.contains("LOCATION:Room 3\\; floor 2\r\n"));
}

#[test]
fn no_reminder_means_no_valarm() {
    let mut plain = event("Quarterly review");
    plain.reminder_minutes = None;

    let ical = build_ical(
        &plain,
        &organizer(),
        ImipMethod::Request,
        0,
        &guests(),
        stamp(),
    );

    assert!(!ical.contains("BEGIN:VALARM"), "{ical}");
}

#[test]
fn a_guest_list_is_deduplicated_validated_and_capped() {
    let raw: Vec<String> = vec![
        " Ana@Example.com ".to_string(),
        "ana@example.com".to_string(),
        "not-an-address".to_string(),
        "owner@example.com".to_string(),
        "bo@example.com".to_string(),
    ];

    assert_eq!(
        normalize_guests(&raw, "owner@example.com"),
        vec!["ana@example.com".to_string(), "bo@example.com".to_string()]
    );

    let many: Vec<String> = (0..(MAX_GUESTS + 5))
        .map(|index| format!("guest{index}@example.com"))
        .collect();
    assert_eq!(normalize_guests(&many, "").len(), MAX_GUESTS);
}

#[test]
fn the_organizer_parser_accepts_the_three_header_shapes() {
    let named = Organizer::from_header("Owner Name <owner@example.com>").expect("named");
    assert_eq!(named.email, "owner@example.com");
    assert_eq!(named.name.as_deref(), Some("Owner Name"));
    assert_eq!(named.display(), "Owner Name <owner@example.com>");

    let bracketed = Organizer::from_header("<owner@example.com>").expect("bracketed");
    assert_eq!(bracketed.email, "owner@example.com");
    // No display name in the header: the local part is the CN fallback.
    assert_eq!(bracketed.name.as_deref(), Some("owner"));

    let bare = Organizer::from_header("owner@example.com").expect("bare");
    assert_eq!(bare.display(), "owner <owner@example.com>");

    // The literal the event form used to post is not an address.
    assert!(Organizer::from_header("user").is_none());
}

#[test]
fn sequence_and_organizer_stay_in_the_event_metadata() {
    let mut metadata = serde_json::json!({});
    stamp_metadata(&mut metadata, 3, Some("Owner@Example.com"));

    assert_eq!(sequence_from_metadata(&metadata), 3);
    assert_eq!(
        organizer_from_metadata(&metadata).as_deref(),
        Some("owner@example.com")
    );

    // A malformed metadata column is replaced, not dropped on the floor.
    let mut broken = serde_json::json!("not-an-object");
    stamp_metadata(&mut broken, 1, None);
    assert_eq!(sequence_from_metadata(&broken), 1);
    assert_eq!(organizer_from_metadata(&broken), None);
}

#[test]
fn an_invite_summarizes_itself_for_the_mail_body() {
    let invite = Invite::new(
        event("Quarterly review"),
        organizer(),
        ImipMethod::Request,
        2,
        guests(),
        stamp(),
    );

    assert_eq!(invite.subject(), "Invitation: Quarterly review");
    assert_eq!(
        invite.mime_type(),
        "text/calendar; method=REQUEST; charset=utf-8"
    );
    assert_eq!(invite.filename(), "invite.ics");
    assert!(invite
        .body()
        .contains("When: 2026-09-01 09:00 - 2026-09-01 10:30 (UTC)"));
    assert!(invite.body().contains("Location: Room 3"));
    assert!(invite.body().contains("accept or decline"));
}
