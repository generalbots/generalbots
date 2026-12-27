use super::*;
use crate::get_bot_context::record_contact_activity;

fn persist_kb_links(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    ids: &[Uuid],
) -> Result<serde_json::Value, (StatusCode, String)> {
    #[derive(diesel::QueryableByName)]
    struct KbTitleRow {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)]
        title: String,
    }

    let mut links = Vec::new();
    for kb_id in normalize_kb_ids(ids) {
        let row: Result<KbTitleRow, diesel::result::Error> = diesel::sql_query(
            "SELECT id, title FROM ticket_kb_articles WHERE id = $1 AND branch_id = $2 AND is_published = TRUE",
        )
        .bind::<diesel::sql_types::Uuid, _>(kb_id)
        .bind::<diesel::sql_types::Uuid, _>(branch_id)
        .get_result(conn);
        match row {
            Ok(row) => links.push(serde_json::json!({
                "id": row.id.to_string(),
                "title": row.title,
            })),
            Err(diesel::result::Error::NotFound) => {
                return Err((
                    StatusCode::BAD_REQUEST,
                    format!("KB article not found: {kb_id}"),
                ));
            }
            Err(e) => {
                log::error!("Failed to resolve KB link {kb_id}: {e}");
                return Err((
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Could not resolve the KB article".to_string(),
                ));
            }
        }
    }
    Ok(serde_json::Value::Array(links))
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

    if let Some(subject) = req.subject.as_deref() {
        if subject.trim().is_empty() {
            return Err((StatusCode::BAD_REQUEST, "subject cannot be empty".to_string()));
        }
        diesel::update(scoped_ticket(id, branch_id))
            .set(support_tickets::subject.eq(subject.trim()))
            .execute(&mut conn)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Update error: {e}")))?;
    }

    if let Some(description) = req.description {
        diesel::update(scoped_ticket(id, branch_id))
            .set(support_tickets::description.eq(Some(description)))
            .execute(&mut conn)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Update error: {e}")))?;
    }

    if let Some(raw_status) = req.status.as_deref() {
        let status = normalize_status(raw_status)?;
        let (resolved_at, closed_at) = status_timestamps(
            &status,
            now,
            existing.resolved_at,
            existing.closed_at,
        );
        diesel::update(scoped_ticket(id, branch_id))
            .set((
                support_tickets::status.eq(&status),
                support_tickets::resolved_at.eq(resolved_at),
                support_tickets::closed_at.eq(closed_at),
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

    if let Some(raw_priority) = req.priority.as_deref() {
        let priority = normalize_priority(raw_priority)?;
        diesel::update(scoped_ticket(id, branch_id))
            .set(support_tickets::priority.eq(priority))
            .execute(&mut conn)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Update error: {e}")))?;
    }

    if let Some(category) = req.category {
        let value = category.trim();
        let category_value = if value.is_empty() { None } else { Some(value.to_string()) };
        diesel::update(scoped_ticket(id, branch_id))
            .set(support_tickets::category.eq(category_value))
            .execute(&mut conn)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Update error: {e}")))?;
    }

    if let Some(assignee_id) = req.assignee_id {
        diesel::update(scoped_ticket(id, branch_id))
            .set(support_tickets::assignee_id.eq(Some(assignee_id)))
            .execute(&mut conn)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Update error: {e}")))?;
    } else if req.clear_assignee.unwrap_or(false) {
        diesel::update(scoped_ticket(id, branch_id))
            .set(support_tickets::assignee_id.eq(None::<Uuid>))
            .execute(&mut conn)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Update error: {e}")))?;
    }

    if let Some(tags) = req.tags {
        let normalized: Vec<Option<String>> =
            normalize_tags(&tags).into_iter().map(Some).collect();
        diesel::update(scoped_ticket(id, branch_id))
            .set(support_tickets::tags.eq(normalized))
            .execute(&mut conn)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Update error: {e}")))?;
    }

    if let Some(raw_due) = req.due_date.as_deref() {
        let due_date = parse_due_date(raw_due)?;
        diesel::update(scoped_ticket(id, branch_id))
            .set(support_tickets::due_date.eq(due_date))
            .execute(&mut conn)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Update error: {e}")))?;
    }

    if let Some(ids) = req.kb_article_ids.as_deref() {
        let links = persist_kb_links(&mut conn, branch_id, ids)?;
        let mut custom_fields = existing.custom_fields.clone();
        if !custom_fields.is_object() {
            custom_fields = serde_json::json!({});
        }
        custom_fields["kb_links"] = links;
        diesel::update(scoped_ticket(id, branch_id))
            .set(support_tickets::custom_fields.eq(custom_fields))
            .execute(&mut conn)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Update error: {e}")))?;
    }

    diesel::update(scoped_ticket(id, branch_id))
        .set(support_tickets::updated_at.eq(now))
        .execute(&mut conn)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Update error: {e}")))?;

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

pub(super) fn resolve_user_id(
    conn: &mut diesel::PgConnection,
    value: &str,
) -> Result<Uuid, (StatusCode, String)> {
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
