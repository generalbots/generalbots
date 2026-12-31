use super::*;
use icalendar::Alarm;

impl CalendarEvent {
    pub fn to_ical(&self) -> IcalEvent {
        let mut event = IcalEvent::new();
        event.uid(&self.id.to_string());
        event.summary(&self.title);
        event.starts(self.start_time);
        event.ends(self.end_time);

        if let Some(ref desc) = self.description {
            event.description(desc);
        }
        if let Some(ref loc) = self.location {
            event.location(loc);
        }

        // The organizer must be an address; a UUID (the old `owner_id`) or the
        // literal `"user"` produced a CAL-ADDRESS no client can reply to.
        if valid_email(&self.organizer) {
            event.add_property("ORGANIZER", format!("mailto:{}", self.organizer));
        }

        // ATTENDEE is a multi-valued property: `add_property` overwrites the
        // previous value, so an event with two guests exported only the last
        // one. `append_multi_property` keeps every guest in the .ics file.
        for attendee in &self.attendees {
            event.add_multi_property("ATTENDEE", &format!("mailto:{attendee}"));
        }

        if let Some(ref rrule) = self.recurrence {
            event.add_property("RRULE", rrule);
        }

        // RFC 5545 §3.6.6 — VALARM is a nested component with ACTION and
        // TRIGGER. A bare `VALARM` property made the exported file invalid for
        // strict clients (#3117).
        if let Some(minutes) = self.reminder_minutes.filter(|value| *value > 0) {
            event.alarm(Alarm::display(
                &self.title,
                Duration::minutes(-i64::from(minutes)),
            ));
        }

        event.done()
    }

    pub fn from_ical(ical: &IcalEvent, organizer: &str, calendar_id: Uuid) -> Option<Self> {
        let uid = ical.get_uid()?;
        let summary = ical.get_summary()?;

        let start_time = date_perhaps_time_to_utc(ical.get_start()?)?;
        let end_time = date_perhaps_time_to_utc(ical.get_end()?)?;

        let id = Uuid::parse_str(uid).unwrap_or_else(|_| Uuid::new_v4());

        Some(Self {
            id,
            calendar_id,
            title: summary.to_string(),
            description: ical.get_description().map(String::from),
            start_time,
            end_time,
            location: ical.get_location().map(String::from),
            // #3117 — an imported invitation keeps its guest list, recurrence
            // and reminder; dropping them made a round trip lose state.
            attendees: ical
                .get_attendees()
                .into_iter()
                .map(|attendee| {
                    attendee
                        .cal_address
                        .trim()
                        .trim_start_matches("mailto:")
                        .to_ascii_lowercase()
                })
                .filter(|email| valid_email(email))
                .collect(),
            organizer: organizer.to_string(),
            sequence: 0,
            reminder_minutes: reminder_minutes(ical),
            recurrence: ical.property_value("RRULE").map(String::from),
            all_day: false,
            status: "confirmed".to_string(),
            color: None,
            visibility: default_event_visibility(),
            created_at: Utc::now(),
            updated_at: Utc::now(),
            recurrence_id: None,
            recurrence_original_start: None,
            timezone: None,
        })
    }
}

/// Reads the first display alarm's relative trigger (`-PT15M`) as minutes.
fn reminder_minutes(event: &IcalEvent) -> Option<i32> {
    event.components().iter().find_map(|component| {
        let trigger = component.property_value("TRIGGER")?.trim();
        // RFC 5545 durations may use any combination of H/M/S; the serializer
        // emits seconds (`-PT900S`), so parse the full duration instead of
        // assuming minutes.
        let raw = trigger.strip_prefix('-').unwrap_or(trigger);
        let mut total = 0i64;
        let mut digits = String::new();
        for unit in raw.strip_prefix("PT")?.chars() {
            if unit.is_ascii_digit() {
                digits.push(unit);
                continue;
            }
            let value: i64 = digits.parse().ok()?;
            digits.clear();
            total += match unit {
                'H' => value * 3600,
                'M' => value * 60,
                'S' => value,
                _ => return None,
            };
        }
        if !digits.is_empty() {
            return None;
        }
        let minutes = (total / 60) as i32;
        (minutes > 0).then_some(minutes)
    })
}

