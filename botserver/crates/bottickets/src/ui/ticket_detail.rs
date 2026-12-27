use super::*;

fn render_attachments(attachments: &serde_json::Value) -> String {
    let Some(items) = attachments.as_array() else {
        return String::new();
    };
    if items.is_empty() {
        return String::new();
    }
    let mut html = String::from("<div class=\"ticket-attachments\">");
    for item in items {
        let name = item
            .get("name")
            .and_then(|value| value.as_str())
            .unwrap_or("Attachment");
        let url = item.get("url").and_then(|value| value.as_str()).unwrap_or("");
        let safe = url.starts_with("data:")
            || url.starts_with("https://")
            || url.starts_with("http://");
        let label = html_escape(name);
        if safe {
            html.push_str(&format!(
                "<a class=\"ticket-attachment\" href=\"{}\" target=\"_blank\" rel=\"noopener\" download=\"{}\">{}</a>",
                html_escape(url),
                label,
                label
            ));
        } else {
            html.push_str(&format!(
                "<span class=\"ticket-attachment\">{}</span>",
                label
            ));
        }
    }
    html.push_str("</div>");
    html
}

fn render_tags(tags: &[Option<String>]) -> String {
    let names: Vec<&str> = tags
        .iter()
        .filter_map(|tag| tag.as_deref())
        .map(str::trim)
        .filter(|tag| !tag.is_empty())
        .collect();
    if names.is_empty() {
        return String::new();
    }
    let mut html = String::from(
        "<div class=\"ticket-tags\" data-i18n-aria-label=\"tickets-tags\" aria-label=\"Tags\">",
    );
    for name in names {
        html.push_str(&format!(
            "<span class=\"ticket-tag\">{}</span>",
            html_escape(name)
        ));
    }
    html.push_str("</div>");
    html
}

fn render_kb_links(ticket: &SupportTicket) -> String {
    let Some(links) = ticket
        .custom_fields
        .get("kb_links")
        .and_then(|value| value.as_array())
    else {
        return String::new();
    };
    if links.is_empty() {
        return String::new();
    }
    let mut html = String::from(
        "<div class=\"ticket-kb-links\"><h3 data-i18n=\"tickets-kb-links\">Knowledge base links</h3><ul>",
    );
    for link in links {
        let id = link.get("id").and_then(|value| value.as_str()).unwrap_or("");
        let title = link
            .get("title")
            .and_then(|value| value.as_str())
            .unwrap_or("KB article");
        if id.is_empty() {
            continue;
        }
        html.push_str(&format!(
            "<li><a href=\"/api/ui/tickets/kb/{}\" target=\"_blank\" rel=\"noopener\">{}</a></li>",
            html_escape(id),
            html_escape(title)
        ));
    }
    html.push_str("</ul></div>");
    html
}

fn render_comment(comment: &TicketComment) -> String {
    let author = comment
        .author_name
        .as_deref()
        .or(comment.author_email.as_deref())
        .unwrap_or("Unknown");
    let comment_time = comment.created_at.format("%Y-%m-%d %H:%M").to_string();
    let internal_class = if comment.is_internal { " internal" } else { "" };
    let internal_badge = if comment.is_internal {
        "<span class=\"badge badge-warning\" data-i18n=\"tickets-internal-badge\">Internal</span>"
    } else {
        ""
    };
    let attachments = render_attachments(&comment.attachments);
    format!(
        "<div class=\"comment{}\">\
         <div class=\"comment-header\">\
         <span class=\"comment-author\">{}</span>\
         <span class=\"comment-time\">{}</span>\
         {}\
         </div>\
         <div class=\"comment-body\">{}</div>\
         {}\
         </div>",
        internal_class,
        html_escape(author),
        comment_time,
        internal_badge,
        html_escape(&comment.content),
        attachments,
    )
}

