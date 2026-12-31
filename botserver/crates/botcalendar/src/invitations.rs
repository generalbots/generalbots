//! Attendee lifecycle for calendar invitations.
//!
//! The `calendar_event_attendees` table existed since the original calendar
//! migration but had no readers or writers, so accepting an invitation could
//! never be reflected back to the organizer. These handlers make the table
//! live: creation stores one pending row per guest, and RSVP updates the row
//! with the guest's answer and timestamp.

use super::*;
use botschema::{calendar_event_attendees, calendar_events};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RsvpInput {
    pub email: String,
    pub status: String,
    #[serde(default)]
    pub comment: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RsvpResult {
    pub event_id: Uuid,
    pub email: String,
    pub status: String,
    pub rsvp_time: DateTime<Utc>,
    pub created: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AttendeeStatus {
    pub email: String,
    pub name: Option<String>,
    pub status: String,
    pub rsvp_time: Option<DateTime<Utc>>,
}

pub(crate) fn normalized_status(status: &str) -> Option<&'static str> {
    match status.trim().to_ascii_lowercase().as_str() {
        "accept" | "accepted" | "yes" => Some("accepted"),
        "decline" | "declined" | "no" => Some("declined"),
        "tentative" | "maybe" => Some("tentative"),
        _ => None,
    }
}

pub(crate) fn valid_email(email: &str) -> bool {
    let trimmed = email.trim();
    let mut parts = trimmed.split('@');
    match (parts.next(), parts.next(), parts.next()) {
        (Some(local), Some(domain), None) => {
            !local.is_empty()
                && domain.contains('.')
                && !domain.starts_with('.')
                && !domain.ends_with('.')
        }
        _ => false,
    }
}

/// Store one pending attendee row per invited guest. A failure is logged and
/// ignored: the event itself is already saved and invitations are delivered by
/// the mail layer, so a tracking-row problem must not roll back the event.
pub(crate) fn sync_attendees(pool: &DbPool, event_id: Uuid, attendees: &[String], replace: bool) {
    let pool = pool.clone();
    let rows: Vec<EventAttendeeRecord> = attendees
        .iter()
        .filter(|email| valid_email(email))
        .map(|email| EventAttendeeRecord {
            id: Uuid::new_v4(),
            event_id,
            email: email.trim().to_ascii_lowercase(),
            name: None,
            status: "pending".to_string(),
            role: "required".to_string(),
            rsvp_time: None,
            comment: None,
            created_at: Utc::now(),
        })
        .collect();
    // Clearing and inserting must share one blocking task: two independent
    // tasks could run in either order and delete the rows just inserted.
    if rows.is_empty() && !replace {
        return;
    }
    let _ = tokio::task::spawn_blocking(move || {
        let mut conn = match pool.get() {
            Ok(conn) => conn,
            Err(err) => {
                log::warn!("attendee tracking: pool unavailable: {err}");
                return;
            }
        };
        if replace {
            if let Err(err) = diesel::delete(
                calendar_event_attendees::table
                    .filter(calendar_event_attendees::event_id.eq(event_id)),
            )
            .execute(&mut conn)
            {
                log::warn!("attendee cleanup failed for {event_id}: {err}");
                return;
            }
        }
        for row in rows {
            if let Err(err) = diesel::insert_into(calendar_event_attendees::table)
                .values(&row)
                .execute(&mut conn)
            {
                log::warn!("attendee tracking failed for {}: {err}", row.email);
            }
        }
    });
}

/// POST /api/calendar/events/:id/rsvp
///
/// Records the guest's answer. The organizer's copy of the event is untouched;
/// the RSVP email is sent by the Mail app so the organizer receives it in the
/// same inbox as every other reply.
///
/// #3212 — the event must belong to the caller's workspace. Before this check
/// an answer for any UUID created an attendee row (and failed on the foreign
/// key), and an event from another tenant was addressable.
pub async fn rsvp_event(
    State(state): State<Arc<DbPool>>,
    headers: axum::http::HeaderMap,
    Path(event_id): Path<Uuid>,
    Json(input): Json<RsvpInput>,
) -> Result<Json<RsvpResult>, StatusCode> {
    let status = normalized_status(&input.status).ok_or(StatusCode::BAD_REQUEST)?;
    let email = input.email.trim().to_ascii_lowercase();
    if !valid_email(&email) {
        return Err(StatusCode::BAD_REQUEST);
    }
    let pool = state.clone();
    let caller = crate::access::CallerIdentity::from_headers(&headers);
    let (org_id, bot_id) = scope_from_headers(&state, &headers);
    let reply_email = email.clone();
    let reply_status = status.to_string();
    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        let known = calendar_events::table
            .filter(calendar_events::org_id.eq(org_id))
            .filter(calendar_events::bot_id.eq(bot_id))
            .find(event_id)
            .first::<CalendarEventRecord>(&mut conn)
            .optional()
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        let Some(known) = known else {
            return Err(StatusCode::NOT_FOUND);
        };
        if !crate::access::event_visible_to(&known, &caller) {
            return Err(StatusCode::NOT_FOUND);
        }
        if !crate::access::event_rsvp_allowed(&known, &caller, &reply_email) {
            return Err(StatusCode::FORBIDDEN);
        }
        let updated = diesel::update(
            calendar_event_attendees::table
                .filter(calendar_event_attendees::event_id.eq(event_id))
                .filter(calendar_event_attendees::email.eq(&reply_email)),
        )
        .set((
            calendar_event_attendees::status.eq(&reply_status),
            calendar_event_attendees::rsvp_time.eq(Utc::now()),
            calendar_event_attendees::comment.eq(input.comment.as_deref()),
        ))
        .execute(&mut conn)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

        let created = if updated == 0 {
            // Invitations created by the Mail app have no attendee row yet.
            diesel::insert_into(calendar_event_attendees::table)
                .values(EventAttendeeRecord {
                    id: Uuid::new_v4(),
                    event_id,
                    email: reply_email.clone(),
                    name: None,
                    status: reply_status.clone(),
                    role: "required".to_string(),
                    rsvp_time: Some(Utc::now()),
                    comment: input.comment,
                    created_at: Utc::now(),
                })
                .execute(&mut conn)
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
                > 0
        } else {
            false
        };
        Ok::<_, StatusCode>((created, Utc::now()))
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)??;

    Ok(Json(RsvpResult {
        event_id,
        email,
        status: status.to_string(),
        rsvp_time: result.1,
        created: result.0,
    }))
}

