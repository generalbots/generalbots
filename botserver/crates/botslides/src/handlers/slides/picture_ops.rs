//! Authorized PNG insertion with authoritative byte validation and model CAS.
use crate::{auth::SlidesUser, storage::DriveOps, types::*, SlidesState};
use axum::{extract::State, http::StatusCode, Json};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use botslides_core::picture::{plan_picture_placement, PictureRequest, Rect, MAX_PNG_BYTES};
use serde_json::{json, Value};
use std::sync::Arc;

#[path = "../../pptx/picture_png.rs"]
mod png;
type Failure = (StatusCode, Json<Value>);
fn fail(status: StatusCode, code: &str) -> Failure {
    (
        status,
        Json(json!({"error":code,"code":code,"success":false,"save":"not-saved"})),
    )
}

fn drive_target(user: &SlidesUser, source: &Value) -> Result<(String, String), Failure> {
    let path = source
        .get("path")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim_matches('/');
    let bucket = source.get("bucket").and_then(Value::as_str).unwrap_or("");
    let scope = source
        .get("scope")
        .and_then(Value::as_str)
        .unwrap_or("user");
    let denied = || fail(StatusCode::FORBIDDEN, "picture_drive_scope_denied");
    if path.is_empty()
        || path.len() > 2048
        || path.contains(['\\', '\0', '%'])
        || path.split('/').any(|p| matches!(p, "" | "." | ".."))
    {
        return Err(denied());
    }
    if scope == "bot" {
        // My Files uses a separate projection of the authenticated login.
        // Membership of the bucket alone does not grant another login's path.
        let login = user.drive_login.as_deref().ok_or_else(denied)?;
        let projected = if let Some(branch) = bucket.strip_suffix(".gborg") {
            let prefix = format!("{branch}.gbai/users.gbdrive/");
            path.strip_prefix(&prefix)
        } else if bucket.ends_with(".gbai") {
            path.strip_prefix("users.gbdrive/")
        } else {
            None
        };
        return match projected.and_then(|suffix| suffix.split_once('/')) {
            Some((owner, _)) if owner == login => Ok((bucket.to_string(), path.to_string())),
            _ => Err(denied()),
        };
    }
    let personal = botdrive::user_scope::get_user_bucket(user.owner_id());
    if scope != "user" || (!bucket.is_empty() && bucket != personal) {
        return Err(denied());
    }
    let prefix = format!("users/{}/", user.owner_id());
    if path.starts_with("users/") && !path.starts_with(&prefix) {
        return Err(denied());
    }
    Ok((
        personal,
        if path.starts_with(&prefix) {
            path.to_string()
        } else {
            format!("{prefix}{path}")
        },
    ))
}

async fn read_drive_png<D: DriveOps>(
    state: &SlidesState<D>,
    drive: &D,
    user: &SlidesUser,
    source: &Value,
) -> Result<Vec<u8>, Failure> {
    let (bucket, key) = drive_target(user, source)?;
    if !botdrive::tenant_access::authorize(
        &state.conn,
        botdrive::tenant_access::BucketRequest::new(user.owner_id(), &state.bucket_name, &bucket),
    )
    .is_allowed()
    {
        return Err(fail(StatusCode::FORBIDDEN, "picture_drive_scope_denied"));
    }
    drive
        .get_object_bounded(&bucket, &key, MAX_PNG_BYTES)
        .await
        .map_err(|error| match error.as_str() {
            "bounded_read_unsupported" => fail(
                StatusCode::SERVICE_UNAVAILABLE,
                "picture_bounded_read_unavailable",
            ),
            "object_too_large" | "object_byte_budget" => {
                fail(StatusCode::PAYLOAD_TOO_LARGE, "picture_byte_budget")
            }
            _ => fail(StatusCode::NOT_FOUND, "picture_drive_file_unavailable"),
        })
}

pub async fn preview_drive_png<D: DriveOps>(
    State(state): State<Arc<SlidesState<D>>>,
    user: SlidesUser,
    Json(source): Json<Value>,
) -> Result<impl axum::response::IntoResponse, Failure> {
    let drive = state
        .drive
        .as_ref()
        .ok_or_else(|| fail(StatusCode::SERVICE_UNAVAILABLE, "storage_unavailable"))?;
    let bytes = read_drive_png(&state, drive, &user, &source).await?;
    png::validate_png(&bytes).map_err(|code| fail(StatusCode::UNPROCESSABLE_ENTITY, &code))?;
    Ok((
        [
            ("Content-Type", "image/png"),
            ("Cache-Control", "private, no-store"),
            ("X-Content-Type-Options", "nosniff"),
        ],
        bytes,
    ))
}

