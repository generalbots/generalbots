use super::*;
use botschema::calendar_events;

pub async fn delete_event(
    headers: axum::http::HeaderMap,
    State(state): State<Arc<DbPool>>,
    Path(id): Path<Uuid>,
    Query(query): Query<DeleteQuery>,
) -> Response {
    let pool = state.clone();
    let caller = crate::access::CallerIdentity::from_headers(&headers);
    let (org_id, bot_id) = scope_from_headers(&state, &headers);
    let permission_headers = headers.clone();

    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        let found = calendar_events::table
            .filter(calendar_events::org_id.eq(org_id))
            .filter(calendar_events::bot_id.eq(bot_id))
            .find(id)
            .first::<CalendarEventRecord>(&mut conn)
            .optional()
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        let Some(record) = found else {
            return Ok::<_, StatusCode>((StatusCode::NOT_FOUND, None));
        };
        if !crate::access::event_visible_to(&record, &caller) {
            return Ok((StatusCode::NOT_FOUND, None));
        }
        let permission = crate::sharing::permission_for_caller(
            &mut conn,
            record.calendar_id,
            &permission_headers,
        )
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        if permission.as_deref() == Some("read")
            || !crate::access::event_writable(&record, &caller, permission.as_deref())
        {
            return Err(StatusCode::FORBIDDEN);
        }
        let sequence = sequence_from_metadata(&record.metadata).saturating_add(1);

        let deleted = diesel::delete(
            calendar_events::table
                .filter(calendar_events::org_id.eq(org_id))
                .filter(calendar_events::bot_id.eq(bot_id))
                .find(id),
        )
        .execute(&mut conn)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

        if deleted > 0 {
            if let Err(error) = crate::resources::release_event_booking(&mut conn, id) {
                log::warn!("Calendar booking release failed for event {id}: {error}");
            }
            info!("Deleted calendar event: {id}");
            Ok((StatusCode::NO_CONTENT, Some((record, sequence))))
        } else {
            Ok((StatusCode::NOT_FOUND, None))
        }
    })
    .await;

    match result {
        Ok(Ok((status, Some((record, sequence))))) => {
            let event = record_to_event(record);
            // #3463 — a cancellation is e-mailed only when the organizer chose
            // "Send" in the console prompt; otherwise the delete is silent.
            if notify_policy(query.notify.as_deref()) == NotifyPolicy::Always {
                let draft = invite_draft(
                    &event,
                    organizer_for_event(&headers, &event),
                    ImipMethod::Cancel,
                    sequence,
                    Utc::now(),
                );
                let delivery = deliver_invites(draft, bot_id, "cancellation").await;
                return (
                    StatusCode::OK,
                    Json(serde_json::json!({ "deleted": true, "id": id, "delivery": delivery })),
                )
                    .into_response();
            }
            status.into_response()
        }
        Ok(Ok((status, None))) => status.into_response(),
        Ok(Err(status)) if status == StatusCode::FORBIDDEN => {
            crate::sharing::CalendarWriteError::read_only().into_response()
        }
        Ok(Err(status)) => status.into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}
