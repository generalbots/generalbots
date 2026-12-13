use super::*;
use botschema::{calendar_events, calendars};

pub async fn list_events(
    State(state): State<Arc<DbPool>>,
    headers: axum::http::HeaderMap,
    Query(query): Query<EventQuery>,
) -> Result<Json<Vec<CalendarEvent>>, StatusCode> {
    let pool = state.clone();
    let (org_id, bot_id) = match state.get() {
        Ok(mut conn) => resolve_scope(&headers, &mut conn),
        Err(_) => (Uuid::nil(), Uuid::nil()),
    };

    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;

        let mut db_query = calendar_events::table
            .filter(calendar_events::org_id.eq(org_id))
            .filter(calendar_events::bot_id.eq(bot_id))
            .into_boxed();

        if let Some(calendar_id) = query.calendar_id {
            db_query = db_query.filter(calendar_events::calendar_id.eq(calendar_id));
        }
        if let Some(start) = query.start {
            db_query = db_query.filter(calendar_events::start_time.ge(start));
        }
        if let Some(end) = query.end {
            db_query = db_query.filter(calendar_events::end_time.le(end));
        }

        db_query = db_query.order(calendar_events::start_time.asc());

        if let Some(limit) = query.limit {
            db_query = db_query.limit(limit);
        }
        if let Some(offset) = query.offset {
            db_query = db_query.offset(offset);
        }

        db_query
            .load::<CalendarEventRecord>(&mut conn)
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let records = result?;
    let events: Vec<CalendarEvent> = records.into_iter().map(record_to_event).collect();
    Ok(Json(events))
}

