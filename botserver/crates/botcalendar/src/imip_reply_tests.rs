//! Inbound iMIP reply parsing (#3117): a guest who accepts in Gmail/Outlook
//! sends a `METHOD:REPLY` VEVENT, and only its PARTSTAT may move the attendee
//! row — never the email's text.
use super::*;

const UID: &str = "3f2504e0-4f89-11d3-9a0c-0305e82c3301";

fn reply_ical(method: &str, partstat: &str, extra: &str) -> String {
    format!(
        "BEGIN:VCALENDAR\r\n\
         VERSION:2.0\r\n\
         PRODID:-//Test//EN\r\n\
         METHOD:{method}\r\n\
         BEGIN:VEVENT\r\n\
         UID:{UID}\r\n\
         DTSTAMP:20260821T080000Z\r\n\
         SEQUENCE:1\r\n\
         ATTENDEE;CN=Ana Silva;PARTSTAT={partstat}:mailto:ANA@Example.com\r\n\
         {extra}\
         END:VEVENT\r\n\
         END:VCALENDAR\r\n"
    )
}

#[test]
fn an_accepted_reply_is_parsed_with_comment_and_timestamp() {
    let reply = parse_calendar_reply(&reply_ical(
        "REPLY",
        "ACCEPTED",
        "COMMENT:See you there\r\n",
    ))
    .expect("reply");

    assert_eq!(reply.method, "REPLY");
    assert_eq!(reply.uid, UID);
    assert_eq!(reply.attendee_email, "ana@example.com");
    assert_eq!(reply.attendee_name.as_deref(), Some("Ana Silva"));
    assert_eq!(reply.partstat.as_deref(), Some("ACCEPTED"));
    assert_eq!(reply.comment.as_deref(), Some("See you there"));
    assert_eq!(reply.sequence, Some(1));
    assert_eq!(
        reply.stamp,
        Some(
            Utc.with_ymd_and_hms(2026, 8, 21, 8, 0, 0)
                .single()
                .expect("stamp")
        )
    );
}

#[test]
fn declined_and_tentative_replies_map_to_rows() {
    let declined = parse_calendar_reply(&reply_ical("REPLY", "DECLINED", "")).expect("declined");
    let tentative = parse_calendar_reply(&reply_ical("REPLY", "TENTATIVE", "")).expect("tentative");

    assert_eq!(
        partstat_to_status(declined.partstat.as_deref()),
        Some("declined")
    );
    assert_eq!(
        partstat_to_status(tentative.partstat.as_deref()),
        Some("tentative")
    );
}

#[test]
fn partstat_mapping_covers_every_answer_the_ui_shows() {
    assert_eq!(partstat_to_status(Some("ACCEPTED")), Some("accepted"));
    assert_eq!(partstat_to_status(Some("accepted")), Some("accepted"));
    assert_eq!(partstat_to_status(Some("DECLINED")), Some("declined"));
    assert_eq!(partstat_to_status(Some("TENTATIVE")), Some("tentative"));
    assert_eq!(partstat_to_status(Some("NEEDS-ACTION")), Some("pending"));
    assert_eq!(partstat_to_status(Some("DELEGATED")), Some("pending"));
    assert_eq!(partstat_to_status(None), Some("pending"));
    assert_eq!(partstat_to_status(Some("NONSENSE")), None);
}

#[test]
fn the_aggregate_answer_comes_from_the_rows_only() {
    assert_eq!(aggregate_status(&[]), None);
    assert_eq!(
        aggregate_status(&["accepted", "declined"]),
        Some("confirmed")
    );
    assert_eq!(
        aggregate_status(&["tentative", "declined"]),
        Some("tentative")
    );
    assert_eq!(aggregate_status(&["declined"]), Some("cancelled"));
    assert_eq!(
        aggregate_status(&["pending", "accepted"]),
        Some("confirmed")
    );
}

#[test]
fn an_incoming_request_is_not_applied_as_an_answer() {
    let error = parse_calendar_reply(&reply_ical("REQUEST", "NEEDS-ACTION", ""))
        .expect_err("a REQUEST is another organizer's invitation");

    assert_eq!(error, ReplyError::UnsupportedMethod("REQUEST".to_string()));
    assert!(error.reason().contains("unsupported METHOD"));
}

#[test]
fn a_part_without_method_or_event_is_rejected() {
    let no_method = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nUID:x\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
    assert_eq!(
        parse_calendar_reply(no_method),
        Err(ReplyError::MissingField("METHOD"))
    );

    let no_event = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nMETHOD:REPLY\r\nEND:VCALENDAR\r\n";
    assert_eq!(parse_calendar_reply(no_event), Err(ReplyError::NoEvent));

    assert_eq!(
        parse_calendar_reply("not a calendar"),
        Err(ReplyError::NotACalendar)
    );
}

#[test]
fn a_reply_without_attendee_is_rejected() {
    let ical = format!(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nMETHOD:REPLY\r\n\
         BEGIN:VEVENT\r\nUID:{UID}\r\nDTSTAMP:20260821T080000Z\r\n\
         END:VEVENT\r\nEND:VCALENDAR\r\n"
    );

    assert_eq!(
        parse_calendar_reply(&ical),
        Err(ReplyError::MissingField("ATTENDEE"))
    );
}

/// A real inbox part: multipart/mixed wrapping a multipart/alternative, which
/// is how Gmail and Outlook attach the reply.
fn raw_message(ics: &str) -> Vec<u8> {
    format!(
        "From: Ana Silva <ana@example.com>\r\n\
         To: owner@example.com\r\n\
         Subject: Accepted: Quarterly review\r\n\
         MIME-Version: 1.0\r\n\
         Content-Type: multipart/mixed; boundary=\"outer\"\r\n\
         \r\n\
         --outer\r\n\
         Content-Type: multipart/alternative; boundary=\"inner\"\r\n\
         \r\n\
         --inner\r\n\
         Content-Type: text/plain; charset=utf-8\r\n\
         \r\n\
         Ana has accepted the meeting.\r\n\
         --inner\r\n\
         Content-Type: text/calendar; method=REPLY; charset=utf-8\r\n\
         Content-Disposition: attachment; filename=\"invite.ics\"\r\n\
         \r\n\
         {ics}\
         --inner--\r\n\
         --outer--\r\n"
    )
    .into_bytes()
}

#[test]
fn the_calendar_part_is_found_inside_a_nested_multipart_message() {
    let parts = extract_calendar_parts(&raw_message(&reply_ical("REPLY", "ACCEPTED", "")));

    assert_eq!(parts.len(), 1, "exactly one calendar part expected");
    let reply = parse_calendar_reply(&parts[0]).expect("reply from the MIME part");
    assert_eq!(reply.uid, UID);
    assert_eq!(
        partstat_to_status(reply.partstat.as_deref()),
        Some("accepted")
    );
}

#[test]
fn a_message_without_a_calendar_part_yields_nothing() {
    let raw = b"From: ana@example.com\r\nSubject: hi\r\n\r\nJust a note.\r\n";
    assert!(extract_calendar_parts(raw).is_empty());
    assert!(extract_calendar_parts(b"").is_empty());
}
