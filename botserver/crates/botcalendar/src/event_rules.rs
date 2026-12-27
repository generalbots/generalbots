//! Pure input rules for event writes and the JSON response shape shared by
//! create/update. Keeping them here makes validation testable without a
//! database and keeps `handlers/events.rs` inside the suite size limit.
use super::*;

pub(crate) fn validate_event(
    title: &str,
    start_time: DateTime<Utc>,
    end_time: DateTime<Utc>,
) -> Result<(), StatusCode> {
    if title.trim().is_empty() || end_time <= start_time {
        return Err(StatusCode::BAD_REQUEST);
    }
    Ok(())
}

pub(crate) fn reminder_value(minutes: Option<i32>) -> serde_json::Value {
    match minutes.filter(|value| *value > 0) {
        Some(minutes) => {
            serde_json::json!([{ "minutes_before": minutes, "type": "notification" }])
        }
        None => serde_json::json!([]),
    }
}

/// Serializes an event and, when the organizer asked to send, the delivery
/// report. Flattening keeps every existing event field at the top level, so a
/// client that only reads the event is unaffected.
pub(crate) fn event_json_with_delivery(
    event: &CalendarEvent,
    delivery: Option<NotifyResult>,
) -> serde_json::Value {
    let mut body = match serde_json::to_value(event) {
        Ok(value) => value,
        Err(error) => {
            log::warn!("calendar: could not serialize event {}: {error}", event.id);
            serde_json::json!({})
        }
    };
    if let Some(report) = delivery {
        if let Some(object) = body.as_object_mut() {
            object.insert(
                "delivery".to_string(),
                serde_json::to_value(report).unwrap_or(serde_json::Value::Null),
            );
        }
    }
    body
}

#[cfg(test)]
mod event_rule_tests {
    use super::*;

    fn at(hour: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 14, hour, 0, 0)
            .single()
            .unwrap_or_else(Utc::now)
    }

    #[test]
    fn event_requires_a_title_and_a_positive_span() {
        assert!(validate_event("", at(9), at(10)).is_err());
        assert!(validate_event("   ", at(9), at(10)).is_err());
        assert!(validate_event("Standup", at(10), at(10)).is_err());
        assert!(validate_event("Standup", at(10), at(9)).is_err());
        assert!(validate_event("Standup", at(9), at(10)).is_ok());
    }

    #[test]
    fn reminders_serialize_only_positive_minutes() {
        assert_eq!(reminder_value(None), serde_json::json!([]));
        assert_eq!(reminder_value(Some(0)), serde_json::json!([]));
        assert_eq!(reminder_value(Some(-5)), serde_json::json!([]));
        assert_eq!(
            reminder_value(Some(30)),
            serde_json::json!([{ "minutes_before": 30, "type": "notification" }])
        );
    }
}