async fn image_bytes<D: DriveOps>(
    state: &SlidesState<D>,
    drive: &D,
    user: &SlidesUser,
    payload: &Value,
    element: &SlideElement,
) -> Result<Vec<u8>, Failure> {
    let bytes = if let Some(source) = payload.get("drive_source") {
        read_drive_png(state, drive, user, source).await?
    } else {
        let encoded = element
            .content
            .src
            .as_deref()
            .and_then(|s| s.strip_prefix("data:image/png;base64,"))
            .ok_or_else(|| {
                fail(
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "picture_unsupported_source",
                )
            })?;
        if encoded.len() > MAX_PNG_BYTES.div_ceil(3) * 4 {
            return Err(fail(StatusCode::PAYLOAD_TOO_LARGE, "picture_byte_budget"));
        }
        STANDARD
            .decode(encoded)
            .map_err(|_| fail(StatusCode::UNPROCESSABLE_ENTITY, "picture_invalid_png"))?
    };
    png::validate_png(&bytes).map_err(|code| fail(StatusCode::UNPROCESSABLE_ENTITY, &code))?;
    Ok(bytes)
}

pub(super) async fn add<D: DriveOps>(
    state: &SlidesState<D>,
    user: &SlidesUser,
    payload: &Value,
    owner: &str,
    id: &str,
    slide_index: usize,
) -> Result<Json<SaveResponse>, Failure> {
    if id.is_empty() || matches!(id, "current" | "new") || id.contains('/') {
        return Err(fail(StatusCode::BAD_REQUEST, "picture_deck_required"));
    }
    let drive = state
        .drive
        .as_ref()
        .ok_or_else(|| fail(StatusCode::SERVICE_UNAVAILABLE, "storage_unavailable"))?;
    let key = format!(
        "{}/{}.json",
        crate::storage::get_user_presentations_path(owner),
        id
    );
    let stored = drive
        .get_object_versioned("gbo", &key)
        .await
        .map_err(|_| fail(StatusCode::NOT_FOUND, "presentation_unavailable"))?;
    let mut deck: Presentation = serde_json::from_slice(&stored.bytes)
        .map_err(|_| fail(StatusCode::CONFLICT, "picture_deck_unreadable"))?;
    let revision = payload.get("source_revision").and_then(Value::as_u64);
    if revision != Some(presentation_revision(&deck)) {
        return Err(fail(StatusCode::CONFLICT, "picture_stale_revision"));
    }
    crate::handlers::slides::guard_source_version(state, owner, &deck).await?;
    let slide = deck
        .slides
        .get(slide_index)
        .ok_or_else(|| fail(StatusCode::NOT_FOUND, "slide_not_found"))?;
    if payload.get("source_slide_id").and_then(Value::as_str) != Some(slide.id.as_str()) {
        return Err(fail(StatusCode::CONFLICT, "picture_stale_slide"));
    }
    let mut element = super::super::wire::wire_element(payload)
        .ok_or_else(|| fail(StatusCode::UNPROCESSABLE_ENTITY, "picture_invalid_element"))?;
    if element.element_type != "image"
        || element.id.is_empty()
        || element.id.len() > 256
        || slide.elements.iter().any(|e| e.id == element.id)
        || element.rotation != 0.0
        || element
            .content
            .crop
            .as_ref()
            .is_some_and(|c| !c.is_identity())
        || element.content.alt.as_ref().is_some_and(|a| a.len() > 8192)
    {
        return Err(fail(
            StatusCode::UNPROCESSABLE_ENTITY,
            "picture_invalid_element",
        ));
    }
    let bytes = image_bytes(state, drive, user, payload, &element).await?;
    let page = crate::layouts::page_for_presentation(&deck);
    let plan = plan_picture_placement(&PictureRequest {
        header: bytes[..33].to_vec(),
        byte_len: bytes.len(),
        slide_width: page.width,
        slide_height: page.height,
        bounds: Rect {
            x: element.x,
            y: element.y,
            width: element.width,
            height: element.height,
        },
        exact: false,
    })
    .map_err(|code| fail(StatusCode::UNPROCESSABLE_ENTITY, &code))?;
    element.x = plan.x as f64 / 12700.0;
    element.y = plan.y as f64 / 12700.0;
    element.width = plan.cx as f64 / 12700.0;
    element.height = plan.cy as f64 / 12700.0;
    element.content.src = Some(format!("data:image/png;base64,{}", STANDARD.encode(bytes)));
    let id_added = element.id.clone();
    let position = usize::try_from(element.z_index)
        .unwrap_or(0)
        .min(deck.slides[slide_index].elements.len());
    element.z_index = i32::try_from(position).map_err(|_| {
        fail(
            StatusCode::UNPROCESSABLE_ENTITY,
            "picture_stacking_unsupported",
        )
    })?;
    for existing in &mut deck.slides[slide_index].elements[position..] {
        existing.z_index = existing.z_index.saturating_add(1);
    }
    deck.slides[slide_index].elements.insert(position, element);
    if let Some(original) = crate::storage::load_presentation_pptx_checked(drive, owner, id)
        .await
        .map_err(|_| fail(StatusCode::CONFLICT, "picture_source_unavailable"))?
    {
        let preview = crate::pptx::export_pptx_with_original(&deck, Some(&original))
            .map_err(|_| fail(StatusCode::UNPROCESSABLE_ENTITY, "picture_package_refused"))?;
        if preview.refused || !preview.in_place {
            return Err(fail(
                StatusCode::UNPROCESSABLE_ENTITY,
                "picture_package_refused",
            ));
        }
    }
    deck.updated_at = chrono::Utc::now().max(deck.updated_at + chrono::Duration::milliseconds(1));
    let output = serde_json::to_vec_pretty(&deck)
        .map_err(|_| fail(StatusCode::INTERNAL_SERVER_ERROR, "encoding_failed"))?;
    drive
        .put_object_if_match(
            "gbo",
            &key,
            output,
            "application/json",
            Some(&stored.version),
        )
        .await
        .map_err(|_| fail(StatusCode::CONFLICT, "picture_write_conflict"))?;
    crate::collaboration::broadcast_slide_change(
        id,
        owner,
        "User",
        "element_added",
        Some(slide_index),
        Some(&id_added),
        None,
    )
    .await;
    Ok(Json(SaveResponse {
        id: id.to_string(),
        success: true,
        message: None,
    }))
}