/// GET /api/calendar/events/:id/attendees — current RSVP state for a meeting.
///
/// #3212 — scoped to the caller's workspace like every other event read, so
/// the popup can only show the answers of an event it may see.
pub async fn list_attendees(
    State(state): State<Arc<DbPool>>,
    headers: axum::http::HeaderMap,
    Path(event_id): Path<Uuid>,
) -> Result<Json<Vec<AttendeeStatus>>, StatusCode> {
    let pool = state.clone();
    let caller = crate::access::CallerIdentity::from_headers(&headers);
    let (org_id, bot_id) = scope_from_headers(&state, &headers);
    let rows = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        let known = calendar_events::table
            .filter(calendar_events::org_id.eq(org_id))
            .filter(calendar_events::bot_id.eq(bot_id))
            .find(event_id)
            .first::<CalendarEventRecord>(&mut conn)
            .optional()
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        let Some(known) = known else {
            return Err(StatusCode::NOT_FOUND);
        };
        if !crate::access::event_visible_to(&known, &caller) {
            return Err(StatusCode::NOT_FOUND);
        }
        calendar_event_attendees::table
            .filter(calendar_event_attendees::event_id.eq(event_id))
            .order(calendar_event_attendees::created_at.asc())
            .load::<EventAttendeeRecord>(&mut conn)
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)??;

    Ok(Json(
        rows.into_iter()
            .map(|row| AttendeeStatus {
                email: row.email,
                name: row.name,
                status: row.status,
                rsvp_time: row.rsvp_time,
            })
            .collect(),
    ))
}
