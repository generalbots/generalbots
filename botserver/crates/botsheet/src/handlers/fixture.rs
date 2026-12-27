//! `POST /api/sheet/fixture` — seeds the deterministic Q3 Sales workbook
//! (#4774) into the authenticated caller's own Drive sheet namespace.

use crate::auth::{resolve_user_id, SheetUser};
use crate::fixture::{ensure_q3_sales_fixture, FixtureSeedOutcome};
use crate::fixture_locale::locale_code;
use crate::state::SheetState;
use axum::{
    extract::{Extension, State},
    http::{header::ACCEPT_LANGUAGE, HeaderMap, StatusCode},
    Json,
};
use std::sync::Arc;

pub async fn handle_sheet_fixture(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    headers: HeaderMap,
) -> Result<Json<FixtureSeedOutcome>, (StatusCode, Json<serde_json::Value>)> {
    let user_id = resolve_user_id(user.as_deref())?;
    let accept_language = headers
        .get(ACCEPT_LANGUAGE)
        .and_then(|value| value.to_str().ok());
    let locale = locale_code(accept_language);
    ensure_q3_sales_fixture(&state, &user_id, locale)
        .await
        .map(Json)
        .map_err(|error| {
            log::warn!("sheet fixture seed failed: {error}");
            (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(serde_json::json!({
                    "error": "Could not create the Q3 Sales sample workbook",
                    "code": "sheet_fixture_failed",
                })),
            )
        })
}
