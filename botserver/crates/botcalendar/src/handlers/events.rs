use super::default_calendar::default_calendar_id;
use super::*;
use botschema::calendar_events;

pub async fn list_events(
    State(state): State<Arc<DbPool>>,
    headers: axum::http::HeaderMap,
    Query(query): Query<EventQuery>,
) -> Result<Json<Vec<CalendarEvent>>, StatusCode> {
    let pool = state.clone();
    let caller = crate::access::CallerIdentity::from_headers(&headers);
    let scope = write_scope_from_headers(&state, &headers).require_workspace()?;
    let (org_id, bot_id) = (scope.org_id, scope.bot_id);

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
    let events: Vec<CalendarEvent> = records
        .into_iter()
        .filter(|record| crate::access::event_visible_to(record, &caller))
        .map(record_to_event)
        .collect();
    Ok(Json(events))
}

pub async fn get_event(
    headers: axum::http::HeaderMap,
    State(state): State<Arc<DbPool>>,
    Path(id): Path<Uuid>,
) -> Result<Json<CalendarEvent>, StatusCode> {
    let pool = state.clone();
    let caller = crate::access::CallerIdentity::from_headers(&headers);
    let scope = write_scope_from_headers(&state, &headers).require_workspace()?;
    let (org_id, bot_id) = (scope.org_id, scope.bot_id);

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
        .filter(|record| crate::access::event_visible_to(record, &caller))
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
    let timezone = crate::recurrence::validate_timezone(input.timezone.as_deref())?;
    crate::recurrence::parse_recurrence_scope(input.recurrence_scope.as_deref())?;
    let pool = state.clone();
    let scope = write_scope_from_headers(&state, &headers).require_workspace()?;
    let (org_id, bot_id) = (scope.org_id, scope.bot_id);
    let visibility = crate::access::normalize_event_visibility(input.visibility.as_deref())?;
    let caller = crate::access::CallerIdentity::from_headers(&headers);
    let owner_id = crate::access::resolve_caller_user_id(&state, &caller).await;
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
    crate::access::stamp_owner_metadata(&mut metadata, &caller);
    crate::recurrence::stamp_timezone(&mut metadata, timezone.as_deref());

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
        visibility,
        busy_status: "busy".to_string(),
        reminders,
        attendees: serde_json::to_value(&attendees).unwrap_or(serde_json::json!([])),
        conference_data: None,
        metadata,
        created_at: now,
        updated_at: now,
        timezone,
        recurrence_original_start: None,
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
    let recurrence_scope =
        crate::recurrence::parse_recurrence_scope(input.recurrence_scope.as_deref())?;
    let timezone = crate::recurrence::validate_timezone(input.timezone.as_deref())?;
    let pool = state.clone();
    let scope = write_scope_from_headers(&state, &headers).require_workspace()?;
    let (org_id, bot_id) = (scope.org_id, scope.bot_id);
    let caller = crate::access::CallerIdentity::from_headers(&headers);
    let visibility_update = match input.visibility.as_deref() {
        Some(_) => Some(crate::access::normalize_event_visibility(
            input.visibility.as_deref(),
        )?),
        None => None,
    };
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
        let headers = headers.clone();
        let caller = caller.clone();
        tokio::task::spawn_blocking(move || -> Result<Option<Uuid>, crate::sharing::CalendarWriteError> {
            let mut conn = pool.get().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
            let record = calendar_events::table
                .filter(calendar_events::org_id.eq(org_id))
                .filter(calendar_events::bot_id.eq(bot_id))
                .find(id)
                .first::<CalendarEventRecord>(&mut conn)
                .optional()
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
            let Some(record) = record else {
                return Ok(None);
            };
            if !crate::access::event_visible_to(&record, &caller) {
                return Err(StatusCode::NOT_FOUND.into());
            }
            let permission = crate::sharing::permission_for_caller(
                &mut conn,
                record.calendar_id,
                &headers,
            )
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
            if permission.as_deref() == Some("read") {
                return Err(crate::sharing::CalendarWriteError::read_only());
            }
            if !crate::access::event_writable(&record, &caller, permission.as_deref()) {
                return Err(StatusCode::FORBIDDEN.into());
            }
            Ok(Some(record.calendar_id))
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
    let requested_resource = input.resource_id.filter(|id| !id.is_nil());
    let caller_subject = botsecurity_core::tenant::user_id_from_request(&headers);
    let caller_email = botsecurity_core::tenant::email_from_request(&headers);
    let material_input = input.clone();
    let updated_attendees = attendees.clone();

    let result = tokio::task::spawn_blocking(move || -> Result<_, StatusCode> {
        let mut conn = pool.get().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        crate::recurrence::apply_event_update(
            &mut conn,
            crate::recurrence::EventUpdateInput {
                org_id,
                bot_id,
                event_id: id,
                scope: recurrence_scope,
                input: &material_input,
                title,
                attendees_json,
                reminders_json,
                reminder_minutes,
                organizer_email: organizer_for_update
                    .as_ref()
                    .map(|value| value.email.clone()),
                target_calendar_id,
                timezone,
                visibility: visibility_update,
                requested_resource,
                caller_subject,
                caller_email,
            },
        )
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let crate::recurrence::EventUpdateResult {
        updated,
        sequence,
        changed,
    } = result.map_err(crate::sharing::CalendarWriteError::from)?;
    crate::invitations::sync_attendees(&state, updated.id, &updated_attendees, true);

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
