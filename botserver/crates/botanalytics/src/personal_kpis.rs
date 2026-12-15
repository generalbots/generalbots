use std::{collections::HashSet, sync::Arc};

use axum::{
    extract::State,
    http::{header, HeaderMap, StatusCode},
    routing::{get, post},
    Json, Router,
};
use chrono::Utc;
use diesel::prelude::*;
use diesel::sql_types::{Bool, Jsonb, Nullable, Text, Uuid as SqlUuid};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    personal_kpi_samples::{self as samples, Sample, SampleInput, Team},
    AuthenticatedUser, DbPool,
};

const MAX_CARDS: usize = 12;

#[derive(Clone, Copy)]
pub(super) struct Scope {
    user: Uuid,
    pub org: Uuid,
    pub branch: Uuid,
}

impl Scope {
    fn key(self) -> String {
        format!("analytics.kpis.v1.{}.{}", self.org, self.branch)
    }

    fn partition(self) -> Uuid {
        Uuid::new_v5(&self.user, self.key().as_bytes())
    }
}

#[derive(QueryableByName)]
struct Org {
    #[diesel(sql_type = SqlUuid)]
    org_id: Uuid,
}

fn resolve_scope(
    conn: &mut PgConnection,
    actor: AuthenticatedUser,
    headers: &HeaderMap,
) -> Result<Scope, StatusCode> {
    if !actor.is_authenticated() {
        return Err(StatusCode::FORBIDDEN);
    }

    // Bind a branch credential to the principal selected by the middleware.
    // Do not fall back to the default branch for a missing tenant binding.
    let claim_user = botsecurity_core::tenant::user_id_from_claims(headers)
        .and_then(|subject| botsecurity_core::canonical_identity::canonical_user_id(&subject));
    let session = botsecurity_core::scope::credential_token(headers);
    let same_session = session.as_deref().is_some_and(|token| actor.session_id.as_deref() == Some(token));
    let branch = if claim_user == Some(actor.user_id) || same_session {
        botsecurity_core::scope::branch_from_jwt(headers, conn)
    } else {
        None
    };
    let branch = branch.or_else(|| {
        actor.email.as_deref().filter(|email| !email.is_empty())
            .and_then(|email| botsecurity_core::tenant::branch_from_user_binding(conn, email))
    }).ok_or(StatusCode::FORBIDDEN)?;
    let org = diesel::sql_query(
        "SELECT b.org_id FROM branches b
         WHERE b.id = $1 AND b.is_active AND ($2 IS NULL OR b.org_id = $2)
           AND ($3 OR EXISTS (
               SELECT 1 FROM user_organizations m JOIN users u ON u.id = m.user_id
               WHERE m.org_id = b.org_id AND (u.id = $4 OR u.email = $5)
           ))",
    )
    .bind::<SqlUuid, _>(branch)
    .bind::<Nullable<SqlUuid>, _>(actor.organization_id.filter(|id| !id.is_nil()))
    .bind::<Bool, _>(actor.is_super_admin())
    .bind::<SqlUuid, _>(actor.user_id)
    .bind::<Nullable<Text>, _>(actor.email.as_deref().filter(|email| !email.is_empty()))
    .get_result::<Org>(conn)
    .optional()
    .map_err(database_error)?
    .ok_or(StatusCode::FORBIDDEN)?;
    Ok(Scope { user: actor.user_id, org: org.org_id, branch })
}

#[derive(Clone, Deserialize, Serialize)]
struct Definition {
    id: Uuid,
    name: String,
    pinned: bool,
    target: Option<f64>,
    input: SampleInput,
}

#[derive(Default, Deserialize, Serialize)]
struct Board {
    revision: u32,
    cards: Vec<Definition>,
}

#[derive(QueryableByName)]
struct Preference {
    #[diesel(sql_type = Jsonb)]
    preference_value: serde_json::Value,
}

fn database_error(error: diesel::result::Error) -> StatusCode {
    log::warn!("personal KPI database operation failed: {error}");
    StatusCode::SERVICE_UNAVAILABLE
}

fn load_board(conn: &mut PgConnection, scope: Scope) -> Result<Board, StatusCode> {
    let record = diesel::sql_query(
        "SELECT preference_value FROM user_preferences
         WHERE id = $1 AND user_id = $2 AND preference_key = $3",
    )
    .bind::<SqlUuid, _>(scope.partition())
    .bind::<SqlUuid, _>(scope.user)
    .bind::<Text, _>(scope.key())
    .get_result::<Preference>(conn)
    .optional()
    .map_err(database_error)?;
    match record {
        Some(record) => serde_json::from_value(record.preference_value)
            .map_err(|_| StatusCode::SERVICE_UNAVAILABLE),
        None => Ok(Board::default()),
    }
}

