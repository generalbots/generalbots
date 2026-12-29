//! Adds the workbook's server-persisted report schedules to `/api/sheet/load` (#4841).

use std::sync::Arc;

use axum::{
    extract::{Extension, Query, State},
    http::HeaderMap,
    response::{IntoResponse, Response},
    Json,
};
use serde_json::{json, Value};

use super::{schedule_json, store};
use crate::auth::SheetUser;
use crate::handlers::crud::handle_load_sheet;
use crate::state::SheetState;
use crate::types::LoadQuery;

pub async fn handle_load_sheet_with_schedules(
    state: State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    headers: HeaderMap,
    query: Query<LoadQuery>,
) -> Response {
    match handle_load_sheet(state, user, headers, query).await {
        Ok(Json(sheet)) => {
            let sheet_id = sheet.id.clone();
            let mut body = serde_json::to_value(&sheet).unwrap_or_else(|_| json!({}));
            let schedules: Vec<Value> = match store::pool() {
                Ok(pool) => match store::list_for_sheet(&pool, &sheet_id) {
                    Ok(records) => records.iter().map(schedule_json).collect(),
                    Err(error) => {
                        log::warn!("sheet load schedules lookup failed for {sheet_id}: {error}");
                        Vec::new()
                    }
                },
                Err(error) => {
                    log::warn!("sheet load schedules pool unavailable: {error}");
                    Vec::new()
                }
            };
            if let Some(object) = body.as_object_mut() {
                object.insert("schedules".to_string(), json!(schedules));
                object.insert("localOnly".to_string(), json!(false));
            }
            Json(body).into_response()
        }
        Err(error) => error.into_response(),
    }
}
