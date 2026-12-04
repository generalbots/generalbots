//! The mail-side hook of #3117: a `METHOD:REPLY` part must reach the calendar
//! reply parser, anything else must be skipped, and a broken part must only be
//! logged. No database and no mailbox is involved — these exercise the pure
//! classification the sync worker feeds its stored messages through.
use super::*;
use botcalendar::extract_calendar_parts;

const UID: &str = "3f2504e0-4f89-11d3-9a0c-0305e82c3301";

fn ical(method: &str, partstat: &str) -> String {
    format!(
        "BEGIN:VCALENDAR\r\n\
         VERSION:2.0\r\n\
         PRODID:-//Test//EN\r\n\
         METHOD:{method}\r\n\
         BEGIN:VEVENT\r\n\
         UID:{UID}\r\n\
         DTSTAMP:20260821T080000Z\r\n\
         SEQUENCE:1\r\n\
         ATTENDEE;CN=Ana Silva;PARTSTAT={partstat}:mailto:ana@example.com\r\n\
         END:VEVENT\r\n\
         END:VCALENDAR\r\n"
    )
}

/// A stored inbox message: multipart/alternative wrapping the calendar part,
/// the shape Gmail and Outlook produce for an answer.
fn raw_message(part: &str) -> Vec<u8> {
    format!(
        "From: Ana Silva <ana@example.com>\r\n\
         To: owner@example.com\r\n\
         Subject: Accepted: Quarterly review\r\n\
         Message-ID: <reply-1@example.com>\r\n\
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
         {part}\
         --inner--\r\n\
         --outer--\r\n"
    )
    .into_bytes()
}

#[test]
fn a_reply_part_is_handed_to_the_ingest_hook() {
    let raw = raw_message(&ical("REPLY", "ACCEPTED"));
    let parts = classify_calendar_parts(&raw);

    assert_eq!(parts.len(), 1, "one calendar part expected");
    let CalendarPart::Reply(reply) = &parts[0] else {
        panic!("a METHOD:REPLY part must be classified as a reply: {parts:?}");
    };
    assert_eq!(reply.uid, UID);
    assert_eq!(reply.attendee_email, "ana@example.com");
    assert_eq!(reply.partstat.as_deref(), Some("ACCEPTED"));
}

#[test]
fn a_non_reply_calendar_part_is_ignored() {
    let raw = raw_message(&ical("REQUEST", "NEEDS-ACTION"));
    let parts = classify_calendar_parts(&raw);

    assert_eq!(parts.len(), 1);
    match &parts[0] {
        CalendarPart::Ignored { reason } => {
            assert!(
                reason.contains("unsupported METHOD REQUEST"),
                "unexpected reason: {reason}"
            );
        }
        CalendarPart::Reply(_) => panic!("a REQUEST must never be applied as an answer"),
    }
}

#[test]
fn a_malformed_calendar_part_only_logs() {
    let raw = raw_message("this is not a VCALENDAR at all");
    let parts = classify_calendar_parts(&raw);

    assert_eq!(parts.len(), 1);
    match &parts[0] {
        CalendarPart::Ignored { reason } => {
            assert!(reason.contains("VCALENDAR"), "unexpected reason: {reason}");
        }
        CalendarPart::Reply(_) => panic!("a malformed part must not reach the reply parser"),
    }
}

#[test]
fn a_message_without_a_calendar_part_yields_no_reply() {
    let raw = b"From: ana@example.com\r\nSubject: hi\r\n\r\nJust a note.\r\n";

    assert!(classify_calendar_parts(raw).is_empty());
    assert!(classify_calendar_parts(b"").is_empty());
    assert!(extract_calendar_parts(raw).is_empty());
}

#[test]
fn the_mime_walk_finds_a_calendar_part_before_reading_the_message() {
    let message = raw_message(&ical("REPLY", "DECLINED"));
    let parsed = mailparse::parse_mail(&message).expect("the fixture is a valid MIME message");
    assert!(has_calendar_part(&parsed));

    let plain = mailparse::parse_mail(b"From: ana@example.com\r\n\r\nhi\r\n")
        .expect("plain message parses");
    assert!(!has_calendar_part(&plain));
}
