use super::*;

pub(super) fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#x27;")
}
pub(super) fn priority_badge(priority: &str) -> &'static str {
    match priority {
        "urgent" => "<span class=\"badge badge-danger\" data-i18n=\"tickets-priority-urgent\">Urgent</span>",
        "high" => "<span class=\"badge badge-warning\" data-i18n=\"tickets-priority-high\">High</span>",
        "medium" | "normal" => "<span class=\"badge badge-info\" data-i18n=\"tickets-priority-medium\">Medium</span>",
        "low" => "<span class=\"badge badge-secondary\" data-i18n=\"tickets-priority-low\">Low</span>",
        _ => "<span class=\"badge\">Unknown</span>",
    }
}
pub(super) fn status_badge(status: &str) -> &'static str {
    match status {
        "open" => "<span class=\"badge badge-primary\" data-i18n=\"tickets-status-open\">Open</span>",
        "pending" => "<span class=\"badge badge-warning\" data-i18n=\"tickets-pending\">Pending</span>",
        "in_progress" => "<span class=\"badge badge-info\" data-i18n=\"tickets-status-in-progress\">In progress</span>",
        "resolved" => "<span class=\"badge badge-success\" data-i18n=\"tickets-resolved\">Resolved</span>",
        "closed" => "<span class=\"badge badge-secondary\" data-i18n=\"tickets-status-closed\">Closed</span>",
        _ => "<span class=\"badge\">Unknown</span>",
    }
}
pub(super) fn render_empty_state(icon: &str, title: &str, description: &str) -> String {
    format!(
        "<div class=\"empty-state\">\
        <div class=\"empty-icon\">{}</div>\
        <h3>{}</h3>\
        <p>{}</p>\
        </div>",
        icon, title, description
    )
}
pub(super) fn render_ticket_row(ticket: &SupportTicket) -> String {
    let requester = ticket
        .requester_name
        .as_deref()
        .or(ticket.requester_email.as_deref())
        .unwrap_or("Unknown");

    let assignee = if ticket.assignee_id.is_some() {
        "<span data-i18n=\"tickets-queue-assigned\">Assigned</span>"
    } else {
        "<span data-i18n=\"tickets-context-unassigned\">Unassigned</span>"
    };

    let created = ticket.created_at.format("%Y-%m-%d %H:%M").to_string();
    let hash = "#";
    let assignee_state = if ticket.assignee_id.is_some() {
        "assigned"
    } else {
        "unassigned"
    };

    format!(
        "<tr class=\"ticket-row ticket-card\" data-id=\"{id}\" data-status=\"{status_raw}\" \
        data-priority=\"{priority_raw}\" data-due=\"{due}\" data-assignee=\"{assignee_state}\" \
        tabindex=\"0\" role=\"button\">\
        <td class=\"ticket-number\">{number}</td>\
        <td class=\"ticket-subject\">\
        <a href=\"{hash}\" hx-get=\"/api/ui/tickets/{id}\" hx-target=\"{hash}ticket-detail\" hx-swap=\"innerHTML\">{subject}</a>\
        </td>\
        <td class=\"ticket-requester\">{requester}</td>\
        <td class=\"ticket-status\">{status}</td>\
        <td class=\"ticket-priority\">{priority}</td>\
        <td class=\"ticket-assignee\">{assignee}</td>\
        <td class=\"ticket-created\">{created}</td>\
        <td class=\"ticket-actions\">\
        <button class=\"btn-icon\" hx-put=\"/api/tickets/{id}/resolve\" hx-swap=\"none\" title=\"Resolve\" data-i18n-title=\"tickets-detail-resolve\" data-i18n-aria-label=\"tickets-detail-resolve\">✓</button>\
        <button class=\"btn-icon\" hx-delete=\"/api/tickets/{id}\" hx-confirm=\"Delete this ticket?\" data-i18n-confirm=\"tickets-delete-confirm\" hx-swap=\"none\" title=\"Delete\" data-i18n-title=\"tickets-delete\" data-i18n-aria-label=\"tickets-delete\">×</button>\
        </td>\
        </tr>",
        id = ticket.id,
        hash = hash,
        number = html_escape(&ticket.ticket_number),
        subject = html_escape(&ticket.subject),
        requester = html_escape(requester),
        status = status_badge(&ticket.status),
        status_raw = html_escape(&ticket.status),
        priority = priority_badge(&ticket.priority),
        priority_raw = html_escape(&ticket.priority),
        due = ticket
            .due_date
            .map(|value| value.to_rfc3339())
            .unwrap_or_default(),
        assignee = assignee,
        assignee_state = assignee_state,
        created = created,
    )
}
pub(super) fn render_ticket_card(ticket: &SupportTicket) -> String {
    let requester = ticket
        .requester_name
        .as_deref()
        .or(ticket.requester_email.as_deref())
        .unwrap_or("Unknown");
    let assignee = ticket
        .assignee_id
        .map(|id| id.to_string())
        .unwrap_or_default();

    let hash = "#";

    format!(
        "<div class=\"ticket-card\" data-id=\"{id}\" data-status=\"{status_raw}\" \
        data-priority=\"{priority_raw}\" data-due=\"{due}\" data-assignee=\"{assignee_raw}\" \
        tabindex=\"0\" role=\"button\">\
        <div class=\"ticket-card-header\">\
        <span class=\"ticket-number\">{number}</span>\
        {status}\
        {priority}\
        </div>\
        <div class=\"ticket-card-body\">\
        <h4 class=\"ticket-subject\">{subject}</h4>\
        <p class=\"ticket-requester\"><span data-i18n=\"tickets-table-requester\">From</span>: {requester}</p>\
        </div>\
        <div class=\"ticket-card-footer\">\
        <button class=\"btn-sm\" hx-get=\"/api/ui/tickets/{id}\" hx-target=\"{hash}ticket-detail\" data-i18n=\"tickets-view\">View</button>\
        <button class=\"btn-sm btn-success\" hx-put=\"/api/tickets/{id}/resolve\" hx-swap=\"none\" data-i18n=\"tickets-detail-resolve\">Resolve</button>\
        </div>\
        </div>",
        id = ticket.id,
        hash = hash,
        number = html_escape(&ticket.ticket_number),
        subject = html_escape(&ticket.subject),
        requester = html_escape(requester),
        status = status_badge(&ticket.status),
        priority = priority_badge(&ticket.priority),
        status_raw = html_escape(&ticket.status),
        priority_raw = html_escape(&ticket.priority),
        due = ticket.due_date.map(|value| value.to_rfc3339()).unwrap_or_default(),
        assignee_raw = html_escape(&assignee),
    )
}
pub fn configure_tickets_ui_routes() -> Router<Arc<TicketsState>> {
    Router::new()
        .route("/api/ui/tickets", get(handle_tickets_list))
        .route("/api/ui/tickets/count", get(handle_tickets_count))
        .route("/api/ui/tickets/open-count", get(handle_open_count))
        .route("/api/ui/tickets/overdue-count", get(handle_overdue_count))
        .route("/api/ui/tickets/cards", get(handle_tickets_cards))
        .route("/api/ui/tickets/search", get(handle_tickets_search))
        .route("/api/ui/tickets/sla/queue", get(handle_sla_queue))
        .route(
            "/api/ui/tickets/:id/escalation",
            get(handle_escalation_preview),
        )
        .route("/api/ui/tickets/:id", get(handle_ticket_detail))
        .route(
            "/api/ui/tickets/:id/comments",
            get(handle_ticket_comments).post(handle_ticket_reply),
        )
        .route("/api/ui/tickets/stats/by-status", get(handle_stats_by_status))
        .route("/api/ui/tickets/stats/by-priority", get(handle_stats_by_priority))
        .route("/api/ui/tickets/stats/avg-resolution", get(handle_avg_resolution))
        .route("/api/ui/tickets/stats/open", get(handle_stats_open))
        .route("/api/ui/tickets/stats/urgent", get(handle_stats_urgent))
        .route("/api/ui/tickets/stats/resolved-today", get(handle_stats_resolved_today))
        .route("/api/ui/tickets/stats/ai-resolved", get(handle_stats_ai_resolved))
        .route("/api/ui/tickets/ai-suggest", post(handle_ai_suggest))
}
pub(super) async fn handle_tickets_list(
    State(state): State<Arc<TicketsState>>,
    headers: HeaderMap,
    Query(query): Query<StatusQuery>,
) -> impl IntoResponse {
    let Ok(mut conn) = state.pool.get() else {
        return Html(render_empty_state(
            "🎫",
            "<span data-i18n=\"tickets-empty-no-tickets\">No tickets</span>",
            "<span data-i18n=\"tickets-load-failed\">Unable to load tickets</span>",
        ));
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
    if let Some(priority) = query.priority {
        if priority != "all" {
            q = q.filter(support_tickets::priority.eq(priority));
        }
    }
    if let Some(category) = query.category {
        if category != "all" {
            q = q.filter(support_tickets::category.eq(category));
        }
    }
    if let Some(record_type) = query.record_type {
        if record_type != "all" {
            q = q.filter(support_tickets::record_type.eq(record_type));
        }
    }

    let tickets: Vec<SupportTicket> = match q
        .order(support_tickets::created_at.desc())
        .limit(50)
        .load(&mut conn)
    {
        Ok(tickets) => tickets,
        Err(e) => {
            log::error!("Failed to load tickets for table fragment: {e}");
            Vec::new()
        }
    };

    if tickets.is_empty() {
        return Html(render_empty_state(
            "🎫",
            "<span data-i18n=\"tickets-empty-no-tickets\">No tickets yet</span>",
            "<span data-i18n=\"tickets-empty-create-first\">Create your first ticket to get started</span>",
        ));
    }

    let mut html = String::from(
        "<table class=\"tickets-table\">\
        <thead>\
        <tr>\
        <th data-i18n=\"tickets-table-number\">Number</th>\
        <th data-i18n=\"tickets-table-subject\">Subject</th>\
        <th data-i18n=\"tickets-table-requester\">Requester</th>\
        <th data-i18n=\"tickets-table-status\">Status</th>\
        <th data-i18n=\"tickets-table-priority\">Priority</th>\
        <th data-i18n=\"tickets-table-assignee\">Assignee</th>\
        <th data-i18n=\"tickets-table-created\">Created</th>\
        <th data-i18n=\"tickets-table-actions\">Actions</th>\
        </tr>\
        </thead>\
        <tbody>",
    );

    for ticket in &tickets {
        html.push_str(&render_ticket_row(ticket));
    }

    html.push_str("</tbody></table>");
    Html(html)
}
pub(super) async fn handle_tickets_count(
    State(state): State<Arc<TicketsState>>,
    headers: HeaderMap,
    Query(query): Query<StatusQuery>,
) -> impl IntoResponse {
    let Ok(mut conn) = state.pool.get() else {
        return Html("0".to_string());
    };

    let branch_id = tenant_branch(&state, &headers, &mut conn);

    let count: i64 = if let Some(status) = query.status {
        if status == "all" {
            support_tickets::table
                .filter(support_tickets::branch_id.eq(branch_id))
                .count()
                .get_result(&mut conn)
                .unwrap_or(0)
        } else {
            support_tickets::table
                .filter(support_tickets::branch_id.eq(branch_id))
                .filter(support_tickets::status.eq(status))
                .count()
                .get_result(&mut conn)
                .unwrap_or(0)
        }
    } else {
        support_tickets::table
            .filter(support_tickets::branch_id.eq(branch_id))
            .count()
            .get_result(&mut conn)
            .unwrap_or(0)
    };

    Html(count.to_string())
}
pub(super) async fn handle_open_count(
    State(state): State<Arc<TicketsState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let Ok(mut conn) = state.pool.get() else {
        return Html("0".to_string());
    };

    let branch_id = tenant_branch(&state, &headers, &mut conn);

    let count: i64 = support_tickets::table
        .filter(support_tickets::branch_id.eq(branch_id))
        .filter(support_tickets::status.eq("open"))
        .count()
        .get_result(&mut conn)
        .unwrap_or(0);

    Html(count.to_string())
}
pub(super) async fn handle_overdue_count(
    State(state): State<Arc<TicketsState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let Ok(mut conn) = state.pool.get() else {
        return Html("0".to_string());
    };

    let branch_id = tenant_branch(&state, &headers, &mut conn);
    let now = ChronoUtc::now();

    let count: i64 = support_tickets::table
        .filter(support_tickets::branch_id.eq(branch_id))
        .filter(support_tickets::status.ne("closed"))
        .filter(support_tickets::status.ne("resolved"))
        .filter(support_tickets::due_date.lt(now))
        .count()
        .get_result(&mut conn)
        .unwrap_or(0);

    Html(count.to_string())
}
