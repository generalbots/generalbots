use crate::{auth::SlidesUser, storage::DriveOps, types::AddMediaRequest, SlidesState};
use axum::{extract::State, http::StatusCode, Json};
use serde_json::Value;
use std::sync::Arc;

pub(super) async fn insert<D: DriveOps>(
    state: Arc<SlidesState<D>>,
    user: SlidesUser,
    req: AddMediaRequest,
    payload: Value,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    // A picture belongs to the native slide element tree. Use the same
    // authorized PNG transaction instead of an unexportable media record.
    let media = req.media.as_ref();
    let id = media
        .map(|m| m.id.clone())
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let mut insert = serde_json::json!({
        "presentation_id":req.presentation_id, "slide_index":req.slide_index,
        "source_revision":payload.get("source_revision"),
        "source_slide_id":payload.get("source_slide_id"),
        "element":{
            "id":id,"element_type":"image",
            "x":media.map(|m|m.x).unwrap_or(80.0),"y":media.map(|m|m.y).unwrap_or(80.0),
            "width":media.map(|m|m.width).unwrap_or(480.0),"height":media.map(|m|m.height).unwrap_or(320.0),
            "rotation":0.0,"content":{"src":media.map(|m|m.src.clone()).or(req.src.clone()).or(req.url.clone()),
                "alt":payload.get("alt")},"style":{},"animations":[],"z_index":0,"locked":false
        }
    });
    if let Some(source) = payload.get("drive_source") {
        insert["drive_source"] = source.clone();
    }
    let saved =
        crate::handlers::slides::handle_add_element(State(state), user, Json(insert)).await?;
    Ok(Json(
        serde_json::json!({"success":saved.0.success,"element_id":id}),
    ))
}
