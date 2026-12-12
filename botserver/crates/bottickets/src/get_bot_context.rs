use super::*;

/// #3076 — a linked contact lives in `custom_fields.contact_id`; mirror each
/// ticket event onto that contact's XRM timeline so both users see it there.
fn linked_contact_id(ticket: &SupportTicket) -> Option<Uuid> {
    ticket
        .custom_fields
        .get("contact_id")
        .and_then(|value| value.as_str())
        .and_then(|raw| Uuid::parse_str(raw).ok())
}

pub(super) fn record_contact_activity(
    conn: &mut diesel::PgConnection,
    ticket: &SupportTicket,
    branch_id: Uuid,
    activity_type: &str,
    subject: String,
) {
    let Some(contact_id) = linked_contact_id(ticket) else {
        return;
    };
    if let Err(e) = diesel::insert_into(xrm_activities::table)
        .values((
            xrm_activities::id.eq(Uuid::new_v4()),
            xrm_activities::org_id.eq(ticket.org_id),
            xrm_activities::bot_id.eq(ticket.bot_id),
            xrm_activities::branch_id.eq(branch_id),
            xrm_activities::contact_id.eq(Some(contact_id)),
            xrm_activities::activity_type.eq(activity_type),
            xrm_activities::subject.eq(Some(subject)),
            xrm_activities::description.eq(ticket.description.clone()),
            xrm_activities::created_at.eq(Utc::now()),
        ))
        .execute(conn)
    {
        log::warn!("could not mirror ticket {} on contact timeline: {e}", ticket.ticket_number);
    }
}

