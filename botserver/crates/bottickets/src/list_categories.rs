use super::*;
use diesel::OptionalExtension;

pub(super) type ScopedCategories = diesel::dsl::Filter<
    diesel::dsl::Filter<
        ticket_categories::table,
        diesel::dsl::Eq<ticket_categories::branch_id, Option<Uuid>>,
    >,
    diesel::dsl::Eq<ticket_categories::is_active, bool>,
>;

pub(super) fn scoped_categories(branch_id: Uuid) -> ScopedCategories {
    ticket_categories::table
        .filter(ticket_categories::branch_id.eq(Some(branch_id)))
        .filter(ticket_categories::is_active.eq(true))
}

pub(super) type ScopedTags = diesel::dsl::Filter<
    ticket_tags::table,
    diesel::dsl::Eq<ticket_tags::branch_id, Option<Uuid>>,
>;

pub(super) fn scoped_tags(branch_id: Uuid) -> ScopedTags {
    ticket_tags::table.filter(ticket_tags::branch_id.eq(Some(branch_id)))
}

pub async fn list_categories(
    State(state): State<Arc<TicketsState>>,
    headers: HeaderMap,
) -> Result<Json<Vec<TicketCategory>>, (StatusCode, String)> {
    let mut conn = state
        .pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}")))?;

    let branch_id = tenant_branch(&state, &headers, &mut conn);
    let categories: Vec<TicketCategory> = scoped_categories(branch_id)
        .order(ticket_categories::sort_order.asc())
        .load(&mut conn)
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Query error: {e}"),
            )
        })?;

    Ok(Json(categories))
}
pub async fn create_category(
    State(state): State<Arc<TicketsState>>,
    headers: HeaderMap,
    Json(req): Json<CreateCategoryRequest>,
) -> Result<Json<TicketCategory>, (StatusCode, String)> {
    let name = req.name.trim().to_string();
    if name.is_empty() {
        return Err((StatusCode::BAD_REQUEST, "name is required".to_string()));
    }

    let mut conn = state
        .pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}")))?;

    let branch_id = tenant_branch(&state, &headers, &mut conn);
    let id = Uuid::new_v4();
    let now = Utc::now();

    let max_order: Option<i32> = ticket_categories::table
        .filter(ticket_categories::branch_id.eq(Some(branch_id)))
        .select(diesel::dsl::max(ticket_categories::sort_order))
        .first(&mut conn)
        .unwrap_or(None);

    let (org_id, bot_id) = org_and_bot(&mut conn, branch_id);
    let category = TicketCategory {
        id,
        org_id,
        bot_id,
        name,
        description: req.description,
        parent_id: req.parent_id,
        color: req.color,
        icon: req.icon,
        sort_order: max_order.unwrap_or(0) + 1,
        is_active: true,
        created_at: now,
        branch_id: Some(branch_id),
    };

    diesel::insert_into(ticket_categories::table)
        .values(&category)
        .execute(&mut conn)
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Insert error: {e}"),
            )
        })?;

    Ok(Json(category))
}

/// Active SLA policies that belong to the caller's branch (#3515).
///
/// The select used to be unscoped, so it leaked every tenant's policies, and
/// it named `ticket_sla_policies.branch_id`, a column some databases never got
/// (see `migrations/6.9.58-ticket-tables-branch-id`). Keep both predicates on
/// one helper so the SQL shape stays testable without a database.
pub(super) type ScopedSlaPolicies = diesel::dsl::Filter<
    diesel::dsl::Filter<
        ticket_sla_policies::table,
        diesel::dsl::Eq<ticket_sla_policies::branch_id, Option<Uuid>>,
    >,
    diesel::dsl::Eq<ticket_sla_policies::is_active, bool>,
>;

pub(super) fn scoped_sla_policies(branch_id: Uuid) -> ScopedSlaPolicies {
    ticket_sla_policies::table
        .filter(ticket_sla_policies::branch_id.eq(Some(branch_id)))
        .filter(ticket_sla_policies::is_active.eq(true))
}

