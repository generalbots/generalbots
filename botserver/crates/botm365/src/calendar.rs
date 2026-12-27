//! Calendar listing and creation backed by `m365_calendar_events`.
//!
//! Events are stored locally in the workspace branch. Creating one never
//! contacts Microsoft Graph and never requires OAuth credentials, so it works
//! honestly in offline/sample workspaces while real Graph sync remains the
//! provider-owned path.

use axum::extract::Json;
use axum::http::{HeaderMap, StatusCode};
use chrono::{DateTime, NaiveDateTime, TimeZone, Utc};
use diesel::RunQueryDsl;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::scope;
use crate::{db, storage};

use super::handlers::CalendarEvent;

const MAX_SUBJECT_CHARS: usize = 200;
const MAX_LOCATION_CHARS: usize = 200;
const MAX_ATTENDEES: usize = 100;
const MAX_ATTENDEE_CHARS: usize = 200;
const ALLOWED_STATUSES: [&str; 4] = ["confirmed", "tentative", "cancelled", "free"];

/// Payload accepted by `POST /api/o365/calendar` and `/api/m365/calendar`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CreateCalendarEventRequest {
    /// Event subject (accepts `title` as an alias).
    #[serde(default, alias = "title")]
    pub subject: Option<String>,
    /// ISO-8601 start timestamp.
    #[serde(default, alias = "start_time")]
    pub start: Option<String>,
    /// ISO-8601 end timestamp.
    #[serde(default, alias = "end_time")]
    pub end: Option<String>,
    /// Optional location.
    #[serde(default)]
    pub location: Option<String>,
    /// Optional attendees as a JSON array of strings or a comma-separated string.
    #[serde(default)]
    pub attendees: Option<serde_json::Value>,
    /// Optional status; defaults to `confirmed`.
    #[serde(default)]
    pub status: Option<String>,
}

/// Validated, normalized event ready to insert.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CalendarDraft {
    pub subject: String,
    pub start: DateTime<Utc>,
    pub end: DateTime<Utc>,
    pub location: Option<String>,
    pub attendees: Vec<String>,
    pub status: String,
}

fn parse_timestamp(raw: &str) -> Option<DateTime<Utc>> {
    let value = raw.trim();
    if value.is_empty() {
        return None;
    }
    if let Ok(parsed) = DateTime::parse_from_rfc3339(value) {
        return Some(parsed.with_timezone(&Utc));
    }
    for format in ["%Y-%m-%dT%H:%M:%S", "%Y-%m-%dT%H:%M", "%Y-%m-%d %H:%M:%S", "%Y-%m-%d %H:%M"] {
        if let Ok(naive) = NaiveDateTime::parse_from_str(value, format) {
            return Some(Utc.from_utc_datetime(&naive));
        }
    }
    None
}

fn bounded_text(value: Option<String>, max: usize) -> Option<String> {
    value
        .map(|text| text.trim().to_string())
        .filter(|text| !text.is_empty())
        .map(|text| text.chars().take(max).collect())
}

fn parse_attendees(raw: Option<serde_json::Value>) -> Result<Vec<String>, String> {
    let items: Vec<String> = match raw {
        None | Some(serde_json::Value::Null) => Vec::new(),
        Some(serde_json::Value::Array(values)) => values
            .into_iter()
            .map(|value| match value {
                serde_json::Value::String(text) => Ok(text),
                _ => Err("attendees must be strings".to_string()),
            })
            .collect::<Result<Vec<_>, _>>()?,
        Some(serde_json::Value::String(text)) => text.split(',').map(String::from).collect(),
        Some(_) => return Err("attendees must be an array or a comma-separated string".to_string()),
    };
    let mut attendees = Vec::new();
    for item in items {
        let trimmed = item.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.chars().count() > MAX_ATTENDEE_CHARS {
            return Err("attendee is too long".to_string());
        }
        attendees.push(trimmed.to_string());
        if attendees.len() > MAX_ATTENDEES {
            return Err("too many attendees".to_string());
        }
    }
    Ok(attendees)
}

