//! Administrator fixture route for the Database app (#4736).
//!
//! `POST /api/database/fixture` seeds the deterministic sample table and saved
//! queries into the caller's authorized branch/bot. Reruns are idempotent.

use super::*;
use crate::fixture::{ensure_rows, SeedOutcome};

pub async fn seed_fixture(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<SeedOutcome>, (StatusCode, Json<serde_json::Value>)> {
    require_database_admin(&headers)?;
    let bot_id = extract_bot_id(&headers)?;
    let mut platform_conn = main_conn()?;
    let scope = resolve_scope(&headers, bot_id, &mut platform_conn)?;
    let mut bot_conn = get_bot_conn_for_env(&state, bot_id, &headers)?;

    let outcome = ensure_rows(
        &mut platform_conn,
        &mut bot_conn,
        scope.branch_id,
        bot_id,
        scope.user_id,
    )
    .map_err(|error| {
        log::warn!("database fixture seed failed: {error}");
        error_response("Could not load the database sample fixture")
    })?;

    Ok(Json(outcome))
}
