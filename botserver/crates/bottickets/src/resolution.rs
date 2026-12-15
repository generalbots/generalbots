use super::*;
use axum::response::{IntoResponse, Response};
use botschema::ticket_resolution_attempts as attempts;
use diesel::sql_types::{Text, Timestamptz, Uuid as SqlUuid};
use serde_json::Value;
use std::collections::HashSet;

pub(super) fn routes() -> Router<Arc<TicketsState>> {
    Router::new()
        .route("/api/tickets/:id/resolution-attempts", get(history).post(save))
        .route("/api/tickets/:id/resolution-articles", get(articles))
}

#[derive(Debug)]
enum Failure {
    NotFound,
    Invalid,
    ArticleChanged,
    CaseChanged,
    AttemptReused,
    Database,
}

impl From<diesel::result::Error> for Failure {
    fn from(error: diesel::result::Error) -> Self {
        if matches!(error, diesel::result::Error::NotFound) {
            return Self::NotFound;
        }
        log::error!("Could not access ticket resolution data: {error}");
        Self::Database
    }
}

impl IntoResponse for Failure {
    fn into_response(self) -> Response {
        let (status, code) = match self {
            Self::NotFound => (StatusCode::NOT_FOUND, "case_not_found"),
            Self::Invalid => (StatusCode::UNPROCESSABLE_ENTITY, "invalid_worksheet"),
            Self::ArticleChanged => (StatusCode::CONFLICT, "article_changed"),
            Self::CaseChanged => (StatusCode::CONFLICT, "case_changed"),
            Self::AttemptReused => (StatusCode::CONFLICT, "attempt_reused"),
            Self::Database => (StatusCode::INTERNAL_SERVER_ERROR, "resolution_unavailable"),
        };
        (status, Json(serde_json::json!({ "code": code }))).into_response()
    }
}

#[derive(Deserialize, Serialize)]
struct Source {
    id: Uuid,
    revision: DateTime<Utc>,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Action {
    Record,
    Resolve,
    Close,
}

impl Action {
    fn target(self) -> Option<&'static str> {
        match self {
            Self::Record => None,
            Self::Resolve => Some("resolved"),
            Self::Close => Some("closed"),
        }
    }
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Outcome {
    Pending,
    Tried,
    Worked,
    Failed,
    Skipped,
}

#[derive(Deserialize, Serialize)]
struct Step {
    id: Uuid,
    text: String,
    outcome: Outcome,
    reason: String,
    evidence: String,
}

#[derive(Deserialize, Serialize)]
struct Worksheet {
    source: Option<Source>,
    steps: Vec<Step>,
    summary: String,
    customer_confirmed: bool,
    action: Action,
    expected_status: String,
}

impl Worksheet {
    fn validate(&self) -> Result<(), Failure> {
        if self.steps.len() > 30 || self.summary.chars().count() > 4000
            || (self.steps.is_empty() && self.summary.trim().is_empty())
        {
            return Err(Failure::Invalid);
        }
        let mut ids = HashSet::new();
        for step in &self.steps {
            let evidence = step.evidence.trim();
            if !ids.insert(step.id) || step.text.trim().is_empty() || step.text.chars().count() > 1000
                || step.reason.chars().count() > 2000 || evidence.chars().count() > 2000
                || (matches!(step.outcome, Outcome::Tried | Outcome::Failed | Outcome::Skipped)
                    && step.reason.trim().is_empty())
                || (!evidence.is_empty() && !evidence.starts_with("https://") && !evidence.starts_with("http://"))
            {
                return Err(Failure::Invalid);
            }
        }
        Ok(())
    }
}

#[derive(Deserialize)]
struct SaveAttempt {
    id: Uuid,
    worksheet: Worksheet,
}

#[derive(Queryable, Selectable, Serialize)]
#[diesel(table_name = attempts)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct Attempt {
    id: Uuid,
    worksheet: Value,
    source_title: Option<String>,
    created_at: DateTime<Utc>,
}

#[derive(diesel::QueryableByName, Serialize)]
struct Article {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = Text)]
    title: String,
    #[diesel(sql_type = Text)]
    body: String,
    #[diesel(sql_type = Timestamptz)]
    revision: DateTime<Utc>,
}

#[derive(diesel::QueryableByName)]
struct ArticleTitle {
    #[diesel(sql_type = Text)]
    title: String,
}