/// Validate and normalize a create-event payload without touching the database.
pub fn validate_create_request(
    request: CreateCalendarEventRequest,
) -> Result<CalendarDraft, String> {
    let subject = request
        .subject
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "subject or title is required".to_string())?;
    if subject.chars().count() > MAX_SUBJECT_CHARS {
        return Err(format!("subject must be at most {MAX_SUBJECT_CHARS} characters"));
    }
    let start_raw = request.start.as_deref().unwrap_or("");
    let end_raw = request.end.as_deref().unwrap_or("");
    let start = parse_timestamp(start_raw)
        .ok_or_else(|| "start must be an ISO-8601 date-time".to_string())?;
    let end = parse_timestamp(end_raw)
        .ok_or_else(|| "end must be an ISO-8601 date-time".to_string())?;
    if end <= start {
        return Err("end must be after start".to_string());
    }
    let location = bounded_text(request.location, MAX_LOCATION_CHARS);
    let attendees = parse_attendees(request.attendees)?;
    let status = request
        .status
        .map(|value| value.trim().to_ascii_lowercase())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "confirmed".to_string());
    if !ALLOWED_STATUSES.contains(&status.as_str()) {
        return Err(format!("status must be one of: {}", ALLOWED_STATUSES.join(", ")));
    }
    Ok(CalendarDraft {
        subject,
        start,
        end,
        location,
        attendees,
        status,
    })
}

/// List the caller's mirrored calendar events.
pub async fn list_calendar(
    headers: HeaderMap,
) -> Result<Json<Vec<CalendarEvent>>, (StatusCode, String)> {
    storage::ensure_schema_sync()?;
    let pool = db::pool()?;
    let mut conn = pool
        .get()
        .map_err(|e| super::handlers::internal_error(e, "botm365::calendar::pool"))?;
    let branch = scope::branch(&headers, &mut conn);
    crate::fixtures::ensure_sample_fixture(&headers, &mut conn, branch)?;
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)]
        subject: String,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)]
        start_time: DateTime<Utc>,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)]
        end_time: DateTime<Utc>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        location: Option<String>,
        #[diesel(sql_type = diesel::sql_types::Jsonb)]
        attendees: serde_json::Value,
        #[diesel(sql_type = diesel::sql_types::Text)]
        status: String,
    }
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT id, subject, start_time, end_time, location, attendees, status
         FROM m365_calendar_events WHERE branch_id = $1 ORDER BY start_time ASC LIMIT 500",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .load(&mut conn)
    .map_err(db::map_diesel_err)?;
    Ok(Json(
        rows.into_iter()
            .map(|row| CalendarEvent {
                id: row.id,
                subject: row.subject,
                start: row.start_time,
                end: row.end_time,
                location: row.location,
                attendees: row
                    .attendees
                    .as_array()
                    .map(|items| {
                        items
                            .iter()
                            .filter_map(|value| value.as_str().map(String::from))
                            .collect()
                    })
                    .unwrap_or_default(),
                status: row.status,
            })
            .collect(),
    ))
}

