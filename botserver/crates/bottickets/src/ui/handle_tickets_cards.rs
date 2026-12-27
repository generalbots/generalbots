use super::*;

pub(super) async fn handle_tickets_cards(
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
            "<span data-i18n=\"tickets-empty-no-tickets\">No tickets</span>",
            "<span data-i18n=\"tickets-empty-no-match\">No tickets match your criteria</span>",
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
        return Html(render_empty_state(
            "🔍",
            "<span data-i18n=\"tickets-search-error-title\">Search error</span>",
            "<span data-i18n=\"tickets-search-error-desc\">Unable to search tickets</span>",
        ));
    };

    let branch_id = tenant_branch(&state, &headers, &mut conn);

    let search_term = match query.q {
        Some(term) => term,
        None => String::new(),
    };
    if search_term.is_empty() {
        return Html(render_empty_state(
            "🔍",
            "<span data-i18n=\"tickets-search-empty-title\">Enter search term</span>",
            "<span data-i18n=\"tickets-search-empty-desc\">Type to search tickets</span>",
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
            "<span data-i18n=\"tickets-search-no-results-title\">No results</span>",
            "<span data-i18n=\"tickets-search-no-results-desc\">No tickets match your search</span>",
        ));
    }

    let mut html = String::from("<div class=\"search-results\">");
    for ticket in &tickets {
        html.push_str(&render_ticket_card(ticket));
    }
    html.push_str("</div>");

    Html(html)
}
