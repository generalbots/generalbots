use super::default_calendar::default_calendar_id;
use super::*;
use botschema::calendar_events;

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

pub async fn create_event(
    State(state): State<Arc<DbPool>>,
    headers: axum::http::HeaderMap,
    Json(input): Json<CalendarEventInput>,
) -> Result<Json<serde_json::Value>, crate::sharing::CalendarWriteError> {
    crate::event_rules::validate_event(&input.title, input.start_time, input.end_time)?;
    let pool = state.clone();
    let scope = write_scope_from_headers(&state, &headers);
    let (org_id, bot_id) = (scope.org_id, scope.bot_id);
    let owner_id = Uuid::nil();
    let now = Utc::now();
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
    // #3680 — a read-only share refuses writes with a typed 403.
    crate::sharing::ensure_calendar_writable(&state, &headers, calendar_id).await?;

    let title = input.title.trim().to_string();
    let reminders = crate::event_rules::reminder_value(input.reminder_minutes);
    let reminder_minutes = input.reminder_minutes;
    let attendees = crate::invite_dispatch::normalized_emails(&input.attendees);
    let requested_resource = input.resource_id.filter(|id| !id.is_nil());
    let caller_subject = botsecurity_core::tenant::user_id_from_request(&headers);
    let caller_email = botsecurity_core::tenant::email_from_request(&headers);
    let mut metadata = serde_json::json!({});
    stamp_metadata(&mut metadata, 0, organizer_email.as_deref());

    let new_event = CalendarEventRecord {
        id: Uuid::new_v4(),
        org_id,
        bot_id,
        branch_id: scope.branch_id,
        calendar_id,
        owner_id,
        title: title.clone(),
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
        attendees: serde_json::to_value(&attendees).unwrap_or(serde_json::json!([])),
        conference_data: None,
        metadata,
        created_at: now,
        updated_at: now,
    };

    let event_record = new_event.clone();
    let event_id = new_event.id;
    let start_time = input.start_time;
    let end_time = input.end_time;

    let result = tokio::task::spawn_blocking(move || -> Result<(), StatusCode> {
        let mut conn = pool.get().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        let booked_by = match requested_resource {
            Some(resource_id) => {
                let exists = crate::resources::resource_exists(&mut conn, bot_id, resource_id)
                    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
                if !exists {
                    return Err(StatusCode::NOT_FOUND);
                }
                let user = crate::resources::resolve_user_id(
                    &mut conn,
                    caller_subject.as_deref(),
                    caller_email.as_deref(),
                )
                .ok_or(StatusCode::FORBIDDEN)?;
                let conflict = crate::resources::resource_has_conflict(
                    &mut conn,
                    resource_id,
                    start_time,
                    end_time,
                    None,
                )
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
                if conflict {
                    return Err(StatusCode::CONFLICT);
                }
                Some((resource_id, user))
            }
            None => None,
        };

        diesel::insert_into(calendar_events::table)
            .values(&new_event)
            .execute(&mut conn)
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        crate::reminders::replace_reminders(&mut conn, event_id, reminder_minutes, now)
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

        if let Some((resource_id, user)) = booked_by {
            let booked = crate::resources::book_resource(
                &mut conn,
                resource_id,
                event_id,
                user,
                &title,
                start_time,
                end_time,
            )
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
            if !booked {
                let _ = diesel::delete(
                    calendar_events::table.filter(calendar_events::id.eq(event_id)),
                )
                .execute(&mut conn);
                return Err(StatusCode::CONFLICT);
            }
        }
        Ok(())
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    result?;

    crate::invitations::sync_attendees(&state, event_record.id, &attendees, false);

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
    Ok(Json(crate::event_rules::event_json_with_delivery(
        &event, delivery,
    )))
}

pub async fn update_event(
    headers: axum::http::HeaderMap,
    State(state): State<Arc<DbPool>>,
    Path(id): Path<Uuid>,
    Json(input): Json<CalendarEventInput>,
) -> Result<Json<serde_json::Value>, crate::sharing::CalendarWriteError> {
    crate::event_rules::validate_event(&input.title, input.start_time, input.end_time)?;
    let pool = state.clone();
    let scope = write_scope_from_headers(&state, &headers);
    let (org_id, bot_id) = (scope.org_id, scope.bot_id);
    let organizer = organizer_for_input(&input.organizer, &headers);
    let organizer_for_update = organizer.clone();
    let notify = input.notify.clone();

    // #2894 — validate a client-supplied calendar reference before any write.
    let target_calendar_id = match input.calendar_id {
        Some(id) if id != Uuid::nil() => {
            ensure_calendar_in_scope(&state, &scope, id).await?;
            Some(id)
        }
        _ => None,
    };
    // #3680 — both the existing event's calendar and the destination must be
    // writable for this caller; a read-only share answers a typed 403.
    let existing_calendar_id = {
        let pool = state.clone();
        tokio::task::spawn_blocking(move || {
            let mut conn = pool.get().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
            calendar_events::table
                .filter(calendar_events::org_id.eq(org_id))
                .filter(calendar_events::bot_id.eq(bot_id))
                .find(id)
                .first::<CalendarEventRecord>(&mut conn)
                .optional()
                .map(|row| row.map(|event| event.calendar_id))
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
        })
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)??
    };
    if let Some(calendar_id) = existing_calendar_id {
        crate::sharing::ensure_calendar_writable(&state, &headers, calendar_id).await?;
    }
    if let Some(calendar_id) = target_calendar_id {
        crate::sharing::ensure_calendar_writable(&state, &headers, calendar_id).await?;
    }

    let title = input.title.trim().to_string();
    let attendees = crate::invite_dispatch::normalized_emails(&input.attendees);
    let attendees_json = serde_json::to_value(&attendees).unwrap_or(serde_json::json!([]));
    let reminders_json = crate::event_rules::reminder_value(input.reminder_minutes);
    let reminder_minutes = input.reminder_minutes;
    let start_time = input.start_time;
    let end_time = input.end_time;
    let requested_resource = input.resource_id.filter(|id| !id.is_nil());
    let caller_subject = botsecurity_core::tenant::user_id_from_request(&headers);
    let caller_email = botsecurity_core::tenant::email_from_request(&headers);
    let material_input = input.clone();
    let updated_attendees = attendees.clone();
    let booking_title = title.clone();

    let result = tokio::task::spawn_blocking(move || -> Result<_, StatusCode> {
        let mut conn = pool.get().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        let mut event = calendar_events::table
            .filter(calendar_events::org_id.eq(org_id))
            .filter(calendar_events::bot_id.eq(bot_id))
            .find(id)
            .first::<CalendarEventRecord>(&mut conn)
            .optional()
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
            .ok_or(StatusCode::NOT_FOUND)?;

        let previous = event.clone();
        let existing_resource = crate::resources::find_booking_resource(&mut conn, id)
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        let target_resource = requested_resource.or(existing_resource);
        let resource_changed = requested_resource.is_some() && requested_resource != existing_resource;
        let time_changed = previous.start_time != start_time || previous.end_time != end_time;
        let title_changed = previous.title != title;
        let mut booked_by = None;
        if let Some(resource_id) = target_resource {
            if resource_changed || existing_resource.is_none() {
                let exists = crate::resources::resource_exists(&mut conn, bot_id, resource_id)
                    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
                if !exists {
                    return Err(StatusCode::NOT_FOUND);
                }
            }
            if resource_changed || existing_resource.is_none() || time_changed || title_changed {
                let conflict = crate::resources::resource_has_conflict(
                    &mut conn,
                    resource_id,
                    start_time,
                    end_time,
                    Some(id),
                )
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
                if conflict {
                    return Err(StatusCode::CONFLICT);
                }
                booked_by = crate::resources::resolve_user_id(
                    &mut conn,
                    caller_subject.as_deref(),
                    caller_email.as_deref(),
                );
                if existing_resource.is_none() && booked_by.is_none() {
                    return Err(StatusCode::FORBIDDEN);
                }
            }
        }

        let changed = material_change(&previous, &material_input);
        let sequence = if changed {
            sequence_from_metadata(&previous.metadata).saturating_add(1)
        } else {
            sequence_from_metadata(&previous.metadata)
        };
        let organizer_email = organizer_for_update
            .as_ref()
            .map(|value| value.email.clone())
            .or_else(|| organizer_from_metadata(&previous.metadata));

        event.title = title;
        event.description = material_input.description.clone();
        event.location = material_input.location.clone();
        event.start_time = start_time;
        event.end_time = end_time;
        event.all_day = material_input.all_day;
        event.recurrence_rule = material_input.recurrence.clone();
        event.attendees = attendees_json;
        event.reminders = reminders_json;
        event.updated_at = Utc::now();
        stamp_metadata(&mut event.metadata, sequence, organizer_email.as_deref());
        if let Some(calendar_id) = target_calendar_id {
            event.calendar_id = calendar_id;
        }

        diesel::update(calendar_events::table.find(id))
            .set(&event)
            .execute(&mut conn)
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        crate::reminders::replace_reminders(&mut conn, id, reminder_minutes, Utc::now())
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

        if let Some(resource_id) = target_resource {
            if existing_resource.is_some() {
                let updated = crate::resources::update_booking(
                    &mut conn,
                    id,
                    resource_id,
                    &booking_title,
                    start_time,
                    end_time,
                )
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
                if updated == 0 {
                    let user = booked_by.ok_or(StatusCode::FORBIDDEN)?;
                    let booked = crate::resources::book_resource(
                        &mut conn,
                        resource_id,
                        id,
                        user,
                        &booking_title,
                        start_time,
                        end_time,
                    )
                    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
                    if !booked {
                        return Err(StatusCode::CONFLICT);
                    }
                }
            } else if let Some(user) = booked_by {
                let booked = crate::resources::book_resource(
                    &mut conn,
                    resource_id,
                    id,
                    user,
                    &booking_title,
                    start_time,
                    end_time,
                )
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
                if !booked {
                    return Err(StatusCode::CONFLICT);
                }
            }
        }
        Ok((event, sequence, changed))
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let (updated, sequence, changed) = result.map_err(crate::sharing::CalendarWriteError::from)?;
    crate::invitations::sync_attendees(&state, id, &updated_attendees, true);

    let event = record_to_event(updated);
    let delivery = if changed && notify_policy(notify.as_deref()) == NotifyPolicy::Always {
        let draft = invite_draft(&event, organizer, ImipMethod::Request, sequence, Utc::now());
        deliver_invites(draft, bot_id, "update").await
    } else {
        None
    };
    info!("Updated calendar event: {} ({})", event.title, event.id);
    Ok(Json(crate::event_rules::event_json_with_delivery(
        &event, delivery,
    )))
}