/// Create a calendar event in the caller's workspace branch.
pub async fn create_calendar_event(
    headers: HeaderMap,
    Json(request): Json<CreateCalendarEventRequest>,
) -> Result<(StatusCode, Json<CalendarEvent>), (StatusCode, String)> {
    let draft = validate_create_request(request)
        .map_err(|reason| (StatusCode::BAD_REQUEST, reason))?;
    storage::ensure_schema_sync()?;
    let pool = db::pool()?;
    let mut conn = pool
        .get()
        .map_err(|e| super::handlers::internal_error(e, "botm365::calendar::pool"))?;
    let branch = scope::branch(&headers, &mut conn);
    let bot_id = scope::bot(&mut conn, branch);
    let id = Uuid::new_v4();
    let attendees_json = serde_json::Value::Array(
        draft
            .attendees
            .iter()
            .map(|value| serde_json::Value::String(value.clone()))
            .collect(),
    );
    diesel::sql_query(
        "INSERT INTO m365_calendar_events
            (id, bot_id, branch_id, subject, start_time, end_time, location, attendees, status)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Uuid, _>(bot_id)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::Text, _>(&draft.subject)
    .bind::<diesel::sql_types::Timestamptz, _>(draft.start)
    .bind::<diesel::sql_types::Timestamptz, _>(draft.end)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(
        draft.location.as_deref(),
    )
    .bind::<diesel::sql_types::Jsonb, _>(attendees_json)
    .bind::<diesel::sql_types::Text, _>(&draft.status)
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;
    Ok((
        StatusCode::CREATED,
        Json(CalendarEvent {
            id,
            subject: draft.subject,
            start: draft.start,
            end: draft.end,
            location: draft.location,
            attendees: draft.attendees,
            status: draft.status,
        }),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(subject: Option<&str>, start: Option<&str>, end: Option<&str>) -> CreateCalendarEventRequest {
        CreateCalendarEventRequest {
            subject: subject.map(String::from),
            start: start.map(String::from),
            end: end.map(String::from),
            ..CreateCalendarEventRequest::default()
        }
    }

    #[test]
    fn valid_request_normalizes_fields() {
        let mut payload = request(
            Some("  Team sync  "),
            Some("2027-03-10T09:00:00Z"),
            Some("2027-03-10T10:00:00Z"),
        );
        payload.location = Some("  Room A  ".to_string());
        payload.attendees = Some(serde_json::json!(["a@example.invalid", " ", "b@example.invalid"]));
        payload.status = Some(" CONFIRMED ".to_string());
        let draft = validate_create_request(payload).expect("valid draft");
        assert_eq!(draft.subject, "Team sync");
        assert_eq!(draft.location.as_deref(), Some("Room A"));
        assert_eq!(draft.attendees, vec!["a@example.invalid", "b@example.invalid"]);
        assert_eq!(draft.status, "confirmed");
    }

    #[test]
    fn rejects_missing_subject_or_bad_times() {
        assert!(validate_create_request(request(Some("  "), Some("2027-03-10T09:00:00Z"), Some("2027-03-10T10:00:00Z"))).is_err());
        assert!(validate_create_request(request(Some("Sync"), Some("not-a-date"), Some("2027-03-10T10:00:00Z"))).is_err());
        assert!(validate_create_request(request(Some("Sync"), Some("2027-03-10T10:00:00Z"), Some("2027-03-10T10:00:00Z"))).is_err());
        assert!(validate_create_request(request(Some("Sync"), Some("2027-03-10T10:00:00Z"), Some("2027-03-10T09:00:00Z"))).is_err());
    }

    #[test]
    fn accepts_minute_precision_and_comma_attendees() {
        let mut payload = request(Some("Sync"), Some("2027-03-10T09:00"), Some("2027-03-10T10:00"));
        payload.attendees = Some(serde_json::json!(" a@example.invalid, b@example.invalid "));
        let draft = validate_create_request(payload).expect("valid draft");
        assert_eq!(draft.attendees.len(), 2);
        assert_eq!(draft.status, "confirmed");
    }

    #[test]
    fn rejects_invalid_status_and_non_string_attendees() {
        let mut payload = request(Some("Sync"), Some("2027-03-10T09:00:00Z"), Some("2027-03-10T10:00:00Z"));
        payload.status = Some("bogus".to_string());
        assert!(validate_create_request(payload).is_err());
        let mut payload = request(Some("Sync"), Some("2027-03-10T09:00:00Z"), Some("2027-03-10T10:00:00Z"));
        payload.attendees = Some(serde_json::json!([42]));
        assert!(validate_create_request(payload).is_err());
    }

    #[test]
    fn accepts_title_and_timestamp_aliases() {
        let value = serde_json::json!({
            "title": "Alias event",
            "start_time": "2027-03-10T09:00:00Z",
            "end_time": "2027-03-10T10:00:00Z"
        });
        let parsed: CreateCalendarEventRequest = serde_json::from_value(value).expect("payload");
        let draft = validate_create_request(parsed).expect("draft");
        assert_eq!(draft.subject, "Alias event");
    }
}
