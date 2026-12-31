//! #3680 — honest per-instance recurrence exceptions and timezone records.
//!
//! A recurring event is stored as its series row (`recurrence_rule`). Moving
//! one occurrence creates/updates a child row whose `recurrence_id` points at
//! the series and whose `recurrence_original_start` identifies the occurrence
//! it replaces. Series edits keep updating the parent row. All validation and
//! mutation lives here so `handlers/events.rs` stays small and testable.

use super::*;
use botschema::calendar_events;

pub(crate) const METADATA_TIMEZONE: &str = "timezone";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RecurrenceScope {
    Series,
    Instance,
}

/// Parses the API's recurrence scope. Absent/`series` means the whole series;
/// `instance` means one occurrence.
pub(crate) fn parse_recurrence_scope(raw: Option<&str>) -> Result<RecurrenceScope, StatusCode> {
    let normalized = raw
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_ascii_lowercase);
    match normalized.as_deref() {
        None | Some("series") | Some("all") | Some("master") => Ok(RecurrenceScope::Series),
        Some("instance") | Some("single") | Some("occurrence") | Some("this") => {
            Ok(RecurrenceScope::Instance)
        }
        _ => Err(StatusCode::BAD_REQUEST),
    }
}

/// Timezone record validation: a bounded, printable IANA/UTC identifier.
pub(crate) fn validate_timezone(raw: Option<&str>) -> Result<Option<String>, StatusCode> {
    let Some(value) = raw.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    if value.len() > 100
        || value.starts_with('/')
        || value.ends_with('/')
        || value.contains("..")
        || value.contains(char::is_whitespace)
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    let allowed = value.chars().all(|character| {
        character.is_ascii_alphanumeric()
            || matches!(character, '/' | '_' | '-' | '+' | '.' | ':')
    });
    if !allowed {
        return Err(StatusCode::BAD_REQUEST);
    }
    Ok(Some(value.to_string()))
}

pub(crate) fn is_recurring(record: &CalendarEventRecord) -> bool {
    record.recurrence_id.is_some()
        || record
            .recurrence_rule
            .as_deref()
            .map(str::trim)
            .map(|rule| !rule.is_empty())
            .unwrap_or(false)
}

pub(crate) fn stamp_timezone(metadata: &mut serde_json::Value, timezone: Option<&str>) {
    if !metadata.is_object() {
        *metadata = serde_json::json!({});
    }
    if let (Some(map), Some(timezone)) = (metadata.as_object_mut(), timezone) {
        map.insert(
            METADATA_TIMEZONE.to_string(),
            serde_json::json!(timezone),
        );
    }
}

pub(crate) struct EventUpdateInput<'a> {
    pub org_id: Uuid,
    pub bot_id: Uuid,
    pub event_id: Uuid,
    pub scope: RecurrenceScope,
    pub input: &'a CalendarEventInput,
    pub title: String,
    pub attendees_json: serde_json::Value,
    pub reminders_json: serde_json::Value,
    pub reminder_minutes: Option<i32>,
    pub organizer_email: Option<String>,
    pub target_calendar_id: Option<Uuid>,
    pub timezone: Option<String>,
    pub visibility: Option<String>,
    pub requested_resource: Option<Uuid>,
    pub caller_subject: Option<String>,
    pub caller_email: Option<String>,
}

pub(crate) struct EventUpdateResult {
    pub updated: CalendarEventRecord,
    pub sequence: u32,
    pub changed: bool,
}