pub async fn list_sla_policies(
    State(state): State<Arc<TicketsState>>,
    headers: HeaderMap,
) -> Result<Json<Vec<TicketSlaPolicy>>, (StatusCode, String)> {
    let mut conn = state
        .pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}")))?;

    let branch_id = tenant_branch(&state, &headers, &mut conn);
    let policies: Vec<TicketSlaPolicy> = scoped_sla_policies(branch_id)
        .order(ticket_sla_policies::priority.asc())
        .load(&mut conn)
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Query error: {e}"),
            )
        })?;

    Ok(Json(policies))
}
pub async fn list_tags(
    State(state): State<Arc<TicketsState>>,
    headers: HeaderMap,
) -> Result<Json<Vec<TicketTag>>, (StatusCode, String)> {
    let mut conn = state
        .pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}")))?;

    let branch_id = tenant_branch(&state, &headers, &mut conn);
    let tags: Vec<TicketTag> = scoped_tags(branch_id)
        .order(ticket_tags::name.asc())
        .load(&mut conn)
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Query error: {e}"),
            )
        })?;

    Ok(Json(tags))
}

pub async fn create_tag(
    State(state): State<Arc<TicketsState>>,
    headers: HeaderMap,
    Json(req): Json<CreateTagRequest>,
) -> Result<Json<TicketTag>, (StatusCode, String)> {
    let name = req.name.trim().to_string();
    if name.is_empty() || name.chars().count() > 100 {
        return Err((
            StatusCode::BAD_REQUEST,
            "name is required (max 100 characters)".to_string(),
        ));
    }

    let mut conn = state
        .pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}")))?;

    let branch_id = tenant_branch(&state, &headers, &mut conn);
    let (org_id, bot_id) = org_and_bot(&mut conn, branch_id);
    if ticket_tags::table
        .filter(ticket_tags::branch_id.eq(Some(branch_id)))
        .filter(ticket_tags::name.eq(&name))
        .first::<TicketTag>(&mut conn)
        .optional()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Query error: {e}")))?
        .is_some()
    {
        return Err((StatusCode::CONFLICT, "tag already exists".to_string()));
    }

    let tag = TicketTag {
        id: Uuid::new_v4(),
        org_id,
        bot_id,
        name,
        color: req.color,
        created_at: Utc::now(),
        branch_id: Some(branch_id),
    };
    diesel::insert_into(ticket_tags::table)
        .values(&tag)
        .execute(&mut conn)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Insert error: {e}")))?;

    Ok(Json(tag))
}

pub fn configure_tickets_routes() -> Router<Arc<TicketsState>> {
    Router::new()
        .route("/api/tickets", get(list_tickets).post(create_ticket))
        .route("/api/tickets/stats", get(get_ticket_stats))
        .route("/api/tickets/overdue", get(list_overdue_tickets))
        .route(
            "/api/tickets/:id",
            get(get_ticket).put(update_ticket).delete(delete_ticket),
        )
        .route("/api/tickets/:id/full", get(get_ticket_with_comments))
        .route("/api/tickets/:id/assign", put(assign_ticket))
        .route("/api/tickets/:id/status", put(change_status))
        .route("/api/tickets/:id/resolve", put(resolve_ticket))
        .route("/api/tickets/:id/close", put(close_ticket))
        .route("/api/tickets/:id/reopen", put(reopen_ticket))
        .route(
            "/api/tickets/:id/comments",
            get(list_comments).post(add_comment),
        )
        .route(
            "/api/tickets/:id/activities",
            get(list_activities).post(add_activity),
        )
        .route(
            "/api/tickets/:id/ai-suggest",
            get(ai_suggest_for_ticket).post(ai_suggest_for_ticket),
        )
        .route(
            "/api/tickets/canned",
            get(list_canned_responses).post(create_canned_response),
        )
        .route(
            "/api/tickets/categories",
            get(list_categories).post(create_category),
        )
        .route("/api/tickets/sla", get(list_sla_policies))
        .route("/api/tickets/tags", get(list_tags).post(create_tag))
}

#[cfg(test)]
#[path = "list_categories_tests.rs"]
mod list_categories_tests;
