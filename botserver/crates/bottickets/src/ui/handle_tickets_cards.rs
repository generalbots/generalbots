use super::*;

pub(super) async fn handle_tickets_cards(
    State(state): State<Arc<TicketsState>>,
    headers: HeaderMap,
    Query(query): Query<StatusQuery>,
) -> impl IntoResponse {
    let Ok(mut conn) = state.pool.get() else {
        return Html(render_empty_state("🎫", "No tickets", "Unable to load tickets"));
    };

    let branch_id = tenant_branch(&state, &headers, &mut conn);

    let mut q = support_tickets::table
        .filter(support_tickets::branch_id.eq(branch_id))
        .into_boxed();

    if let Some(status) = query.status {
        if status != "all" {
            q = q.filter(support_tickets::status.eq(status));
        }
    }

    let tickets: Vec<SupportTicket> = match q
        .order(support_tickets::created_at.desc())
        .limit(20)
        .load(&mut conn)
    {
        Ok(tickets) => tickets,
        Err(e) => {
            log::error!("Failed to load ticket cards: {e}");
            Vec::new()
        }
    };

    if tickets.is_empty() {
        return Html(render_empty_state(
            "🎫",
            "No tickets",
            "No tickets match your criteria",
        ));
    }

    let mut html = String::from("<div class=\"tickets-grid\">");
    for ticket in &tickets {
        html.push_str(&render_ticket_card(ticket));
    }
    html.push_str("</div>");

    Html(html)
}
pub(super) async fn handle_tickets_search(
    State(state): State<Arc<TicketsState>>,
    headers: HeaderMap,
    Query(query): Query<SearchQuery>,
) -> impl IntoResponse {
    let Ok(mut conn) = state.pool.get() else {
        return Html(render_empty_state("🔍", "Search error", "Unable to search tickets"));
    };

    let branch_id = tenant_branch(&state, &headers, &mut conn);

    let search_term = match query.q {
        Some(term) => term,
        None => String::new(),
    };
    if search_term.is_empty() {
        return Html(render_empty_state(
            "🔍",
            "Enter search term",
            "Type to search tickets",
        ));
    }

    let pattern = format!("%{search_term}%");

    let tickets: Vec<SupportTicket> = match support_tickets::table
        .filter(support_tickets::branch_id.eq(branch_id))
        .filter(
            support_tickets::subject
                .ilike(pattern.clone())
                .or(support_tickets::description.ilike(pattern.clone()))
                .or(support_tickets::ticket_number.ilike(pattern)),
        )
        .order(support_tickets::created_at.desc())
        .limit(20)
        .load(&mut conn)
    {
        Ok(tickets) => tickets,
        Err(e) => {
            log::error!("Failed to search tickets: {e}");
            Vec::new()
        }
    };

    if tickets.is_empty() {
        return Html(render_empty_state(
            "🔍",
            "No results",
            "No tickets match your search",
        ));
    }

    let mut html = String::from("<div class=\"search-results\">");
    for ticket in &tickets {
        html.push_str(&render_ticket_card(ticket));
    }
    html.push_str("</div>");

    Html(html)
}
pub(super) async fn handle_ticket_detail(
    State(state): State<Arc<TicketsState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> impl IntoResponse {
    let Ok(mut conn) = state.pool.get() else {
        return Html(render_empty_state("❌", "Error", "Unable to load ticket"));
    };

    let branch_id = tenant_branch(&state, &headers, &mut conn);

    let ticket: Result<SupportTicket, _> = scoped_ticket(id, branch_id).first(&mut conn);

    let Ok(ticket) = ticket else {
        return Html(render_empty_state("❌", "Not found", "Ticket not found"));
    };

    let sla = {
        let policies: Vec<crate::TicketSlaPolicy> = match ticket_sla_policies::table
            .filter(ticket_sla_policies::branch_id.eq(Some(branch_id)))
            .filter(ticket_sla_policies::is_active.eq(true))
            .load(&mut conn)
        {
            Ok(policies) => policies,
            Err(error) => {
                log::error!("Failed to load SLA policies for ticket detail {id}: {error}");
                Vec::new()
            }
        };
        queue_entry(&ticket, &policies, ChronoUtc::now())
    };

    let comments: Vec<TicketComment> = match ticket_comments::table
        .filter(ticket_comments::ticket_id.eq(id))
        .order(ticket_comments::created_at.asc())
        .load(&mut conn)
    {
        Ok(comments) => comments,
        Err(e) => {
            log::error!("Failed to load comments for ticket detail {id}: {e}");
            Vec::new()
        }
    };

    let requester = ticket
        .requester_name
        .as_deref()
        .or(ticket.requester_email.as_deref())
        .unwrap_or("Unknown");

    let description = ticket
        .description
        .as_deref()
        .unwrap_or("No description provided");

    let created = ticket.created_at.format("%Y-%m-%d %H:%M:%S").to_string();
    let updated = ticket.updated_at.format("%Y-%m-%d %H:%M:%S").to_string();
    let category = ticket.category.as_deref().unwrap_or("-");

    let requester_email = ticket.requester_email.as_deref().unwrap_or("");
    let email_action = if requester_email.trim().is_empty() {
        String::new()
    } else {
        format!(
            "<button type=\"button\" class=\"btn btn-secondary\" data-gb-send-email data-to=\"{email}\" data-app=\"tickets\" data-entity=\"ticket\" data-record-id=\"{id}\" data-record-label=\"{label}\" data-i18n-title=\"contacts-action-send-email\" data-i18n-aria-label=\"contacts-action-send-email\"><span data-i18n=\"contacts-action-send-email\"></span></button>",
            email = html_escape(requester_email),
            id = ticket.id,
            label = html_escape(&format!("{}: {}", ticket.ticket_number, ticket.subject)),
        )
    };

    let sla_state = sla.state.key();
    let sla_badge = state_badge(sla.state);
    let sla_deadline = sla.deadline.to_rfc3339();
    let sla_kind = sla.kind;
    let status_raw = html_escape(&ticket.status);
    let priority_raw = html_escape(&ticket.priority);
    let due_raw = ticket
        .due_date
        .map(|value| value.to_rfc3339())
        .unwrap_or_default();
    let assignee_state = if ticket.assignee_id.is_some() {
        "assigned"
    } else {
        "unassigned"
    };

    let mut comments_html = String::new();
    for comment in &comments {
        let author = comment
            .author_name
            .as_deref()
            .or(comment.author_email.as_deref())
            .unwrap_or("Unknown");
        let comment_time = comment.created_at.format("%Y-%m-%d %H:%M").to_string();
        let internal_class = if comment.is_internal { " internal" } else { "" };
        let internal_badge = if comment.is_internal {
            "<span class=\"badge badge-warning\">Internal</span>"
        } else {
            ""
        };

        comments_html.push_str(&format!(
            "<div class=\"comment{}\">\
            <div class=\"comment-header\">\
            <span class=\"comment-author\">{}</span>\
            <span class=\"comment-time\">{}</span>\
            {}\
            </div>\
            <div class=\"comment-body\">{}</div>\
            </div>",
            internal_class,
            html_escape(author),
            comment_time,
            internal_badge,
            html_escape(&comment.content),
        ));
    }

    let html = format!(
        "<div class=\"ticket-detail\" data-ticket-id=\"{}\" data-status=\"{}\" \
        data-priority=\"{}\" data-due=\"{}\" data-assignee=\"{}\" \
        data-sla-state=\"{}\" data-sla-deadline=\"{}\" data-sla-kind=\"{}\">\
        <div class=\"ticket-detail-header\">\
        <h2>{}: {}</h2>\
        <div class=\"ticket-badges\">\
        {}\
        {}\
        {}\
        </div>\
        </div>\
        <div class=\"ticket-detail-meta\">\
        <div class=\"meta-item\">\
        <label>Requester</label>\
        <span>{}</span>\
        </div>\
        <div class=\"meta-item\">\
        <label>Created</label>\
        <span>{}</span>\
        </div>\
        <div class=\"meta-item\">\
        <label>Updated</label>\
        <span>{}</span>\
        </div>\
        <div class=\"meta-item\">\
        <label>Category</label>\
        <span>{}</span>\
        </div>\
        </div>\
        <div class=\"ticket-detail-description\">\
        <h3>Description</h3>\
        <p>{}</p>\
        </div>\
        <div class=\"ticket-detail-actions\">\
        {}\
        <button class=\"btn btn-success\" hx-put=\"/api/tickets/{}/resolve\" hx-swap=\"none\">Resolve</button>\
        <button class=\"btn btn-secondary\" hx-put=\"/api/tickets/{}/close\" hx-swap=\"none\">Close</button>\
        <button class=\"btn btn-warning\" hx-put=\"/api/tickets/{}/reopen\" hx-swap=\"none\">Reopen</button>\
        </div>\
        <div class=\"ticket-comments\">\
        <h3>Comments ({})</h3>\
        {}\
        <form class=\"comment-form\" data-ticket-id=\"{}\" hx-post=\"/api/ui/tickets/{}/comments\" hx-target=\"#ticket-detail\" hx-swap=\"innerHTML\">\
        <textarea name=\"content\" placeholder=\"Add a comment...\" required></textarea>\
        <div class=\"comment-form-actions\">\
        <label>\
        <input type=\"checkbox\" name=\"is_internal\" value=\"true\">\
        Internal note\
        </label>\
        <button type=\"submit\" class=\"btn btn-primary\">Add Comment</button>\
        </div>\
        </form>\
        </div>\
        </div>",
        ticket.id,
        status_raw,
        priority_raw,
        due_raw,
        assignee_state,
        sla_state,
        sla_deadline,
        sla_kind,
        html_escape(&ticket.ticket_number),
        html_escape(&ticket.subject),
        status_badge(&ticket.status),
        priority_badge(&ticket.priority),
        sla_badge,
        html_escape(requester),
        created,
        updated,
        html_escape(category),
        html_escape(description),
        email_action,
        ticket.id,
        ticket.id,
        ticket.id,
        comments.len(),
        comments_html,
        ticket.id,
        ticket.id,
    );

    Html(html)
}
pub(super) async fn handle_ticket_comments(
    State(state): State<Arc<TicketsState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> impl IntoResponse {
    let Ok(mut conn) = state.pool.get() else {
        return Html("<p>Unable to load comments</p>".to_string());
    };

    let branch_id = tenant_branch(&state, &headers, &mut conn);

    // Comments inherit the ticket's branch: a foreign id renders "not found".
    if scoped_ticket(id, branch_id)
        .first::<SupportTicket>(&mut conn)
        .is_err()
    {
        return Html("<p class=\"no-comments\">Ticket not found</p>".to_string());
    }

    let comments: Vec<TicketComment> = match ticket_comments::table
        .filter(ticket_comments::ticket_id.eq(id))
        .order(ticket_comments::created_at.asc())
        .load(&mut conn)
    {
        Ok(comments) => comments,
        Err(e) => {
            log::error!("Failed to load comments for ticket {id}: {e}");
            Vec::new()
        }
    };

    if comments.is_empty() {
        return Html("<p class=\"no-comments\">No comments yet</p>".to_string());
    }

    let mut html = String::new();
    for comment in &comments {
        let author = comment
            .author_name
            .as_deref()
            .or(comment.author_email.as_deref())
            .unwrap_or("Unknown");
        let comment_time = comment.created_at.format("%Y-%m-%d %H:%M").to_string();
        let internal_class = if comment.is_internal { " internal" } else { "" };

        html.push_str(&format!(
            "<div class=\"comment{}\">\
            <div class=\"comment-header\">\
            <span class=\"comment-author\">{}</span>\
            <span class=\"comment-time\">{}</span>\
            </div>\
            <div class=\"comment-body\">{}</div>\
            </div>",
            internal_class,
            html_escape(author),
            comment_time,
            html_escape(&comment.content),
        ));
    }

    Html(html)
}
