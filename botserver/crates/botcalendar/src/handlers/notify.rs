//! `POST /api/calendar/events/:id/notify` — re-emits the current invitation.
//!
//! The Calendar app needs one explicit action that answers "did it actually
//! go out?" without editing the event. The same enforcement as the CRUD
//! handlers applies: the event must belong to the caller's verified
//! org/bot/branch, and the organizer/sender is resolved server-side.

use super::*;
use botschema::calendar_events;

pub async fn notify_event(
    State(state): State<Arc<DbPool>>,
    headers: axum::http::HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<NotifyResult>, StatusCode> {
    let pool = state.clone();
    let caller = crate::access::CallerIdentity::from_headers(&headers);
    let (org_id, bot_id) = scope_from_headers(&state, &headers);

    let record = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        calendar_events::table
            .filter(calendar_events::org_id.eq(org_id))
            .filter(calendar_events::bot_id.eq(bot_id))
            .find(id)
            .first::<CalendarEventRecord>(&mut conn)
            .optional()
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)??
    .ok_or(StatusCode::NOT_FOUND)?;
    if !crate::access::event_visible_to(&record, &caller) {
        return Err(StatusCode::NOT_FOUND);
    }

    let event = record_to_event(record);
    let sequence = event.sequence;
    let draft = invite_draft(
        &event,
        organizer_for_event(&headers, &event),
        ImipMethod::Request,
        sequence,
        Utc::now(),
    );
    let report = imip_send::deliver(&draft, bot_id).await;

    info!(
        "Calendar notify for event {}: sent {} failed {} guests {} reason {:?}",
        event.id, report.sent, report.failed, report.guests, report.reason
    );

    Ok(Json(NotifyResult {
        event_id: event.id,
        method: ImipMethod::Request.as_str().to_string(),
        sequence,
        sent: report.sent,
        failed: report.failed,
        guests: report.guests,
        reason: report.reason,
        missing: report.missing.into_iter().map(str::to_string).collect(),
    }))
}