async fn history(
    State(state): State<Arc<TicketsState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<Vec<Attempt>>, Failure> {
    let mut conn = state.pool.get().map_err(|_| Failure::Database)?;
    let branch = tenant_branch(&state, &headers, &mut conn);
    scoped_ticket(id, branch).select(support_tickets::id).first::<Uuid>(&mut conn)?;
    let items = attempts::table
        .filter(attempts::ticket_id.eq(id))
        .order((attempts::created_at.desc(), attempts::id.desc()))
        .select(Attempt::as_select())
        .load(&mut conn)?;
    Ok(Json(items))
}

async fn articles(
    State(state): State<Arc<TicketsState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<Vec<Article>>, Failure> {
    let mut conn = state.pool.get().map_err(|_| Failure::Database)?;
    let branch = tenant_branch(&state, &headers, &mut conn);
    scoped_ticket(id, branch).select(support_tickets::id).first::<Uuid>(&mut conn)?;
    let items = diesel::sql_query(
        "SELECT id, title, body, updated_at AS revision FROM ticket_kb_articles \
         WHERE branch_id = $1 AND is_published ORDER BY title, id LIMIT 100",
    )
    .bind::<SqlUuid, _>(branch)
    .load(&mut conn)?;
    Ok(Json(items))
}

fn current_source_title(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    source: Option<&Source>,
) -> Result<Option<String>, Failure> {
    let Some(source) = source else { return Ok(None) };
    let article = diesel::sql_query(
        "SELECT title FROM ticket_kb_articles WHERE id = $1 AND branch_id = $2 \
         AND updated_at = $3 AND is_published FOR SHARE",
    )
    .bind::<SqlUuid, _>(source.id)
    .bind::<SqlUuid, _>(branch)
    .bind::<Timestamptz, _>(source.revision)
    .get_result::<ArticleTitle>(conn)
    .optional()?;
    article.map(|row| Some(row.title)).ok_or(Failure::ArticleChanged)
}

async fn save(
    State(state): State<Arc<TicketsState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(request): Json<SaveAttempt>,
) -> Result<Json<Attempt>, Failure> {
    request.worksheet.validate()?;
    let worksheet = serde_json::to_value(&request.worksheet).map_err(|_| Failure::Invalid)?;
    let mut conn = state.pool.get().map_err(|_| Failure::Database)?;
    let branch = tenant_branch(&state, &headers, &mut conn);
    let (attempt, transition) = conn.transaction::<_, Failure, _>(|conn| {
        // Serialize attempts for this case with existing status transitions.
        let ticket: SupportTicket = scoped_ticket(id, branch).for_update().first(conn)?;
        let duplicate = attempts::table.find((id, request.id))
            .select(Attempt::as_select())
            .first::<Attempt>(conn)
            .optional()?;
        if let Some(attempt) = duplicate {
            return if attempt.worksheet == worksheet {
                Ok((attempt, None))
            } else {
                Err(Failure::AttemptReused)
            };
        }

        let target = request.worksheet.action.target();
        if target.is_some_and(|status| {
            ticket.status != request.worksheet.expected_status
                || ticket.status == "closed" || ticket.status == status
        }) {
            return Err(Failure::CaseChanged);
        }
        let title = current_source_title(conn, branch, request.worksheet.source.as_ref())?;
        let now = Utc::now();
        let attempt = diesel::insert_into(attempts::table)
            .values((attempts::ticket_id.eq(id), attempts::id.eq(request.id),
                attempts::worksheet.eq(&worksheet), attempts::source_title.eq(title)))
            .returning(Attempt::as_returning())
            .get_result(conn)?;
        if let Some(status) = target {
            let resolved_at = if status == "resolved" { Some(now) } else { ticket.resolved_at };
            let closed_at = if status == "closed" { Some(now) } else { ticket.closed_at };
            diesel::update(scoped_ticket(id, branch))
                .set((support_tickets::status.eq(status), support_tickets::updated_at.eq(now),
                    support_tickets::resolved_at.eq(resolved_at), support_tickets::closed_at.eq(closed_at)))
                .execute(conn)?;
        }
        Ok((attempt, target.map(|status| (ticket, status))))
    })?;
    if let Some((ticket, status)) = transition {
        crate::get_bot_context::record_contact_activity(
            &mut conn, &ticket, branch, "ticket", format!("Ticket #{} status → {status}", ticket.ticket_number),
        );
    }
    Ok(Json(attempt))
}

#[cfg(test)]
#[path = "resolution_tests.rs"]
mod tests;