fn save_board(
    conn: &mut PgConnection,
    scope: Scope,
    board: &Board,
    expected: u32,
) -> Result<(), StatusCode> {
    let json = serde_json::to_value(board).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    // The row's primary key is derived from the verified owner and workspace.
    // Compare the last observed revision atomically to avoid overwriting edits
    // made in another Analytics window.
    let updated = if expected == 0 {
        diesel::sql_query(
            "INSERT INTO user_preferences (id, user_id, preference_key, preference_value)
             VALUES ($1, $2, $3, $4) ON CONFLICT (id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(scope.partition())
        .bind::<SqlUuid, _>(scope.user)
        .bind::<Text, _>(scope.key())
        .bind::<Jsonb, _>(json)
        .execute(conn)
    } else {
        diesel::sql_query(
            "UPDATE user_preferences SET preference_value = $4, updated_at = NOW()
             WHERE id = $1 AND user_id = $2 AND preference_key = $3
               AND preference_value->>'revision' = $5",
        )
        .bind::<SqlUuid, _>(scope.partition())
        .bind::<SqlUuid, _>(scope.user)
        .bind::<Text, _>(scope.key())
        .bind::<Jsonb, _>(json)
        .bind::<Text, _>(expected.to_string())
        .execute(conn)
    }
    .map_err(database_error)?;
    if updated == 0 { Err(StatusCode::CONFLICT) } else { Ok(()) }
}

fn normalize_cards(cards: &mut [Definition], previous: &[Definition]) -> Result<(), StatusCode> {
    if cards.len() > MAX_CARDS {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    let mut ids = HashSet::new();
    for card in cards {
        card.name = card.name.trim().to_owned();
        let unchanged_input = previous.iter().any(|old| old.id == card.id && old.input == card.input);
        if !ids.insert(card.id) || card.id.is_nil() || card.name.is_empty()
            || card.name.chars().count() > 100
            || card.target.is_some_and(|target| !(0.0..=100.0).contains(&target))
            || (!unchanged_input && (!card.input.compatible() || !card.input.valid_period()))
        {
            return Err(StatusCode::UNPROCESSABLE_ENTITY);
        }
    }
    Ok(())
}

#[derive(Serialize)]
struct EvaluatedCard {
    definition: Definition,
    sample: Sample,
}

#[derive(Serialize)]
struct Dashboard {
    scope: Uuid,
    revision: u32,
    teams: Option<Vec<Team>>,
    cards: Vec<EvaluatedCard>,
}

fn load_teams(conn: &mut PgConnection, scope: Scope) -> Option<Vec<Team>> {
    samples::teams(conn, scope).map_err(database_error).ok()
}

fn evaluate_board(conn: &mut PgConnection, scope: Scope, board: Board) -> Dashboard {
    let teams = load_teams(conn, scope);
    let now = Utc::now();
    let cards = board.cards.into_iter().map(|definition| EvaluatedCard {
        sample: samples::sample(conn, scope, teams.as_deref(), &definition.input, now),
        definition,
    }).collect();
    Dashboard { scope: scope.partition(), revision: board.revision, teams, cards }
}

type PrivateJson<T> = ([(header::HeaderName, &'static str); 1], Json<T>);

async fn with_scope<T: Send + 'static>(
    pool: Arc<DbPool>,
    actor: AuthenticatedUser,
    headers: HeaderMap,
    action: impl FnOnce(&mut PgConnection, Scope) -> Result<T, StatusCode> + Send + 'static,
) -> Result<PrivateJson<T>, StatusCode> {
    let result = tokio::task::spawn_blocking(move || {
        let conn = &mut pool.get().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        let scope = resolve_scope(conn, actor, &headers)?;
        action(conn, scope)
    }).await.map_err(|_| StatusCode::SERVICE_UNAVAILABLE)??;
    Ok(([(header::CACHE_CONTROL, "private, no-store")], Json(result)))
}

async fn dashboard(
    State(pool): State<Arc<DbPool>>,
    actor: AuthenticatedUser,
    headers: HeaderMap,
) -> Result<PrivateJson<Dashboard>, StatusCode> {
    with_scope(pool, actor, headers, |conn, scope| {
        let board = load_board(conn, scope)?;
        Ok(evaluate_board(conn, scope, board))
    }).await
}

#[derive(Deserialize)]
struct Update {
    scope: Uuid,
    revision: u32,
    cards: Vec<Definition>,
}

async fn update(
    State(pool): State<Arc<DbPool>>,
    actor: AuthenticatedUser,
    headers: HeaderMap,
    Json(mut request): Json<Update>,
) -> Result<PrivateJson<Dashboard>, StatusCode> {
    with_scope(pool, actor, headers, move |conn, scope| {
        if request.scope != scope.partition() {
            return Err(StatusCode::FORBIDDEN);
        }
        let current = load_board(conn, scope)?;
        if current.revision != request.revision {
            return Err(StatusCode::CONFLICT);
        }
        normalize_cards(&mut request.cards, &current.cards)?;
        let board = Board {
            revision: request.revision.checked_add(1).ok_or(StatusCode::CONFLICT)?,
            cards: request.cards,
        };
        save_board(conn, scope, &board, request.revision)?;
        Ok(evaluate_board(conn, scope, board))
    }).await
}

#[derive(Deserialize)]
struct Preview {
    scope: Uuid,
    input: SampleInput,
}

async fn preview(
    State(pool): State<Arc<DbPool>>,
    actor: AuthenticatedUser,
    headers: HeaderMap,
    Json(request): Json<Preview>,
) -> Result<PrivateJson<Sample>, StatusCode> {
    with_scope(pool, actor, headers, move |conn, scope| {
        if request.scope != scope.partition() {
            return Err(StatusCode::FORBIDDEN);
        }
        let teams = request.input.team_id.and_then(|_| load_teams(conn, scope));
        Ok(samples::sample(conn, scope, teams.as_deref(), &request.input, Utc::now()))
    }).await
}

pub(super) fn routes() -> Router<Arc<DbPool>> {
    Router::new()
        .route("/api/ui/analytics/kpis", get(dashboard).put(update))
        .route("/api/ui/analytics/kpis/preview", post(preview))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_preference_partitions_by_user_and_workspace() {
        let original = Scope { user: Uuid::from_u128(1), org: Uuid::from_u128(2), branch: Uuid::from_u128(3) };
        assert_ne!(original.partition(), Scope { user: Uuid::from_u128(4), ..original }.partition());
        assert_ne!(original.partition(), Scope { branch: Uuid::from_u128(5), ..original }.partition());
        assert_ne!(original.partition(), Scope { org: Uuid::from_u128(6), ..original }.partition());
    }
}
