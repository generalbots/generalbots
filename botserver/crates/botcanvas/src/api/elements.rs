use super::super::*;
use super::convert::db_to_canvas_element;
use crate::auth::CanvasUser;
use crate::tenant_scope::{authorize_scoped_canvas, CanvasAction};

fn validate_element_geometry(
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    rotation: f64,
) -> Result<(), (StatusCode, String)> {
    if !x.is_finite()
        || !y.is_finite()
        || !width.is_finite()
        || !height.is_finite()
        || !rotation.is_finite()
    {
        return Err((
            StatusCode::BAD_REQUEST,
            "Element geometry must use finite numbers".to_string(),
        ));
    }
    Ok(())
}

pub(crate) async fn list_elements(
    State(state): State<Arc<CanvasState>>,
    Path(canvas_id): Path<Uuid>,
    caller: CanvasUser,
) -> Result<Json<Vec<CanvasElement>>, (StatusCode, String)> {
    let mut conn = state
        .pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}")))?;

    let (org_id, bot_id) = (state.get_bot_context)(&state.pool);
    authorize_scoped_canvas(
        &mut conn,
        canvas_id,
        CanvasAction::ViewCanvas,
        caller.user_id,
        org_id,
        bot_id,
    )?;

    let db_elements: Vec<DbCanvasElement> = canvas_elements::table
        .filter(canvas_elements::canvas_id.eq(canvas_id))
        .order(canvas_elements::z_index.asc())
        .load(&mut conn)
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Query error: {e}"),
            )
        })?;

    let elements: Vec<CanvasElement> = db_elements.into_iter().map(db_to_canvas_element).collect();
    Ok(Json(elements))
}

pub(crate) async fn create_element(
    State(state): State<Arc<CanvasState>>,
    Path(canvas_id): Path<Uuid>,
    caller: CanvasUser,
    Json(req): Json<CreateElementRequest>,
) -> Result<Json<CanvasElement>, (StatusCode, String)> {
    let mut conn = state
        .pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}")))?;

    let (org_id, bot_id) = (state.get_bot_context)(&state.pool);
    authorize_scoped_canvas(
        &mut conn,
        canvas_id,
        CanvasAction::AddElement,
        caller.user_id,
        org_id,
        bot_id,
    )?;

    let rotation = req.rotation.unwrap_or(0.0);
    validate_element_geometry(req.x, req.y, req.width, req.height, rotation)?;

    let now = Utc::now();
    let user_id = caller.user_id;
    let id = Uuid::new_v4();

    let max_z: Option<i32> = canvas_elements::table
        .filter(canvas_elements::canvas_id.eq(canvas_id))
        .select(diesel::dsl::max(canvas_elements::z_index))
        .first(&mut conn)
        .ok()
        .flatten();

    let z_index = req.z_index.unwrap_or_else(|| max_z.unwrap_or(0) + 1);
    let properties = req.properties.unwrap_or_default();
    let properties_json = crate::properties_codec::encode(&properties);

    let db_element = DbCanvasElement {
        id,
        canvas_id,
        element_type: req.element_type.code(),
        x: req.x,
        y: req.y,
        width: req.width,
        height: req.height,
        rotation,
        z_index,
        locked: false,
        properties: properties_json,
        created_by: user_id,
        created_at: now,
        updated_at: now,
    };

    diesel::insert_into(canvas_elements::table)
        .values(&db_element)
        .execute(&mut conn)
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Insert error: {e}"),
            )
        })?;

    if let Err(e) = diesel::update(canvases::table.filter(canvases::id.eq(canvas_id)))
        .set(canvases::updated_at.eq(now))
        .execute(&mut conn)
    {
        log::warn!("canvas api: failed to touch canvas {canvas_id} after insert: {e}");
    }

    let element = db_to_canvas_element(db_element);
    Ok(Json(element))
}

pub(crate) async fn update_element(
    State(state): State<Arc<CanvasState>>,
    Path((canvas_id, element_id)): Path<(Uuid, Uuid)>,
    caller: CanvasUser,
    Json(req): Json<UpdateElementRequest>,
) -> Result<Json<CanvasElement>, (StatusCode, String)> {
    let mut conn = state
        .pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}")))?;

    let (org_id, bot_id) = (state.get_bot_context)(&state.pool);
    authorize_scoped_canvas(
        &mut conn,
        canvas_id,
        CanvasAction::UpdateElement,
        caller.user_id,
        org_id,
        bot_id,
    )?;

    let mut db_element: DbCanvasElement = canvas_elements::table
        .filter(canvas_elements::id.eq(element_id))
        .filter(canvas_elements::canvas_id.eq(canvas_id))
        .first(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "Element not found".to_string()))?;

    if let Some(x) = req.x {
        db_element.x = x;
    }
    if let Some(y) = req.y {
        db_element.y = y;
    }
    if let Some(width) = req.width {
        db_element.width = width;
    }
    if let Some(height) = req.height {
        db_element.height = height;
    }
    if let Some(rotation) = req.rotation {
        db_element.rotation = rotation;
    }
    if let Some(z_index) = req.z_index {
        db_element.z_index = z_index;
    }
    if let Some(locked) = req.locked {
        db_element.locked = locked;
    }
    if let Some(props) = req.properties {
        db_element.properties = crate::properties_codec::encode(&props);
    }
    validate_element_geometry(
        db_element.x,
        db_element.y,
        db_element.width,
        db_element.height,
        db_element.rotation,
    )?;
    db_element.updated_at = Utc::now();

    diesel::update(
        canvas_elements::table
            .filter(canvas_elements::id.eq(element_id))
            .filter(canvas_elements::canvas_id.eq(canvas_id)),
    )
    .set(&db_element)
    .execute(&mut conn)
    .map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Update error: {e}"),
        )
    })?;

    if let Err(e) = diesel::update(canvases::table.filter(canvases::id.eq(canvas_id)))
        .set(canvases::updated_at.eq(Utc::now()))
        .execute(&mut conn)
    {
        log::warn!("canvas api: failed to touch canvas {canvas_id} after update: {e}");
    }

    let element = db_to_canvas_element(db_element);
    Ok(Json(element))
}

pub(crate) async fn delete_element(
    State(state): State<Arc<CanvasState>>,
    Path((canvas_id, element_id)): Path<(Uuid, Uuid)>,
    caller: CanvasUser,
) -> Result<StatusCode, (StatusCode, String)> {
    let mut conn = state
        .pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}")))?;

    let (org_id, bot_id) = (state.get_bot_context)(&state.pool);
    authorize_scoped_canvas(
        &mut conn,
        canvas_id,
        CanvasAction::DeleteElement,
        caller.user_id,
        org_id,
        bot_id,
    )?;

    let deleted = diesel::delete(
        canvas_elements::table
            .filter(canvas_elements::id.eq(element_id))
            .filter(canvas_elements::canvas_id.eq(canvas_id)),
    )
    .execute(&mut conn)
    .map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Delete error: {e}"),
        )
    })?;

    if deleted > 0 {
        if let Err(e) = diesel::update(canvases::table.filter(canvases::id.eq(canvas_id)))
            .set(canvases::updated_at.eq(Utc::now()))
            .execute(&mut conn)
        {
            log::warn!("canvas api: failed to touch canvas {canvas_id} after delete: {e}");
        }
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err((StatusCode::NOT_FOUND, "Element not found".to_string()))
    }
}