pub(super) async fn handle_ticket_detail(
    State(state): State<Arc<TicketsState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> impl IntoResponse {
    let Ok(mut conn) = state.pool.get() else {
        return Html(render_empty_state(
            "❌",
            "<span data-i18n=\"tickets-error-title\">Error</span>",
            "<span data-i18n=\"tickets-error-load\">Unable to load ticket</span>",
        ));
    };

    let branch_id = tenant_branch(&state, &headers, &mut conn);

    let ticket: Result<SupportTicket, _> = scoped_ticket(id, branch_id).first(&mut conn);

    let Ok(ticket) = ticket else {
        return Html(render_empty_state(
            "❌",
            "<span data-i18n=\"tickets-not-found-title\">Not found</span>",
            "<span data-i18n=\"tickets-not-found-desc\">Ticket not found</span>",
        ));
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
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let description_html = match description {
        Some(text) => format!("<p>{}</p>", html_escape(text)),
        None => "<p data-i18n=\"tickets-no-description\">No description provided</p>".to_string(),
    };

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
    let category_raw = html_escape(&ticket.category.clone().unwrap_or_default());
    let due_raw = ticket
        .due_date
        .map(|value| value.to_rfc3339())
        .unwrap_or_default();
    let assignee_id_raw = ticket
        .assignee_id
        .map(|value| value.to_string())
        .unwrap_or_default();
    let assignee_state = if ticket.assignee_id.is_some() {
        "assigned"
    } else {
        "unassigned"
    };

    let mut comments_html = String::new();
    for comment in &comments {
        comments_html.push_str(&render_comment(comment));
    }
    let tags_html = render_tags(&ticket.tags);
    let kb_html = render_kb_links(&ticket);

    let html = format!(
        "<div class=\"ticket-detail\" data-ticket-id=\"{}\" data-status=\"{}\" \
        data-priority=\"{}\" data-category=\"{}\" data-due=\"{}\" data-assignee=\"{}\" \
        data-assignee-id=\"{}\" data-sla-state=\"{}\" data-sla-deadline=\"{}\" data-sla-kind=\"{}\">\
        <div class=\"ticket-detail-header\">\
        <h2>{}: {}</h2>\
        <div class=\"ticket-badges\">\
        {}\
        {}\
        {}\
        </div>\
        </div>\
        {}\
        <div class=\"ticket-detail-meta\">\
        <div class=\"meta-item\">\
        <label data-i18n=\"tickets-detail-requester\">Requester</label>\
        <span>{}</span>\
        </div>\
        <div class=\"meta-item\">\
        <label data-i18n=\"tickets-detail-created\">Created</label>\
        <span>{}</span>\
        </div>\
        <div class=\"meta-item\">\
        <label data-i18n=\"tickets-detail-updated\">Updated</label>\
        <span>{}</span>\
        </div>\
        <div class=\"meta-item\">\
        <label data-i18n=\"tickets-category\">Category</label>\
        <span>{}</span>\
        </div>\
        </div>\
        <div class=\"ticket-detail-description\">\
        <h3 data-i18n=\"tickets-detail-description\">Description</h3>\
        {}\
        </div>\
        {}\
        <div class=\"ticket-detail-actions\">\
        {}\
        <button class=\"btn btn-success\" hx-put=\"/api/tickets/{}/resolve\" hx-swap=\"none\" data-i18n=\"tickets-detail-resolve\">Resolve</button>\
        <button class=\"btn btn-secondary\" hx-put=\"/api/tickets/{}/close\" hx-swap=\"none\" data-i18n=\"tickets-detail-close\">Close</button>\
        <button class=\"btn btn-warning\" hx-put=\"/api/tickets/{}/reopen\" hx-swap=\"none\" data-i18n=\"tickets-detail-reopen\">Reopen</button>\
        </div>\
        <div class=\"ticket-comments\">\
        <h3><span data-i18n=\"tickets-detail-comments\">Comments</span> ({})</h3>\
        {}\
        <form class=\"comment-form\" data-ticket-id=\"{}\" hx-post=\"/api/ui/tickets/{}/comments\" hx-target=\"#ticket-detail\" hx-swap=\"innerHTML\">\
        <textarea name=\"content\" placeholder=\"Add a comment...\" required data-i18n-placeholder=\"tickets-comment-placeholder\"></textarea>\
        <div class=\"comment-form-actions\">\
        <label>\
        <input type=\"checkbox\" name=\"is_internal\" value=\"true\">\
        <span data-i18n=\"tickets-mode-note\">Internal note</span>\
        </label>\
        <button type=\"submit\" class=\"btn btn-primary\" data-i18n=\"tickets-detail-add-comment\">Add Comment</button>\
        </div>\
        </form>\
        </div>\
        </div>",
        ticket.id,
        status_raw,
        priority_raw,
        category_raw,
        due_raw,
        assignee_state,
        assignee_id_raw,
        sla_state,
        sla_deadline,
        sla_kind,
        html_escape(&ticket.ticket_number),
        html_escape(&ticket.subject),
        status_badge(&ticket.status),
        priority_badge(&ticket.priority),
        sla_badge,
        tags_html,
        html_escape(requester),
        created,
        updated,
        html_escape(category),
        description_html,
        kb_html,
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
        return Html("<p data-i18n=\"tickets-comments-load-failed\">Unable to load comments</p>".to_string());
    };

    let branch_id = tenant_branch(&state, &headers, &mut conn);

    // Comments inherit the ticket's branch: a foreign id renders "not found".
    if scoped_ticket(id, branch_id)
        .first::<SupportTicket>(&mut conn)
        .is_err()
    {
        return Html(
            "<p class=\"no-comments\" data-i18n=\"tickets-not-found-desc\">Ticket not found</p>"
                .to_string(),
        );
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
        return Html(
            "<p class=\"no-comments\" data-i18n=\"tickets-no-comments\">No comments yet</p>"
                .to_string(),
        );
    }

    let mut html = String::new();
    for comment in &comments {
        html.push_str(&render_comment(comment));
    }

    Html(html)
}