pub(crate) fn date_perhaps_time_to_utc(dpt: DatePerhapsTime) -> Option<DateTime<Utc>> {
    match dpt {
        DatePerhapsTime::DateTime(cal_dt) => match cal_dt {
            CalendarDateTime::Utc(dt) => Some(dt),
            CalendarDateTime::Floating(naive) => Some(Utc.from_utc_datetime(&naive)),
            CalendarDateTime::WithTimezone { date_time, .. } => {
                Some(Utc.from_utc_datetime(&date_time))
            }
        },
        DatePerhapsTime::Date(date) => {
            let naive = NaiveDateTime::new(date, chrono::NaiveTime::from_hms_opt(0, 0, 0)?);
            Some(Utc.from_utc_datetime(&naive))
        }
    }
}

pub(crate) fn record_to_event(record: CalendarEventRecord) -> CalendarEvent {
    let attendees: Vec<String> =
        serde_json::from_value(record.attendees.clone()).unwrap_or_else(|error| {
            log::warn!("Failed to parse calendar attendees: {error}");
            Vec::new()
        });
    let reminders: Vec<serde_json::Value> = serde_json::from_value(record.reminders.clone())
        .unwrap_or_else(|error| {
            log::warn!("Failed to parse calendar reminders: {error}");
            Vec::new()
        });
    let reminder_minutes = reminders
        .first()
        .and_then(|r| r.get("minutes_before"))
        .and_then(|m| m.as_i64())
        .map(|m| m as i32);

    CalendarEvent {
        id: record.id,
        calendar_id: record.calendar_id,
        title: record.title,
        description: record.description,
        start_time: record.start_time,
        end_time: record.end_time,
        location: record.location,
        attendees,
        organizer: organizer_from_metadata(&record.metadata).unwrap_or_default(),
        sequence: sequence_from_metadata(&record.metadata),
        reminder_minutes,
        recurrence: record.recurrence_rule,
        all_day: record.all_day,
        status: record.status,
        color: record.color,
        visibility: if record.visibility.trim().is_empty() {
            default_event_visibility()
        } else {
            record.visibility
        },
        created_at: record.created_at,
        updated_at: record.updated_at,
        recurrence_id: record.recurrence_id,
        recurrence_original_start: record.recurrence_original_start,
        timezone: record.timezone.or_else(|| {
            record
                .metadata
                .get("timezone")
                .and_then(serde_json::Value::as_str)
                .map(str::to_string)
        }),
    }
}

pub fn export_to_ical(events: &[CalendarEvent], calendar_name: &str) -> String {
    let mut calendar = Calendar::new();
    calendar.name(calendar_name);
    calendar.append_property(Property::new("PRODID", "-//GeneralBots//Calendar//EN"));

    for event in events {
        calendar.push(event.to_ical());
    }

    calendar.done().to_string()
}

pub fn import_from_ical(ical_str: &str, organizer: &str, calendar_id: Uuid) -> Vec<CalendarEvent> {
    let Ok(calendar) = ical_str.parse::<Calendar>() else {
        return Vec::new();
    };

    calendar
        .components
        .iter()
        .filter_map(|c| {
            if let icalendar::CalendarComponent::Event(e) = c {
                CalendarEvent::from_ical(e, organizer, calendar_id)
            } else {
                None
            }
        })
        .collect()
}

pub fn get_bot_context_from_secrets(secrets: &dyn SecretsProvider) -> (Uuid, Uuid) {
    let org_id = secrets
        .get_value("gbo/analytics", "default_org_id")
        .unwrap_or_else(|| "system".to_string());
    let bot_id = secrets
        .get_value("gbo/analytics", "default_bot_id")
        .unwrap_or_else(|| "system".to_string());
    (
        Uuid::parse_str(&org_id).unwrap_or_else(|_| Uuid::nil()),
        Uuid::parse_str(&bot_id).unwrap_or_else(|_| Uuid::nil()),
    )
}

#[cfg(test)]
#[path = "convert_tests.rs"]
mod convert_tests;

/// Resolves the caller's (org_id, bot_id) scope from request headers with a
/// graceful fallback to the global nil scope when the DB is unreachable —
/// keeps read-only calendar UI fragments working for anonymous sessions.
pub(crate) fn scope_from_headers(
    state: &Arc<DbPool>,
    headers: &axum::http::HeaderMap,
) -> (Uuid, Uuid) {
    match state.get() {
        Ok(mut conn) => resolve_scope(headers, &mut conn),
        Err(_) => (Uuid::nil(), Uuid::nil()),
    }
}
