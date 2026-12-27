use super::*;
use crate::auth::CanvasUser;
use crate::tenant_scope::{
    authorization_error, authorize_canvas_action, load_canvas_grants, load_scoped_canvas,
    CanvasAction, CanvasApiError,
};
use axum::extract::Query;

fn internal(context: &str, error: impl std::fmt::Display) -> CanvasApiError {
    (StatusCode::INTERNAL_SERVER_ERROR, format!("{context}: {error}"))
}

pub(crate) async fn list_versions(
    State(state): State<Arc<CanvasState>>,
    Path(canvas_id): Path<Uuid>,
    caller: CanvasUser,
) -> Result<Json<Vec<DbCanvasVersion>>, CanvasApiError> {
    let (org_id, bot_id) = (state.get_bot_context)(&state.pool);
    let mut conn = state.pool.get().map_err(|e| internal("DB error", e))?;
    let canvas = load_scoped_canvas(&mut conn, canvas_id, org_id, bot_id)?;
    authorize_canvas_action(
        Some(&canvas),
        CanvasAction::ListVersions,
        caller.user_id,
        &[],
        org_id,
        bot_id,
    )
    .map_err(authorization_error)?;

    let versions = canvas_versions::table
        .filter(canvas_versions::canvas_id.eq(canvas_id))
        .order(canvas_versions::version_number.desc())
        .load(&mut conn)
        .map_err(|e| internal("Query error", e))?;

    Ok(Json(versions))
}

pub(crate) async fn create_version(
    State(state): State<Arc<CanvasState>>,
    Path(canvas_id): Path<Uuid>,
    Query(query): Query<CreateVersionQuery>,
    caller: CanvasUser,
    body: Option<Json<CreateVersionRequest>>,
) -> Result<Json<DbCanvasVersion>, CanvasApiError> {
    let (org_id, bot_id) = (state.get_bot_context)(&state.pool);
    let mut conn = state.pool.get().map_err(|e| internal("DB error", e))?;
    let canvas = load_scoped_canvas(&mut conn, canvas_id, org_id, bot_id)?;
    let grants = load_canvas_grants(&mut conn, canvas_id)?;
    authorize_canvas_action(
        Some(&canvas),
        CanvasAction::CreateVersion,
        caller.user_id,
        &grants,
        org_id,
        bot_id,
    )
    .map_err(authorization_error)?;

    let request = body.map(|Json(value)| value);
    let requested_name = request
        .as_ref()
        .and_then(|value| value.name.clone())
        .or(query.name);
    let name = match requested_name.as_deref().map(str::trim) {
        Some(value) if !value.is_empty() => {
            if value.chars().count() > 255 {
                return Err((
                    StatusCode::BAD_REQUEST,
                    "Version name must be at most 255 characters".to_string(),
                ));
            }
            Some(value.to_string())
        }
        _ => None,
    };

    let elements_snapshot = match request.and_then(|value| value.elements) {
        Some(elements) => {
            for element in &elements {
                if !element.x.is_finite()
                    || !element.y.is_finite()
                    || !element.width.is_finite()
                    || !element.height.is_finite()
                    || !element.rotation.unwrap_or(0.0).is_finite()
                {
                    return Err((
                        StatusCode::BAD_REQUEST,
                        "Element geometry must use finite numbers".to_string(),
                    ));
                }
            }
            serde_json::to_value(&elements).unwrap_or_else(|_| serde_json::json!([]))
        }
        None => {
            let db_elements: Vec<DbCanvasElement> = canvas_elements::table
                .filter(canvas_elements::canvas_id.eq(canvas_id))
                .order(canvas_elements::z_index.asc())
                .load(&mut conn)
                .unwrap_or_else(|e| {
                    log::warn!("canvas: failed to load version elements: {e}");
                    Vec::new()
                });
            let snapshot_elements: Vec<CanvasElement> = db_elements
                .into_iter()
                .map(db_to_canvas_element)
                .collect();
            serde_json::to_value(&snapshot_elements).unwrap_or_else(|_| serde_json::json!([]))
        }
    };

    let max_version: Option<i32> = canvas_versions::table
        .filter(canvas_versions::canvas_id.eq(canvas_id))
        .select(diesel::dsl::max(canvas_versions::version_number))
        .first(&mut conn)
        .ok()
        .flatten();

    let now = Utc::now();
    let version = DbCanvasVersion {
        id: Uuid::new_v4(),
        canvas_id,
        version_number: max_version.unwrap_or(0) + 1,
        name,
        elements_snapshot,
        created_by: caller.user_id,
        created_at: now,
    };

    diesel::insert_into(canvas_versions::table)
        .values(&version)
        .execute(&mut conn)
        .map_err(|e| internal("Insert error", e))?;

    Ok(Json(version))
}
