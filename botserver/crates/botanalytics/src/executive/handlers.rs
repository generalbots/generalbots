use std::sync::Arc;

use axum::extract::{Query, State};
use axum::http::HeaderMap;
use axum::{Extension, Json};
use serde::Deserialize;

use crate::{AuthenticatedUser, DbPool};

use super::metrics::normalize_period;
use super::scope::resolve_caller;
use super::store::{load_executive, ExecutiveResponse};
use super::ExecError;

#[derive(Debug, Deserialize)]
pub struct ExecutiveQuery {
    pub period: Option<String>,
}

pub async fn handle_executive_dashboard(
    State(pool): State<Arc<DbPool>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Query(query): Query<ExecutiveQuery>,
) -> Result<Json<ExecutiveResponse>, ExecError> {
    let requested_period = match query
        .period
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        Some(raw) => Some(
            normalize_period(raw)
                .ok_or_else(|| ExecError::BadRequest("Unsupported period".to_string()))?,
        ),
        None => None,
    };

    let response = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| ExecError::Database(format!("pool: {error}")))?;
        let caller = resolve_caller(&mut conn, &headers, &user)?;
        load_executive(&mut conn, caller, requested_period)
    })
    .await
    .map_err(|error| ExecError::Database(format!("task: {error}")))??;

    Ok(Json(response))
}
