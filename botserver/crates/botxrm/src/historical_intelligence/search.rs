//! Explicit local lookup. Neither the query nor indexed metadata go to a model.
use super::{db_error, resolve_branch, CrateState};
use axum::{extract::State, http::{HeaderMap, StatusCode}, Json};
use diesel::{prelude::*, sql_types::{Text, Uuid as SqlUuid}};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use uuid::Uuid;

#[derive(Deserialize)]
pub struct Search {
    query: String,
}

#[derive(QueryableByName, Serialize)]
pub struct Citation {
    #[diesel(sql_type = SqlUuid)]
    deal_id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    account_id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    activity_id: Uuid,
    #[diesel(sql_type = Text)]
    title: String,
    #[diesel(sql_type = Text)]
    path: String,
    #[diesel(sql_type = Text)]
    summary: String,
}

pub async fn search_historical(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Json(input): Json<Search>,
) -> Result<Json<Vec<Citation>>, (StatusCode, String)> {
    let query = input.query.trim();
    if query.is_empty() || query.chars().count() > 300 {
        return Err((StatusCode::BAD_REQUEST, "Expected 1–300 search characters".into()));
    }
    let mut conn = state.db_pool.get().map_err(db_error)?;
    let branch = resolve_branch(&state, &headers, &mut conn)?;
    diesel::sql_query(include_str!("search.sql"))
        .bind::<SqlUuid, _>(branch)
        .bind::<Text, _>(query)
        .load::<Citation>(&mut conn)
        .map(Json)
        .map_err(db_error)
}