pub async fn get_event(
    headers: axum::http::HeaderMap,
    State(state): State<Arc<DbPool>>,
    Path(id): Path<Uuid>,
) -> Result<Json<CalendarEvent>, StatusCode> {
    let pool = state.clone();
    let (org_id, bot_id) = scope_from_headers(&state, &headers);

    let result = tokio::task::spawn_blocking(move || {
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
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    result?
        .map(record_to_event)
        .ok_or(StatusCode::NOT_FOUND)
        .map(Json)
}

/// Resolves (or provisions) the calendar an event belongs to.
///
/// The web client posts `calendar_id: null` when its form uses the friendly
/// "personal/work/family" values, which is not a UUID. Inserting `Uuid::nil()`
/// then violated the calendars foreign key and event creation answered 500
/// (UAT #2262 — "save broken"). Fall back to the workspace's primary calendar,
/// creating a Default one when the workspace has never listed calendars.
async fn default_calendar_id(
    pool: &DbPool,
    org_id: Uuid,
    bot_id: Uuid,
    branch_id: Uuid,
) -> Result<Uuid, StatusCode> {
    let pool = pool.clone();
    tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        if let Some(id) = calendars::table
            .filter(calendars::org_id.eq(org_id))
            .filter(calendars::bot_id.eq(bot_id))
            .select(calendars::id)
            .order(calendars::is_primary.desc())
            .first::<Uuid>(&mut conn)
            .optional()
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        {
            return Ok(id);
        }
        let now = Utc::now();
        let id = Uuid::new_v4();
        let record = CalendarRecord {
            id,
            org_id,
            bot_id,
            branch_id,
            owner_id: Uuid::nil(),
            name: "Default".to_string(),
            description: Some("Your default calendar".to_string()),
            color: Some("#3b82f6".to_string()),
            timezone: Some("UTC".to_string()),
            is_primary: true,
            is_visible: true,
            is_shared: false,
            created_at: now,
            updated_at: now,
        };
        diesel::insert_into(calendars::table)
            .values(&record)
            .execute(&mut conn)
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        Ok(id)
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
}

pub async fn create_event(
    State(state): State<Arc<DbPool>>,
    headers: axum::http::HeaderMap,
    Json(input): Json<CalendarEventInput>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    let pool = state.clone();
    let scope = write_scope_from_headers(&state, &headers);
    let (org_id, bot_id) = (scope.org_id, scope.bot_id);
    let owner_id = Uuid::nil();
    let now = Utc::now();

    // #3117 — the organizer is the authenticated sender, resolved server-side.
    // The form's `organizer: "user"` and the old `owner_id` UUID were not
    // addresses, so no external client could reply to the invitation.
    let organizer = organizer_for_input(&input.organizer, &headers);
    let organizer_email = organizer.as_ref().map(|value| value.email.clone());

    // #2894 — a client-supplied calendar id must resolve to a calendar inside
    // the caller's verified org/bot/branch before an event may reference it.
    let calendar_id = match input.calendar_id {
        Some(id) if id != Uuid::nil() => {
            ensure_calendar_in_scope(&state, &scope, id).await?;
            id
        }
        _ => default_calendar_id(&state, org_id, bot_id, scope.branch_id).await?,
    };

    let reminders = if let Some(minutes) = input.reminder_minutes {
        serde_json::json!([{"minutes_before": minutes, "type": "notification"}])
    } else {
        serde_json::json!([])
    };

    let mut metadata = serde_json::json!({});
    stamp_metadata(&mut metadata, 0, organizer_email.as_deref());

    let new_event = CalendarEventRecord {
        id: Uuid::new_v4(),
        org_id,
        bot_id,
        branch_id: scope.branch_id,
        calendar_id,
        owner_id,
        title: input.title.clone(),
        description: input.description.clone(),
        location: input.location.clone(),
        start_time: input.start_time,
        end_time: input.end_time,
        all_day: input.all_day,
        recurrence_rule: input.recurrence.clone(),
        recurrence_id: None,
        color: None,
        status: "confirmed".to_string(),
        visibility: "default".to_string(),
        busy_status: "busy".to_string(),
        reminders,
        attendees: serde_json::to_value(&input.attendees).unwrap_or(serde_json::json!([])),
        conference_data: None,
        metadata,
        created_at: now,
        updated_at: now,
    };

    let event_record = new_event.clone();

    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        diesel::insert_into(calendar_events::table)
            .values(&new_event)
            .execute(&mut conn)
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        Ok::<_, StatusCode>(())
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    result?;

    crate::invitations::sync_attendees(&state, event_record.id, &input.attendees, false);

    let event = record_to_event(event_record);
    let draft = invite_draft(&event, organizer, ImipMethod::Request, 0, Utc::now());
    // #3463 — no mail unless the organizer explicitly chose "Send" in the
    // console. The previous fire-and-forget invited every guest silently.
    let delivery = if notify_policy(input.notify.as_deref()) == NotifyPolicy::Always {
        deliver_invites(draft, bot_id, "invitation").await
    } else {
        None
    };
    info!("Created calendar event: {} ({})", event.title, event.id);
    Ok(Json(event_json_with_delivery(&event, delivery)))
}

pub async fn update_event(
    headers: axum::http::HeaderMap,
    State(state): State<Arc<DbPool>>,
    Path(id): Path<Uuid>,
    Json(input): Json<CalendarEventInput>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    let pool = state.clone();
    let scope = write_scope_from_headers(&state, &headers);
    let (org_id, bot_id) = (scope.org_id, scope.bot_id);

    // #3117 — the organizer is resolved server-side and the previous address is
    // preserved when the caller has none, so an update never loses it.
    let organizer = organizer_for_input(&input.organizer, &headers);
    let organizer_for_update = organizer.clone();
    // #3463 — read the delivery decision before the blocking closure consumes
    // the payload; only the console's explicit "Send" reaches the guests.
    let notify = input.notify.clone();

    // #2894 — validate a client-supplied calendar reference before any write.
    // A nil value keeps the event's current calendar (no cross-tenant move).
    let target_calendar_id = match input.calendar_id {
        Some(id) if id != Uuid::nil() => {
            ensure_calendar_in_scope(&state, &scope, id).await?;
            Some(id)
        }
        _ => None,
    };

    // Snapshot the attendee list before the blocking closure takes ownership
    // of its other fields — the RSVP rows are tracked after the event write.
    let attendees_json = serde_json::to_value(&input.attendees).unwrap_or(serde_json::json!([]));
    let updated_attendees = input.attendees.clone();

    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;

        let mut event = calendar_events::table
            .filter(calendar_events::org_id.eq(org_id))
            .filter(calendar_events::bot_id.eq(bot_id))
            .find(id)
            .first::<CalendarEventRecord>(&mut conn)
            .optional()
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
            .ok_or(StatusCode::NOT_FOUND)?;

        // A material change must reach the guests as a new SEQUENCE, so their
        // client replaces its copy instead of ignoring the update.
        let previous = event.clone();
        let changed = material_change(&previous, &input);
        let sequence = if changed {
            sequence_from_metadata(&previous.metadata).saturating_add(1)
        } else {
            sequence_from_metadata(&previous.metadata)
        };
        let organizer_email = organizer_for_update
            .as_ref()
            .map(|value| value.email.clone())
            .or_else(|| organizer_from_metadata(&previous.metadata));

        event.title = input.title;
        event.description = input.description;
        event.location = input.location;
        event.start_time = input.start_time;
        event.end_time = input.end_time;
        event.all_day = input.all_day;
        event.recurrence_rule = input.recurrence;
        event.attendees = attendees_json;
        if let Some(minutes) = input.reminder_minutes {
            event.reminders =
                serde_json::json!([{"minutes_before": minutes, "type": "notification"}]);
        }
        event.updated_at = Utc::now();
        stamp_metadata(&mut event.metadata, sequence, organizer_email.as_deref());

        if let Some(calendar_id) = target_calendar_id {
            event.calendar_id = calendar_id;
        }

        diesel::update(calendar_events::table.find(id))
            .set(&event)
            .execute(&mut conn)
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

        Ok::<_, StatusCode>((event, sequence, changed))
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let (updated, sequence, changed) = result?;
    crate::invitations::sync_attendees(&state, id, &updated_attendees, true);

    let event = record_to_event(updated);
    let delivery = if changed && notify_policy(notify.as_deref()) == NotifyPolicy::Always {
        let draft = invite_draft(&event, organizer, ImipMethod::Request, sequence, Utc::now());
        deliver_invites(draft, bot_id, "update").await
    } else {
        None
    };
    info!("Updated calendar event: {} ({})", event.title, event.id);
    Ok(Json(event_json_with_delivery(&event, delivery)))
}

pub async fn delete_event(
    headers: axum::http::HeaderMap,
    State(state): State<Arc<DbPool>>,
    Path(id): Path<Uuid>,
    Query(query): Query<DeleteQuery>,
) -> Response {
    let pool = state.clone();
    let (org_id, bot_id) = scope_from_headers(&state, &headers);

    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        // Read the event first: a cancellation needs its UID, guests and
        // sequence, which are gone once the row is deleted (#3117).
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
        Ok(Err(status)) => status.into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

/// Serializes an event and, when the organizer asked to send, the delivery
/// report. Flattening keeps every existing event field at the top level, so a
/// client that only reads the event is unaffected.
fn event_json_with_delivery(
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
