use super::*;
use crate::reply_policy::{normalize_client_request_id, scoped_ticket_comment_request, ticket_timestamps_for_comment};
use diesel::OptionalExtension;

fn normalized_ticket_status(raw: &str) -> Option<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "open" => Some("open"),
        "pending" => Some("pending"),
        "resolved" => Some("resolved"),
        "closed" => Some("closed"),
        _ => None,
    }
}

pub async fn change_status(
    State(state): State<Arc<TicketsState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(req): Json<ChangeStatusRequest>,
) -> Result<Json<SupportTicket>, (StatusCode, String)> {
    let status = normalized_ticket_status(&req.status).ok_or_else(|| {
        (StatusCode::BAD_REQUEST, "Unsupported ticket status".to_string())
    })?;
    let mut conn = state.pool.get().map_err(|e| {
        (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}"))
    })?;

    let branch_id = tenant_branch(&state, &headers, &mut conn);
    let now = Utc::now();
    let status = normalize_status(&req.status)?;

    // 404 before any write: a ticket from another branch is not addressable.
    let existing: SupportTicket = scoped_ticket(id, branch_id)
        .first(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "Ticket not found".to_string()))?;

    let (resolved_at, closed_at) =
        status_timestamps(&status, now, existing.resolved_at, existing.closed_at);
    diesel::update(scoped_ticket(id, branch_id))
        .set((
            support_tickets::status.eq(&status),
            support_tickets::resolved_at.eq(resolved_at),
            support_tickets::closed_at.eq(closed_at),
            support_tickets::updated_at.eq(now),
        ))
        .execute(&mut conn)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Update error: {e}")))?;

    // #3076 — mirror the transition onto the linked XRM contact's timeline.
    let mut ticket = existing;
    ticket.status = status.clone();
    ticket.resolved_at = resolved_at;
    ticket.closed_at = closed_at;
    crate::get_bot_context::record_contact_activity(
        &mut conn,
        &ticket,
        branch_id,
        "ticket",
        format!("Ticket #{} status → {}", ticket.ticket_number, status),
    );

    get_ticket(State(state), headers, Path(id)).await
}

#[cfg(test)]
mod status_validation_tests {
    use super::normalized_ticket_status;

    #[test]
    fn only_supported_ticket_statuses_are_persisted() {
        for status in ["open", "pending", "resolved", "closed"] {
            assert_eq!(normalized_ticket_status(status), Some(status));
        }
        assert_eq!(normalized_ticket_status(" In Progress "), None);
        assert_eq!(normalized_ticket_status("unknown"), None);
    }