pub(super) fn get_bot_context(state: &Arc<TicketsState>) -> Uuid {
    let Ok(mut conn) = state.pool.get() else {
        return Uuid::nil();
    };
    let bid: Uuid = bots::table
        .filter(bots::is_default_for_branch.eq(true))
        .order(bots::created_at.asc())
        .select(bots::branch_id)
        .first(&mut conn)
        .unwrap_or(Uuid::nil());
    bid
}
pub(super) fn org_and_bot(conn: &mut diesel::PgConnection, branch_id: Uuid) -> (Uuid, Uuid) {
    bots::table
        .filter(bots::branch_id.eq(branch_id))
        .select((bots::org_id, bots::id))
        .first(conn)
        .unwrap_or((Uuid::nil(), Uuid::nil()))
}
pub(super) fn generate_ticket_number(conn: &mut diesel::PgConnection, branch_id: Uuid) -> String {
    let count: i64 = support_tickets::table
        .filter(support_tickets::branch_id.eq(branch_id))
        .count()
        .get_result(conn)
        .unwrap_or(0);
    format!("TKT-{:06}", count + 1)
}
/// Accepts both JSON (API clients) and urlencoded payloads (plain HTML forms
/// and HTMX's default encoding). Requiring JSON alone made every HTMX form
/// submission fail with 415 Unsupported Media Type.
pub(super) fn decode_create_ticket(
    headers: &axum::http::HeaderMap,
    body: &[u8],
) -> Result<CreateTicketRequest, (StatusCode, String)> {
    let is_json = headers
        .get(axum::http::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|ct| ct.to_ascii_lowercase().contains("json"));
    if is_json {
        serde_json::from_slice(body)
            .map_err(|e| (StatusCode::BAD_REQUEST, format!("Invalid JSON body: {e}")))
    } else {
        serde_urlencoded::from_bytes(body)
            .map_err(|e| (StatusCode::BAD_REQUEST, format!("Invalid form body: {e}")))
    }
}
pub async fn create_ticket(
    State(state): State<Arc<TicketsState>>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> Result<Json<SupportTicket>, (StatusCode, String)> {
    let req = decode_create_ticket(&headers, &body)?;
    let mut conn = state.pool.get().map_err(|e| {
        (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}"))
    })?;

    let branch_id = tenant_branch(&state, &headers, &mut conn);
    let id = Uuid::new_v4();
    let now = Utc::now();
    let ticket_number = generate_ticket_number(&mut conn, branch_id);
    let (org_id, bot_id) = org_and_bot(&mut conn, branch_id);

    let due_date = req
        .due_date
        .and_then(|d| DateTime::parse_from_rfc3339(&d).ok())
        .map(|d| d.with_timezone(&Utc));

    let tags = match req.tags {
        Some(tags) => tags,
        None => Vec::new(),
    };

    let mut custom_fields = serde_json::json!({});
    if let Some(contact_id) = req.contact_id {
        custom_fields["contact_id"] = serde_json::json!(contact_id.to_string());
    }

    let ticket = SupportTicket {
        id,
        org_id,
        bot_id,
        ticket_number,
        subject: req.subject,
        description: req.description,
        status: "open".to_string(),
        priority: req.priority.unwrap_or_else(|| "medium".to_string()),
        category: req.category,
        source: req.source.unwrap_or_else(|| "web".to_string()),
        requester_id: None,
        requester_email: req.requester_email,
        requester_name: req.requester_name,
        assignee_id: req.assignee_id,
        team_id: None,
        due_date,
        first_response_at: None,
        resolved_at: None,
        closed_at: None,
        satisfaction_rating: None,
        record_type: req.record_type.clone().unwrap_or_else(|| "ticket".to_string()),
        tags: tags.into_iter().map(Some).collect(),
        custom_fields,
        created_at: now,
        updated_at: now,
        branch_id: Some(branch_id),
    };

    diesel::insert_into(support_tickets::table)
        .values(&ticket)
        .execute(&mut conn)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Insert error: {e}")))?;

    record_contact_activity(
        &mut conn,
        &ticket,
        branch_id,
        "ticket",
        format!("Ticket #{} opened: {}", ticket.ticket_number, ticket.subject),
    );

    Ok(Json(ticket))
}
pub async fn list_tickets(
    State(state): State<Arc<TicketsState>>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> Result<Json<Vec<SupportTicket>>, (StatusCode, String)> {
    let mut conn = state.pool.get().map_err(|e| {
        (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}"))
    })?;

    let branch_id = tenant_branch(&state, &headers, &mut conn);
    let limit = query.limit.unwrap_or(50);
    let offset = query.offset.unwrap_or(0);

    let mut q = support_tickets::table
        .filter(support_tickets::branch_id.eq(branch_id))
        .into_boxed();

    if let Some(status) = query.status {
        q = q.filter(support_tickets::status.eq(status));
    }

    if let Some(priority) = query.priority {
        q = q.filter(support_tickets::priority.eq(priority));
    }

    if let Some(category) = query.category {
        q = q.filter(support_tickets::category.eq(category));
    }

    if let Some(assignee_id) = query.assignee_id {
        q = q.filter(support_tickets::assignee_id.eq(assignee_id));
    }

    if let Some(search) = query.search {
        let pattern = format!("%{search}%");
        q = q.filter(
            support_tickets::subject
                .ilike(pattern.clone())
                .or(support_tickets::description.ilike(pattern.clone()))
                .or(support_tickets::ticket_number.ilike(pattern)),
        );
    }

    let tickets: Vec<SupportTicket> = q
        .order(support_tickets::created_at.desc())
        .limit(limit)
        .offset(offset)
        .load(&mut conn)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Query error: {e}")))?;

    Ok(Json(tickets))
}
pub async fn get_ticket(
    State(state): State<Arc<TicketsState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<SupportTicket>, (StatusCode, String)> {
    let mut conn = state.pool.get().map_err(|e| {
        (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}"))
    })?;

    let branch_id = tenant_branch(&state, &headers, &mut conn);
    let ticket: SupportTicket = scoped_ticket(id, branch_id)
        .first(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "Ticket not found".to_string()))?;

    Ok(Json(ticket))
}
pub async fn get_ticket_with_comments(
    State(state): State<Arc<TicketsState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<TicketWithComments>, (StatusCode, String)> {
    let mut conn = state.pool.get().map_err(|e| {
        (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}"))
    })?;

    let branch_id = tenant_branch(&state, &headers, &mut conn);
    let ticket: SupportTicket = scoped_ticket(id, branch_id)
        .first(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "Ticket not found".to_string()))?;

    let comments: Vec<TicketComment> = ticket_comments::table
        .filter(ticket_comments::ticket_id.eq(id))
        .order(ticket_comments::created_at.asc())
        .load(&mut conn)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Query error: {e}")))?;

    Ok(Json(TicketWithComments { ticket, comments }))
}
pub async fn update_ticket(
    State(state): State<Arc<TicketsState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateTicketRequest>,
) -> Result<Json<SupportTicket>, (StatusCode, String)> {
    let mut conn = state.pool.get().map_err(|e| {
        (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}"))
    })?;

    let branch_id = tenant_branch(&state, &headers, &mut conn);
    let now = Utc::now();

    // 404 before any write: a ticket from another branch is not addressable.
    let existing = scoped_ticket(id, branch_id)
        .first::<SupportTicket>(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "Ticket not found".to_string()))?;

    // #3076 — `status` was accepted by the request but never persisted.
    if let Some(status) = req.status.clone() {
        let resolved_at = if status == "resolved" || status == "closed" {
            Some(now)
        } else {
            None
        };
        diesel::update(scoped_ticket(id, branch_id))
            .set((
                support_tickets::status.eq(status.clone()),
                support_tickets::resolved_at.eq(resolved_at),
            ))
            .execute(&mut conn)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Update error: {e}")))?;
        let mut updated = existing.clone();
        updated.status = status.clone();
        record_contact_activity(
            &mut conn,
            &updated,
            branch_id,
            "ticket",
            format!("Ticket #{} status → {status}", updated.ticket_number),
        );
    }

    diesel::update(scoped_ticket(id, branch_id))
        .set(support_tickets::updated_at.eq(now))
        .execute(&mut conn)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Update error: {e}")))?;

    if let Some(subject) = req.subject {
        diesel::update(scoped_ticket(id, branch_id))
            .set(support_tickets::subject.eq(subject))
            .execute(&mut conn)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Update error: {e}")))?;
    }

    if let Some(description) = req.description {
        diesel::update(scoped_ticket(id, branch_id))
            .set(support_tickets::description.eq(description))
            .execute(&mut conn)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Update error: {e}")))?;
    }

    if let Some(priority) = req.priority {
        diesel::update(scoped_ticket(id, branch_id))
            .set(support_tickets::priority.eq(priority))
            .execute(&mut conn)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Update error: {e}")))?;
    }

    if let Some(category) = req.category {
        diesel::update(scoped_ticket(id, branch_id))
            .set(support_tickets::category.eq(category))
            .execute(&mut conn)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Update error: {e}")))?;
    }

    if let Some(assignee_id) = req.assignee_id {
        diesel::update(scoped_ticket(id, branch_id))
            .set(support_tickets::assignee_id.eq(Some(assignee_id)))
            .execute(&mut conn)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Update error: {e}")))?;
    }

    if let Some(tags) = req.tags {
        diesel::update(scoped_ticket(id, branch_id))
            .set(support_tickets::tags.eq(tags))
            .execute(&mut conn)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Update error: {e}")))?;
    }

    get_ticket(State(state), headers, Path(id)).await
}
pub async fn assign_ticket(
    State(state): State<Arc<TicketsState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(req): Json<AssignTicketRequest>,
) -> Result<Json<SupportTicket>, (StatusCode, String)> {
    let mut conn = state.pool.get().map_err(|e| {
        (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}"))
    })?;

    let branch_id = tenant_branch(&state, &headers, &mut conn);

    // 404 before resolving the assignee: a foreign ticket id must not be
    // confirmed to exist, and must never be mutated.
    if scoped_ticket(id, branch_id)
        .first::<SupportTicket>(&mut conn)
        .is_err()
    {
        return Err((StatusCode::NOT_FOUND, "Ticket not found".to_string()));
    }

    let assignee_id = if let Some(assignee_id) = req.assignee_id {
        assignee_id
    } else if let Some(assignee) = req.assignee {
        let value = assignee.trim();
        if value.is_empty() {
            return Err((StatusCode::BAD_REQUEST, "assignee cannot be empty".to_string()));
        }
        resolve_user_id(&mut conn, value)?
    } else {
        return Err((StatusCode::BAD_REQUEST, "assignee_id or assignee required".to_string()));
    };

    let now = Utc::now();

    diesel::update(scoped_ticket(id, branch_id))
        .set((
            support_tickets::assignee_id.eq(Some(assignee_id)),
            support_tickets::updated_at.eq(now),
        ))
        .execute(&mut conn)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Update error: {e}")))?;

    get_ticket(State(state), headers, Path(id)).await
}
pub(super) fn resolve_user_id(conn: &mut diesel::PgConnection, value: &str) -> Result<Uuid, (StatusCode, String)> {
    use diesel::prelude::*;

    #[derive(diesel::QueryableByName)]
    struct UserIdRow {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
    }

    let value_like = format!("%{value}%");
    let row: Result<UserIdRow, diesel::result::Error> = diesel::sql_query(
        "SELECT id FROM users WHERE LOWER(email) = LOWER($1) OR LOWER(username) = LOWER($1) OR LOWER(username) LIKE LOWER($2) LIMIT 1",
    )
    .bind::<diesel::sql_types::Text, _>(value)
    .bind::<diesel::sql_types::Text, _>(&value_like)
    .get_result(conn);

    match row {
        Ok(row) => Ok(row.id),
        Err(diesel::result::Error::NotFound) => Err((
            StatusCode::NOT_FOUND,
            format!("No user found matching '{value}'. Use an existing user email or username."),
        )),
        Err(e) => Err((StatusCode::INTERNAL_SERVER_ERROR, format!("Query error: {e}"))),
    }
}

#[cfg(test)]
#[path = "get_bot_context_tests.rs"]
mod get_bot_context_tests;
