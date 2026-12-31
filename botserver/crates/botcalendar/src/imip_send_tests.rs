//! Sender resolution and MIME shape of an iMIP invitation (#3117).
//!
//! The transport is the platform's: these tests pin the precedence rules
//! (Vault → env) and the exact bytes of the calendar part, which is what makes
//! Gmail/Outlook offer Accept/Decline instead of showing an unnamed file.
use super::*;

fn event() -> CalendarEvent {
    CalendarEvent {
        id: Uuid::parse_str("3f2504e0-4f89-11d3-9a0c-0305e82c3301").expect("fixture uuid"),
        calendar_id: Uuid::new_v4(),
        title: "Quarterly review".to_string(),
        description: None,
        start_time: Utc
            .with_ymd_and_hms(2026, 9, 1, 9, 0, 0)
            .single()
            .expect("start"),
        end_time: Utc
            .with_ymd_and_hms(2026, 9, 1, 10, 0, 0)
            .single()
            .expect("end"),
        location: Some("Room 3".to_string()),
        attendees: vec!["ana@example.com".to_string(), "bo@example.com".to_string()],
        organizer: "owner@example.com".to_string(),
        sequence: 0,
        reminder_minutes: None,
        recurrence: None,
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

fn invite(method: ImipMethod) -> Invite {
    Invite::new(
        event(),
        Organizer::new("owner@example.com")
            .expect("organizer")
            .with_name(Some("Owner Name")),
        method,
        0,
        vec!["ana@example.com".to_string()],
        Utc.with_ymd_and_hms(2026, 8, 20, 12, 0, 0)
            .single()
            .expect("stamp"),
    )
}

#[test]
fn a_complete_configuration_is_accepted() {
    let decision = decide(
        "smtp.example.com",
        "587",
        "owner@example.com",
        "secret",
        "Owner <owner@example.com>",
        "",
    );

    match decision {
        SenderDecision::Configured(sender) => {
            assert_eq!(sender.host, "smtp.example.com");
            assert_eq!(sender.port, 587);
            assert_eq!(sender.tls, TlsMode::StartTls);
            assert_eq!(sender.username, "owner@example.com");
            assert_eq!(sender.from, "Owner <owner@example.com>");
        }
        SenderDecision::Missing(fields) => panic!("expected a configuration, missing {fields:?}"),
    }
}

#[test]
fn tls_follows_the_port_and_the_host() {
    let implicit = decide("smtp.example.com", "465", "", "", "a@b.com", "");
    let plain = decide("localhost", "1025", "", "", "a@b.com", "");
    let explicit = decide("smtp.example.com", "587", "", "", "a@b.com", "plain");

    assert!(matches!(
        implicit,
        SenderDecision::Configured(SenderConfig {
            tls: TlsMode::Implicit,
            ..
        })
    ));
    assert!(matches!(
        plain,
        SenderDecision::Configured(SenderConfig {
            tls: TlsMode::Plain,
            ..
        })
    ));
    assert!(matches!(
        explicit,
        SenderDecision::Configured(SenderConfig {
            tls: TlsMode::Plain,
            ..
        })
    ));
}

#[test]
fn a_blank_port_means_submission() {
    match decide("smtp.example.com", "", "", "", "a@b.com", "") {
        SenderDecision::Configured(sender) => assert_eq!(sender.port, 587),
        SenderDecision::Missing(fields) => panic!("unexpected missing {fields:?}"),
    }
}

#[test]
fn half_filled_settings_name_the_field_that_is_missing() {
    let no_password = decide("smtp.example.com", "587", "user", "", "a@b.com", "");
    assert_eq!(no_password.missing(), &["smtp_password"]);

    let no_from = decide("smtp.example.com", "587", "", "", "", "");
    assert_eq!(no_from.missing(), &["smtp_from"]);

    let bad_from = decide("smtp.example.com", "587", "", "", "not-an-address", "");
    assert_eq!(bad_from.missing(), &["smtp_from"]);

    let no_host = decide("", "587", "", "", "a@b.com", "");
    assert_eq!(no_host.missing(), &["smtp_host"]);
}

#[test]
fn the_calendar_part_is_named_and_typed_for_a_mail_client() {
    let message = build_message(&invite(ImipMethod::Request), "ana@example.com")
        .expect("message")
        .formatted();
    let raw = String::from_utf8_lossy(&message);

    assert!(raw.contains("multipart/mixed"), "{raw}");
    assert!(
        raw.contains("Content-Type: text/calendar; method=REQUEST; charset=utf-8\r\n"),
        "exact calendar content type missing:\n{raw}"
    );
    assert!(
        raw.contains("Content-Disposition: attachment; filename=\"invite.ics\""),
        "calendar part must be an invite.ics attachment:\n{raw}"
    );
    assert!(raw.contains("Subject: Invitation: Quarterly review"));
    assert!(raw.contains("To: ana@example.com"));
    assert!(raw.contains("owner@example.com"));
    assert!(raw.contains("Owner Name"));
}

#[test]
fn a_cancel_is_sent_with_method_cancel() {
    let message = build_message(&invite(ImipMethod::Cancel), "ana@example.com")
        .expect("message")
        .formatted();
    let raw = String::from_utf8_lossy(&message);

    assert!(
        raw.contains("Content-Type: text/calendar; method=CANCEL; charset=utf-8\r\n"),
        "{raw}"
    );
    assert!(raw.contains("Subject: Cancelled: Quarterly review"));
}

#[test]
fn an_invalid_recipient_is_rejected_instead_of_sent() {
    let error = build_message(&invite(ImipMethod::Request), "not-an-address")
        .expect_err("invalid recipient must be refused");
    assert!(error.contains("invalid recipient"), "{error}");
}
