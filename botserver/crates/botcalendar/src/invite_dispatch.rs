//! Glue between the event handlers and iMIP delivery (#3117).
//!
//! Keeps `handlers/events.rs` readable: resolving the organizer, deciding
//! whether an edit is material and firing the background delivery all live
//! here, so the CRUD handlers only say *what* changed.

use super::*;

/// Organizer address of the authenticated caller (JWT claim, then the suite
/// session cookie). `None` when neither resolves — the delivery path then
/// falls back to the mailbox's own `smtp_from`, never to a UUID.
pub(crate) fn organizer_from_headers(headers: &axum::http::HeaderMap) -> Option<Organizer> {
    botsecurity_core::tenant::email_from_claims(headers)
        .or_else(|| session_email(headers))
        .as_deref()
        .and_then(Organizer::new)
}

/// Organizer for an event that is already stored: the address recorded in its
/// metadata wins, then the caller, then (at delivery time) the mailbox.
pub(crate) fn organizer_for_event(
    headers: &axum::http::HeaderMap,
    event: &CalendarEvent,
) -> Option<Organizer> {
    Organizer::new(&event.organizer).or_else(|| organizer_from_headers(headers))
}

/// Organizer posted by the event form. The form used to send the literal
/// `"user"`; anything that is not a real address is ignored in favour of the
/// authenticated caller.
pub(crate) fn organizer_for_input(raw: &str, headers: &axum::http::HeaderMap) -> Option<Organizer> {
    Organizer::new(raw).or_else(|| organizer_from_headers(headers))
}

/// Whether these changes must reach the guests as a new `SEQUENCE`.
pub(crate) fn material_change(before: &CalendarEventRecord, input: &CalendarEventInput) -> bool {
    before.title != input.title
        || trimmed(before.description.as_deref()) != trimmed(input.description.as_deref())
        || trimmed(before.location.as_deref()) != trimmed(input.location.as_deref())
        || before.start_time != input.start_time
        || before.end_time != input.end_time
        || before.all_day != input.all_day
        || trimmed(before.recurrence_rule.as_deref()) != trimmed(input.recurrence.as_deref())
        || attendee_keys(&before.attendees) != normalized_emails(&input.attendees)
}

fn trimmed(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|value| !value.is_empty())
}

/// Valid, lowercased, de-duplicated and sorted — so reordering the guest list
/// alone is not a material change.
pub(crate) fn normalized_emails(raw: &[String]) -> Vec<String> {
    let mut emails: Vec<String> = raw
        .iter()
        .map(|value| value.trim().to_ascii_lowercase())
        .filter(|value| valid_email(value))
        .collect();
    emails.sort();
    emails.dedup();
    emails
}

fn attendee_keys(value: &serde_json::Value) -> Vec<String> {
    match serde_json::from_value::<Vec<String>>(value.clone()) {
        Ok(raw) => normalized_emails(&raw),
        Err(error) => {
            log::warn!("Calendar attendees column is not a string list: {error}");
            Vec::new()
        }
    }
}

/// Builds the draft for one method/sequence from an event.
pub(crate) fn invite_draft(
    event: &CalendarEvent,
    organizer: Option<Organizer>,
    method: ImipMethod,
    sequence: u32,
    stamp: DateTime<Utc>,
) -> InviteDraft {
    InviteDraft::new(
        event.clone(),
        organizer,
        method,
        sequence,
        &event.attendees,
        stamp,
    )
}

/// Whether an iMIP message leaves the server for this change (#3463).
///
/// The console asks the organizer first and then says `"always"`; any other
/// value — including a request that predates the field — performs the change
/// with zero e-mail. Sending invitations is never a silent side effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NotifyPolicy {
    Never,
    Always,
}

pub(crate) fn notify_policy(raw: Option<&str>) -> NotifyPolicy {
    match raw.map(|value| value.trim().to_ascii_lowercase()) {
        Some(value) if value == "always" || value == "send" || value == "true" => {
            NotifyPolicy::Always
        }
        _ => NotifyPolicy::Never,
    }
}