#[cfg(test)]
#[path = "picture_ops_tests.rs"]
mod production_tests;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_drive_scope_never_searches_other_paths() -> Result<(), String> {
        let user = SlidesUser::new("user-id", "Display Name").with_drive_login("Alice");
        assert_eq!(
            drive_target(&user, &json!({"path":"logos/a.png"})).map_err(|_| "scope")?,
            ("user-user-id".into(), "users/user-id/logos/a.png".into())
        );
        for source in [
            json!({"path":"users/bob/a.png"}),
            json!({"path":"a.png","bucket":"user-bob"}),
            json!({"path":"../a.png"}),
            json!({"path":"a.png","scope":"bot"}),
        ] {
            assert!(drive_target(&user, &source).is_err());
        }
        Ok(())
    }

    #[test]
    fn projected_my_files_requires_the_verified_login_and_matching_bucket_layout() {
        let user = SlidesUser::new("user-id", "Display Name").with_drive_login("Alice");
        let key = "default.gbai/users.gbdrive/alice/insert-transparent.png";
        let source = |bucket: &str, path: &str| json!({"scope":"bot", "bucket":bucket, "path":path});
        assert_eq!(
            drive_target(&user, &source("default.gborg", key)).ok(),
            Some(("default.gborg".to_string(), key.to_string()))
        );
        let bare = "users.gbdrive/alice/insert-transparent.png";
        assert_eq!(
            drive_target(&user, &source("default.gbai", bare)).ok(),
            Some(("default.gbai".to_string(), bare.to_string()))
        );
        for (bucket, path) in [
            ("default.gborg", "default.gbai/users.gbdrive/bob/a.png"),
            ("default.gborg", "default.gbai/users.gbdrive/alice-other/a.png"),
            ("default.gborg", "default.gbai/users.gbdrive/alice/../bob/a.png"),
            ("default.gborg", "default.gbai/shared.gbdrive/a.png"),
            ("other.gborg", key),
            ("default.gborg", bare),
            ("default.gbai", key),
        ] {
            assert!(drive_target(&user, &source(bucket, path)).is_err(), "{bucket}/{path}");
        }
        let missing_login = SlidesUser::new("alice", "Alice");
        assert!(drive_target(&missing_login, &source("default.gborg", key)).is_err());
    }
}