    #[test]
    fn status_normalization_returns_canonical_values() {
        assert_eq!(normalized_ticket_status(" RESOLVED "), Some("resolved"));
    }
}
pub async fn resolve_ticket(
    State(state): State<Arc<TicketsState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<SupportTicket>, (StatusCode, String)> {
    change_status(
        State(state),
        headers,
        Path(id),
        Json(ChangeStatusRequest {
            status: "resolved".to_string(),
            resolution: None,
        }),
    )
    .await
}
pub async fn close_ticket(
    State(state): State<Arc<TicketsState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<SupportTicket>, (StatusCode, String)> {
    change_status(
        State(state),
        headers,
        Path(id),
        Json(ChangeStatusRequest {
            status: "closed".to_string(),
            resolution: None,
        }),
    )
    .await
}
pub async fn reopen_ticket(
    State(state): State<Arc<TicketsState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<SupportTicket>, (StatusCode, String)> {
    let mut conn = state.pool.get().map_err(|e| {
        (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}"))
    })?;

    let branch_id = tenant_branch(&state, &headers, &mut conn);
    let now = Utc::now();

    // 404 before any write: a ticket from another branch is not addressable.
    if scoped_ticket(id, branch_id)
        .first::<SupportTicket>(&mut conn)
        .is_err()
    {
        return Err((StatusCode::NOT_FOUND, "Ticket not found".to_string()));
    }

    diesel::update(scoped_ticket(id, branch_id))
        .set((
            support_tickets::status.eq("open"),
            support_tickets::resolved_at.eq(None::<DateTime<Utc>>),
            support_tickets::closed_at.eq(None::<DateTime<Utc>>),
            support_tickets::updated_at.eq(now),
        ))
        .execute(&mut conn)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Update error: {e}")))?;

    get_ticket(State(state), headers, Path(id)).await
}
pub async fn delete_ticket(
    State(state): State<Arc<TicketsState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, (StatusCode, String)> {
    let mut conn = state.pool.get().map_err(|e| {
        (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}"))
    })?;

    let branch_id = tenant_branch(&state, &headers, &mut conn);

    let deleted = diesel::delete(scoped_ticket(id, branch_id))
        .execute(&mut conn)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Delete error: {e}")))?;

    if deleted == 0 {
        return Err((StatusCode::NOT_FOUND, "Ticket not found".to_string()));
    }

    Ok(StatusCode::NO_CONTENT)
}
pub async fn add_comment(
    State(state): State<Arc<TicketsState>>,
    headers: HeaderMap,
    Path(ticket_id): Path<Uuid>,
    Json(req): Json<CreateCommentRequest>,
) -> Result<Json<TicketComment>, (StatusCode, String)> {
    let mut conn = state.pool.get().map_err(|e| {
        (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}"))
    })?;

    let branch_id = tenant_branch(&state, &headers, &mut conn);
    let client_request_id = normalize_client_request_id(req.client_request_id.as_deref())?;
    let attachments = normalize_attachments(req.attachments.as_ref())?;

    let id = Uuid::new_v4();
    let now = Utc::now();

    let comment = TicketComment {
        id,
        ticket_id,
        author_id: None,
        author_name: req.author_name,
        author_email: req.author_email,
        content: req.content,
        is_internal: req.is_internal.unwrap_or(false),
        attachments,
        created_at: now,
        client_request_id,
    };

    let public_reply = !comment.is_internal;
    let comment = store_ticket_comment(&mut conn, branch_id, comment, public_reply)?;

    Ok(Json(comment))
}

pub(crate) fn store_ticket_comment(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    mut comment: TicketComment,
    counts_as_response: bool,
) -> Result<TicketComment, (StatusCode, String)> {
    conn.transaction(|conn| {
        let id = comment.ticket_id;
        // Serialize replies for this ticket before assigning their timestamps.
        let ticket: SupportTicket = scoped_ticket(id, branch_id).for_update().first(conn)?;
        if let Some(client_request_id) = comment.client_request_id.as_deref() {
            if let Some(existing) = scoped_ticket_comment_request(id, client_request_id)
                .order(ticket_comments::created_at.asc())
                .first::<TicketComment>(conn)
                .optional()?
            {
                // Response lost after commit: the retry returns the committed
                // record without writing a second comment or moving the clock.
                return Ok(existing);
            }
        }
        comment.created_at = Utc::now();
        diesel::insert_into(ticket_comments::table).values(&comment).execute(conn)?;

        let (first_response, updated_at) = ticket_timestamps_for_comment(
            &ticket,
            comment.created_at,
            counts_as_response,
            comment.is_internal,
        );
        diesel::update(scoped_ticket(id, branch_id))
            .set((
                support_tickets::first_response_at.eq(first_response),
                support_tickets::updated_at.eq(updated_at),
            ))
            .execute(conn)?;
        Ok(comment)
    })
    .map_err(|error: diesel::result::Error| {
        if matches!(error, diesel::result::Error::NotFound) {
            return (StatusCode::NOT_FOUND, "Ticket not found".to_string());
        }
        log::error!("Failed to persist ticket comment: {error}");
        (StatusCode::INTERNAL_SERVER_ERROR, "Could not save the comment".to_string())
    })
}
pub async fn list_comments(
    State(state): State<Arc<TicketsState>>,
    headers: HeaderMap,
    Path(ticket_id): Path<Uuid>,
) -> Result<Json<Vec<TicketComment>>, (StatusCode, String)> {
    let mut conn = state.pool.get().map_err(|e| {
        (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}"))
    })?;

    let branch_id = tenant_branch(&state, &headers, &mut conn);

    if scoped_ticket(ticket_id, branch_id)
        .first::<SupportTicket>(&mut conn)
        .is_err()
    {
        return Err((StatusCode::NOT_FOUND, "Ticket not found".to_string()));
    }

    let comments: Vec<TicketComment> = ticket_comments::table
        .filter(ticket_comments::ticket_id.eq(ticket_id))
        .order(ticket_comments::created_at.asc())
        .load(&mut conn)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Query error: {e}")))?;

    Ok(Json(comments))
}
pub async fn get_ticket_stats(
    State(state): State<Arc<TicketsState>>,
    headers: HeaderMap,
) -> Result<Json<TicketStats>, (StatusCode, String)> {
    let mut conn = state.pool.get().map_err(|e| {
        (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}"))
    })?;

    let branch_id = tenant_branch(&state, &headers, &mut conn);

    let total_tickets: i64 = support_tickets::table
        .filter(support_tickets::branch_id.eq(branch_id))
        .count()
        .get_result(&mut conn)
        .unwrap_or(0);

    let open_tickets: i64 = support_tickets::table
        .filter(support_tickets::branch_id.eq(branch_id))
        .filter(support_tickets::status.eq("open"))
        .count()
        .get_result(&mut conn)
        .unwrap_or(0);

    let pending_tickets: i64 = support_tickets::table
        .filter(support_tickets::branch_id.eq(branch_id))
        .filter(support_tickets::status.eq("pending"))
        .count()
        .get_result(&mut conn)
        .unwrap_or(0);

    let resolved_tickets: i64 = support_tickets::table
        .filter(support_tickets::branch_id.eq(branch_id))
        .filter(support_tickets::status.eq("resolved"))
        .count()
        .get_result(&mut conn)
        .unwrap_or(0);

    let closed_tickets: i64 = support_tickets::table
        .filter(support_tickets::branch_id.eq(branch_id))
        .filter(support_tickets::status.eq("closed"))
        .count()
        .get_result(&mut conn)
        .unwrap_or(0);

    let now = Utc::now();
    let overdue_tickets: i64 = support_tickets::table
        .filter(support_tickets::branch_id.eq(branch_id))
        .filter(support_tickets::status.ne("closed"))
        .filter(support_tickets::status.ne("resolved"))
        .filter(support_tickets::due_date.lt(now))
        .count()
        .get_result(&mut conn)
        .unwrap_or(0);

    let stats = TicketStats {
        total_tickets,
        open_tickets,
        pending_tickets,
        resolved_tickets,
        closed_tickets,
        avg_resolution_hours: 0.0,
        overdue_tickets,
    };

    Ok(Json(stats))
}
pub async fn list_overdue_tickets(
    State(state): State<Arc<TicketsState>>,
    headers: HeaderMap,
) -> Result<Json<Vec<SupportTicket>>, (StatusCode, String)> {
    let mut conn = state.pool.get().map_err(|e| {
        (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}"))
    })?;

    let branch_id = tenant_branch(&state, &headers, &mut conn);
    let now = Utc::now();

    let tickets: Vec<SupportTicket> = support_tickets::table
        .filter(support_tickets::branch_id.eq(branch_id))
        .filter(support_tickets::status.ne("closed"))
        .filter(support_tickets::status.ne("resolved"))
        .filter(support_tickets::due_date.lt(now))
        .order(support_tickets::due_date.asc())
        .load(&mut conn)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Query error: {e}")))?;

    Ok(Json(tickets))
}
pub(super) type ScopedCannedResponses = diesel::dsl::Filter<
    diesel::dsl::Filter<
        ticket_canned_responses::table,
        diesel::dsl::Eq<ticket_canned_responses::branch_id, Option<Uuid>>,
    >,
    diesel::dsl::Eq<ticket_canned_responses::is_active, bool>,
>;

pub(super) fn scoped_canned_responses(branch_id: Uuid) -> ScopedCannedResponses {
    ticket_canned_responses::table
        .filter(ticket_canned_responses::branch_id.eq(Some(branch_id)))
        .filter(ticket_canned_responses::is_active.eq(true))
}

pub async fn list_canned_responses(
    State(state): State<Arc<TicketsState>>,
    headers: HeaderMap,
) -> Result<Json<Vec<TicketCannedResponse>>, (StatusCode, String)> {
    let mut conn = state.pool.get().map_err(|e| {
        (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}"))
    })?;

    let branch_id = tenant_branch(&state, &headers, &mut conn);
    let responses: Vec<TicketCannedResponse> = scoped_canned_responses(branch_id)
        .order(ticket_canned_responses::title.asc())
        .load(&mut conn)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Query error: {e}")))?;

    Ok(Json(responses))
}
pub async fn create_canned_response(
    State(state): State<Arc<TicketsState>>,
    headers: HeaderMap,
    Json(req): Json<CreateCannedResponseRequest>,
) -> Result<Json<TicketCannedResponse>, (StatusCode, String)> {
    let mut conn = state.pool.get().map_err(|e| {
        (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}"))
    })?;

    let title = req.title.trim().to_string();
    let content = req.content.trim().to_string();
    if title.is_empty() || content.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            "title and content are required".to_string(),
        ));
    }

    let branch_id = tenant_branch(&state, &headers, &mut conn);
    let id = Uuid::new_v4();
    let now = Utc::now();

    let (org_id, bot_id) = org_and_bot(&mut conn, branch_id);
    let response = TicketCannedResponse {
        id,
        org_id,
        bot_id,
        title,
        content,
        category: req.category,
        shortcut: req.shortcut,
        created_by: None,
        is_active: true,
        created_at: now,
        updated_at: now,
        branch_id: Some(branch_id),
    };

    diesel::insert_into(ticket_canned_responses::table)
        .values(&response)
        .execute(&mut conn)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Insert error: {e}")))?;

    Ok(Json(response))
}