/// Delivers now and returns the per-recipient report, so the console can show
/// "sent / failed" instead of a fire-and-forget background task (#3463).
pub(crate) async fn deliver_invites(
    draft: InviteDraft,
    bot_id: Uuid,
    context: &'static str,
) -> Option<NotifyResult> {
    let event_id = draft.event.id;
    let method = draft.method.as_str().to_string();
    let sequence = draft.sequence;
    if draft.guests.is_empty() {
        return None;
    }
    let report = imip_send::deliver(&draft, bot_id).await;
    log::info!(
        "Calendar {context} for event {event_id}: sent {} failed {} guests {} reason {:?}",
        report.sent,
        report.failed,
        report.guests,
        report.reason
    );
    Some(NotifyResult {
        event_id,
        method,
        sequence,
        sent: report.sent,
        failed: report.failed,
        guests: report.guests,
        reason: report.reason,
        missing: report.missing.into_iter().map(str::to_string).collect(),
    })
}

#[cfg(test)]
mod invite_dispatch_tests {
    use super::*;

    fn record() -> CalendarEventRecord {
        CalendarEventRecord {
            id: Uuid::new_v4(),
            org_id: Uuid::nil(),
            bot_id: Uuid::nil(),
            branch_id: Uuid::nil(),
            calendar_id: Uuid::new_v4(),
            owner_id: Uuid::nil(),
            title: "Board meeting".to_string(),
            description: Some("Quarterly".to_string()),
            location: Some("Room 3".to_string()),
            start_time: Utc
                .with_ymd_and_hms(2026, 9, 1, 9, 0, 0)
                .single()
                .unwrap_or_else(Utc::now),
            end_time: Utc
                .with_ymd_and_hms(2026, 9, 1, 10, 0, 0)
                .single()
                .unwrap_or_else(Utc::now),
            all_day: false,
            recurrence_rule: None,
            recurrence_id: None,
            color: None,
            status: "confirmed".to_string(),
            visibility: "default".to_string(),
            busy_status: "busy".to_string(),
            reminders: serde_json::json!([]),
            attendees: serde_json::json!(["ana@example.com", "bo@example.com"]),
            conference_data: None,
            metadata: serde_json::json!({}),
            created_at: Utc::now(),
            updated_at: Utc::now(),
            timezone: None,
            recurrence_original_start: None,
        }
    }

    fn input(title: &str, attendees: &[&str]) -> CalendarEventInput {
        CalendarEventInput {
            calendar_id: None,
            title: title.to_string(),
            description: Some("Quarterly".to_string()),
            start_time: Utc
                .with_ymd_and_hms(2026, 9, 1, 9, 0, 0)
                .single()
                .unwrap_or_else(Utc::now),
            end_time: Utc
                .with_ymd_and_hms(2026, 9, 1, 10, 0, 0)
                .single()
                .unwrap_or_else(Utc::now),
            location: Some("Room 3".to_string()),
            attendees: attendees.iter().map(|value| value.to_string()).collect(),
            organizer: String::new(),
            reminder_minutes: None,
            recurrence: None,
            all_day: false,
            notify: None,
            resource_id: None,
            recurrence_scope: None,
            recurrence_original_start: None,
            timezone: None,
            visibility: None,
        }
    }

    #[test]
    fn only_an_explicit_always_sends_mail() {
        assert_eq!(notify_policy(None), NotifyPolicy::Never);
        assert_eq!(notify_policy(Some("ask")), NotifyPolicy::Never);
        assert_eq!(notify_policy(Some("never")), NotifyPolicy::Never);
        assert_eq!(notify_policy(Some("ALWAYS")), NotifyPolicy::Always);
    }

    #[test]
    fn an_unchanged_form_is_not_a_material_change() {
        assert!(!material_change(
            &record(),
            &input("Board meeting", &["ana@example.com", "bo@example.com"])
        ));
    }

    #[test]
    fn reordering_the_same_guests_is_not_a_material_change() {
        assert!(!material_change(
            &record(),
            &input("Board meeting", &["BO@example.com", "ana@example.com"])
        ));
    }

    #[test]
    fn a_new_title_or_a_new_guest_is_a_material_change() {
        assert!(material_change(
            &record(),
            &input(
                "Board meeting (moved)",
                &["ana@example.com", "bo@example.com"]
            )
        ));
        assert!(material_change(
            &record(),
            &input(
                "Board meeting",
                &["ana@example.com", "bo@example.com", "cy@example.com"]
            )
        ));
    }

    #[test]
    fn a_different_start_time_is_a_material_change() {
        let mut moved = input("Board meeting", &["ana@example.com", "bo@example.com"]);
        moved.start_time = Utc
            .with_ymd_and_hms(2026, 9, 1, 11, 0, 0)
            .single()
            .unwrap_or_else(Utc::now);

        assert!(material_change(&record(), &moved));
    }
}