/// Applies a series or single-instance update inside the caller's DB closure.
pub(crate) fn apply_event_update(
    conn: &mut PgConnection,
    update: EventUpdateInput<'_>,
) -> Result<EventUpdateResult, StatusCode> {
    let loaded = calendar_events::table
        .filter(calendar_events::org_id.eq(update.org_id))
        .filter(calendar_events::bot_id.eq(update.bot_id))
        .find(update.event_id)
        .first::<CalendarEventRecord>(conn)
        .optional()
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .ok_or(StatusCode::NOT_FOUND)?;

    let now = Utc::now();
    if update.scope == RecurrenceScope::Instance {
        if !is_recurring(&loaded) {
            return Err(StatusCode::BAD_REQUEST);
        }
        let previous = loaded.clone();
        let changed = material_change(&previous, update.input);
        let sequence = if changed {
            sequence_from_metadata(&previous.metadata).saturating_add(1)
        } else {
            sequence_from_metadata(&previous.metadata)
        };
        let organizer = update
            .organizer_email
            .clone()
            .or_else(|| organizer_from_metadata(&previous.metadata));
        let updated = upsert_instance_override(
            conn,
            &previous,
            &update,
            sequence,
            organizer.as_deref(),
            now,
        )?;
        return Ok(EventUpdateResult {
            updated,
            sequence,
            changed,
        });
    }

    let (target_id, mut event, previous) = if let Some(parent_id) = loaded.recurrence_id {
        let parent = calendar_events::table
            .filter(calendar_events::org_id.eq(update.org_id))
            .filter(calendar_events::bot_id.eq(update.bot_id))
            .find(parent_id)
            .first::<CalendarEventRecord>(conn)
            .optional()
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
            .ok_or(StatusCode::NOT_FOUND)?;
        (parent.id, parent.clone(), parent)
    } else {
        (loaded.id, loaded.clone(), loaded)
    };

    let existing_resource =
        crate::resources::find_booking_resource(conn, target_id)
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let target_resource = update.requested_resource.or(existing_resource);
    let resource_changed =
        update.requested_resource.is_some() && update.requested_resource != existing_resource;
    let time_changed =
        previous.start_time != update.input.start_time || previous.end_time != update.input.end_time;
    let title_changed = previous.title != update.title;
    let mut booked_by = None;
    if let Some(resource_id) = target_resource {
        if resource_changed || existing_resource.is_none() {
            let exists = crate::resources::resource_exists(conn, update.bot_id, resource_id)
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
            if !exists {
                return Err(StatusCode::NOT_FOUND);
            }
        }
        if resource_changed || existing_resource.is_none() || time_changed || title_changed {
            let conflict = crate::resources::resource_has_conflict(
                conn,
                resource_id,
                update.input.start_time,
                update.input.end_time,
                Some(target_id),
            )
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
            if conflict {
                return Err(StatusCode::CONFLICT);
            }
            booked_by = crate::resources::resolve_user_id(
                conn,
                update.caller_subject.as_deref(),
                update.caller_email.as_deref(),
            );
            if existing_resource.is_none() && booked_by.is_none() {
                return Err(StatusCode::FORBIDDEN);
            }
        }
    }

    let changed = material_change(&previous, update.input);
    let sequence = if changed {
        sequence_from_metadata(&previous.metadata).saturating_add(1)
    } else {
        sequence_from_metadata(&previous.metadata)
    };
    let organizer_email = update
        .organizer_email
        .clone()
        .or_else(|| organizer_from_metadata(&previous.metadata));

    event.title = update.title.clone();
    event.description = update.input.description.clone();
    event.location = update.input.location.clone();
    event.start_time = update.input.start_time;
    event.end_time = update.input.end_time;
    event.all_day = update.input.all_day;
    event.recurrence_rule = update.input.recurrence.clone();
    event.attendees = update.attendees_json.clone();
    event.reminders = update.reminders_json.clone();
    if update.timezone.is_some() {
        event.timezone = update.timezone.clone();
    }
    if let Some(visibility) = update.visibility.clone() {
        event.visibility = visibility;
    }
    event.updated_at = now;
    stamp_metadata(&mut event.metadata, sequence, organizer_email.as_deref());
    stamp_timezone(&mut event.metadata, event.timezone.as_deref());
    if let Some(calendar_id) = update.target_calendar_id {
        event.calendar_id = calendar_id;
    }

    diesel::update(calendar_events::table.find(target_id))
        .set(&event)
        .execute(conn)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    crate::reminders::replace_reminders(conn, target_id, update.reminder_minutes, now)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    if let Some(resource_id) = target_resource {
        if existing_resource.is_some() {
            let updated = crate::resources::update_booking(
                conn,
                target_id,
                resource_id,
                &update.title,
                update.input.start_time,
                update.input.end_time,
            )
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
            if updated == 0 {
                let user = booked_by.ok_or(StatusCode::FORBIDDEN)?;
                let booked = crate::resources::book_resource(
                    conn,
                    resource_id,
                    target_id,
                    user,
                    &update.title,
                    update.input.start_time,
                    update.input.end_time,
                )
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
                if !booked {
                    return Err(StatusCode::CONFLICT);
                }
            }
        } else if let Some(user) = booked_by {
            let booked = crate::resources::book_resource(
                conn,
                resource_id,
                target_id,
                user,
                &update.title,
                update.input.start_time,
                update.input.end_time,
            )
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
            if !booked {
                return Err(StatusCode::CONFLICT);
            }
        }
    }

    Ok(EventUpdateResult {
        updated: event,
        sequence,
        changed,
    })
}

fn upsert_instance_override(
    conn: &mut PgConnection,
    previous: &CalendarEventRecord,
    update: &EventUpdateInput<'_>,
    sequence: u32,
    organizer_email: Option<&str>,
    now: DateTime<Utc>,
) -> Result<CalendarEventRecord, StatusCode> {
    if !is_recurring(previous) {
        return Err(StatusCode::BAD_REQUEST);
    }
    let requested_original = update.input.recurrence_original_start;
    let original_start = if previous.recurrence_id.is_some() {
        let existing = previous.recurrence_original_start.unwrap_or(previous.start_time);
        if let Some(requested) = requested_original {
            if requested != existing {
                return Err(StatusCode::BAD_REQUEST);
            }
        }
        existing
    } else {
        let original = requested_original.unwrap_or(previous.start_time);
        if original < previous.start_time {
            return Err(StatusCode::BAD_REQUEST);
        }
        original
    };

    let existing_override = if previous.recurrence_id.is_some() {
        Some(previous.clone())
    } else {
        calendar_events::table
            .filter(calendar_events::org_id.eq(previous.org_id))
            .filter(calendar_events::bot_id.eq(previous.bot_id))
            .filter(calendar_events::recurrence_id.eq(previous.id))
            .filter(calendar_events::recurrence_original_start.eq(original_start))
            .first::<CalendarEventRecord>(conn)
            .optional()
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    };
    let existing = existing_override.is_some();
    let mut record = existing_override.unwrap_or_else(|| CalendarEventRecord {
        id: Uuid::new_v4(),
        org_id: previous.org_id,
        bot_id: previous.bot_id,
        branch_id: previous.branch_id,
        calendar_id: update
            .target_calendar_id
            .unwrap_or(previous.calendar_id),
        owner_id: previous.owner_id,
        title: String::new(),
        description: None,
        location: None,
        start_time: update.input.start_time,
        end_time: update.input.end_time,
        all_day: update.input.all_day,
        recurrence_rule: None,
        recurrence_id: Some(previous.recurrence_id.unwrap_or(previous.id)),
        color: previous.color.clone(),
        status: previous.status.clone(),
        visibility: previous.visibility.clone(),
        busy_status: previous.busy_status.clone(),
        reminders: update.reminders_json.clone(),
        attendees: update.attendees_json.clone(),
        conference_data: previous.conference_data.clone(),
        metadata: serde_json::json!({}),
        created_at: now,
        updated_at: now,
        timezone: previous.timezone.clone(),
        recurrence_original_start: Some(original_start),
    });
    record.title = update.title.clone();
    record.description = update.input.description.clone();
    record.location = update.input.location.clone();
    record.start_time = update.input.start_time;
    record.end_time = update.input.end_time;
    record.all_day = update.input.all_day;
    record.recurrence_rule = None;
    record.recurrence_id = Some(previous.recurrence_id.unwrap_or(previous.id));
    record.recurrence_original_start = Some(original_start);
    record.attendees = update.attendees_json.clone();
    record.reminders = update.reminders_json.clone();
    if update.timezone.is_some() {
        record.timezone = update.timezone.clone();
    }
    if let Some(visibility) = update.visibility.clone() {
        record.visibility = visibility;
    }
    record.updated_at = now;
    if let Some(calendar_id) = update.target_calendar_id {
        record.calendar_id = calendar_id;
    }
    if !existing {
        crate::access::inherit_owner_metadata(&mut record.metadata, &previous.metadata);
    }
    stamp_metadata(&mut record.metadata, sequence, organizer_email);
    stamp_timezone(&mut record.metadata, record.timezone.as_deref());
    if let Some(map) = record.metadata.as_object_mut() {
        map.insert(
            "recurrence_scope".to_string(),
            serde_json::json!("instance"),
        );
    }

    if existing {
        diesel::update(calendar_events::table.find(record.id))
            .set(&record)
            .execute(conn)
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    } else {
        diesel::insert_into(calendar_events::table)
            .values(&record)
            .execute(conn)
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    }
    crate::reminders::replace_reminders(conn, record.id, update.reminder_minutes, now)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(record)
}

#[cfg(test)]
#[path = "recurrence_tests.rs"]
mod tests;
