use super::*;
use crate::storage::{content_digest, ConditionalWriteError};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

#[derive(Clone, Default)]
struct MemoryDrive(Arc<Mutex<HashMap<String, Vec<u8>>>>);
impl DriveOps for MemoryDrive {
    async fn get_object_bounded(
        &self,
        bucket: &str,
        key: &str,
        max_bytes: usize,
    ) -> Result<Vec<u8>, String> {
        let objects = self.0.lock().map_err(|e| e.to_string())?;
        let bytes = objects
            .get(&format!("{bucket}/{key}"))
            .ok_or("404 Not Found")?;
        if bytes.len() > max_bytes {
            return Err("object_byte_budget".into());
        }
        Ok(bytes.clone())
    }
    async fn get_object(&self, bucket: &str, key: &str) -> Result<Vec<u8>, String> {
        self.0
            .lock()
            .map_err(|e| e.to_string())?
            .get(&format!("{bucket}/{key}"))
            .cloned()
            .ok_or_else(|| "404 Not Found".into())
    }
    async fn put_object(
        &self,
        bucket: &str,
        key: &str,
        bytes: Vec<u8>,
        _mime: &str,
    ) -> Result<(), String> {
        self.0
            .lock()
            .map_err(|e| e.to_string())?
            .insert(format!("{bucket}/{key}"), bytes);
        Ok(())
    }
    async fn delete_object(&self, bucket: &str, key: &str) -> Result<(), String> {
        self.0
            .lock()
            .map_err(|e| e.to_string())?
            .remove(&format!("{bucket}/{key}"));
        Ok(())
    }
    async fn list_objects(&self, _bucket: &str, _prefix: &str) -> Result<Vec<String>, String> {
        Ok(Vec::new())
    }
    async fn put_object_if_match(
        &self,
        bucket: &str,
        key: &str,
        bytes: Vec<u8>,
        _mime: &str,
        expected: Option<&SourceVersion>,
    ) -> Result<SourceVersion, ConditionalWriteError> {
        let mut map = self
            .0
            .lock()
            .map_err(|e| ConditionalWriteError::Failed(e.to_string()))?;
        let key = format!("{bucket}/{key}");
        let old = map
            .get(&key)
            .ok_or(ConditionalWriteError::MissingPrecondition)?;
        let current = SourceVersion {
            digest: Some(content_digest(old)),
            ..Default::default()
        };
        if !expected.is_some_and(|v| v.matches(&current)) {
            return Err(ConditionalWriteError::Conflict { current });
        }
        let version = SourceVersion {
            digest: Some(content_digest(&bytes)),
            ..Default::default()
        };
        map.insert(key, bytes);
        Ok(version)
    }
}
fn state(drive: MemoryDrive) -> SlidesState<MemoryDrive> {
    let manager =
        diesel::r2d2::ConnectionManager::<diesel::PgConnection>::new("postgres://localhost/unused");
    SlidesState {
        drive: Some(drive),
        conn: Arc::new(
            diesel::r2d2::Pool::builder()
                .max_size(1)
                .build_unchecked(manager),
        ),
        bucket_name: "test".into(),
        get_default_bot: Arc::new(|_| (uuid::Uuid::nil(), "test".into())),
        revoke_links: None,
    }
}
async fn fixture() -> Result<(SlidesState<MemoryDrive>, Presentation, Value), String> {
    let drive = MemoryDrive::default();
    let deck = crate::storage::create_new_presentation("alice");
    crate::storage::save_presentation_to_drive(&drive, "alice", &deck).await?;
    let png = super::png::tests::fixture()?;
    drive
        .put_object(
            "user-alice",
            "users/alice/exact/transparent.png",
            png,
            "image/png",
        )
        .await?;
    let payload = json!({"presentation_id":deck.id,"slide_index":0,"source_slide_id":deck.slides[0].id,
        "source_revision":presentation_revision(&deck),"drive_source":{"path":"exact/transparent.png","scope":"user"},
        "element":{"id":"added-png","element_type":"image","x":10,"y":20,"width":200,"height":200,
            "rotation":0,"content":{"alt":"α <transparent>"},"style":{},"animations":[],"z_index":1,"locked":false}});
    Ok((state(drive), deck, payload))
}
#[tokio::test]
async fn authoritative_drive_insert_recomputes_geometry_and_reopens_model() -> Result<(), String> {
    let (state, deck, payload) = fixture().await?;
    let user = SlidesUser::new("alice", "Alice");
    let result = add(&state, &user, &payload, "alice", &deck.id, 0)
        .await
        .map_err(|e| format!("{:?}", e))?;
    assert!(result.0.success);
    let drive = state.drive.as_ref().ok_or("drive")?;
    let reopened = crate::storage::load_presentation_by_id(drive, "alice", &deck.id).await?;
    let image = reopened.slides[0]
        .elements
        .iter()
        .find(|e| e.id == "added-png")
        .ok_or("image")?;
    assert_eq!(image.content.alt.as_deref(), Some("α <transparent>"));
    assert_eq!(
        (image.x, image.y, image.width, image.height),
        (10.0, 70.0, 200.0, 100.0)
    );
    assert!(image
        .content
        .src
        .as_deref()
        .is_some_and(|s| s.starts_with("data:image/png;base64,")));
    assert!(reopened.slides[0]
        .media
        .as_ref()
        .is_none_or(|m| m.is_empty()));
    let before = drive
        .get_object(
            "gbo",
            &format!("users/alice/presentations/{}.json", deck.id),
        )
        .await?;
    let stale = add(&state, &user, &payload, "alice", &deck.id, 0).await;
    assert_eq!(stale.err().map(|e| e.0), Some(StatusCode::CONFLICT));
    assert_eq!(
        drive
            .get_object(
                "gbo",
                &format!("users/alice/presentations/{}.json", deck.id)
            )
            .await?,
        before
    );
    Ok(())
}

#[tokio::test]
async fn projected_root_upload_is_read_for_the_callers_preview_and_insert() -> Result<(), String> {
    let (mut state, deck, mut payload) = fixture().await?;
    state.bucket_name = "default.gborg".into();
    let drive = state.drive.as_ref().ok_or("drive")?;
    let path = "default.gbai/users.gbdrive/alice/insert-transparent.png";
    let bytes = super::png::tests::fixture()?;
    drive
        .put_object("default.gborg", path, bytes.clone(), "image/png")
        .await?;
    let source = json!({"path":path, "bucket":"default.gborg", "scope":"bot"});
    let user = SlidesUser::new("alice", "Display Name").with_drive_login("Alice");
    let another = SlidesUser::new("bob", "Alice").with_drive_login("Bob");
    assert_eq!(
        read_drive_png(&state, drive, &another, &source).await.err().map(|e| e.0),
        Some(StatusCode::FORBIDDEN),
    );
    assert_eq!(
        read_drive_png(&state, drive, &user, &source).await.map_err(|e| format!("{e:?}"))?,
        bytes,
    );
    payload["drive_source"] = source;
    let result = add(&state, &user, &payload, "alice", &deck.id, 0)
        .await
        .map_err(|e| format!("{e:?}"))?;
    assert!(result.0.success);
    Ok(())
}

#[tokio::test]
async fn unreadable_and_unauthorized_drive_files_preserve_previous_model() -> Result<(), String> {
    let (state, deck, mut payload) = fixture().await?;
    let drive = state.drive.as_ref().ok_or("drive")?;
    let key = format!("users/alice/presentations/{}.json", deck.id);
    let before = drive.get_object("gbo", &key).await?;
    for source in [
        json!({"path":"users/bob/exact/transparent.png"}),
        json!({"path":"missing/transparent.png"}),
    ] {
        payload["drive_source"] = source;
        assert!(add(
            &state,
            &SlidesUser::new("alice", "Alice"),
            &payload,
            "alice",
            &deck.id,
            0
        )
        .await
        .is_err());
        assert_eq!(drive.get_object("gbo", &key).await?, before);
    }
    drive
        .put_object(
            "user-alice",
            "users/alice/exact/bad.png",
            vec![0; 70],
            "image/png",
        )
        .await?;
    payload["drive_source"] = json!({"path":"exact/bad.png"});
    assert!(add(
        &state,
        &SlidesUser::new("alice", "Alice"),
        &payload,
        "alice",
        &deck.id,
        0
    )
    .await
    .is_err());
    assert_eq!(drive.get_object("gbo", &key).await?, before);
    drive
        .put_object(
            "user-alice",
            "users/alice/exact/huge.png",
            vec![0; MAX_PNG_BYTES + 1],
            "image/png",
        )
        .await?;
    payload["drive_source"] = json!({"path":"exact/huge.png"});
    let oversized = add(
        &state,
        &SlidesUser::new("alice", "Alice"),
        &payload,
        "alice",
        &deck.id,
        0,
    )
    .await;
    assert_eq!(
        oversized.err().map(|e| e.0),
        Some(StatusCode::PAYLOAD_TOO_LARGE)
    );
    assert_eq!(drive.get_object("gbo", &key).await?, before);
    Ok(())
}

#[tokio::test]
async fn router_requires_identity_and_routes_real_image_action() -> Result<(), String> {
    use axum::{body::Body, http::Request};
    use tower::ServiceExt;
    let (state, deck, payload) = fixture().await?;
    let state = Arc::new(state);
    let request = || {
        Request::builder()
            .method("POST")
            .uri("/api/slides/element/add")
            .header("content-type", "application/json")
            .body(Body::from(payload.to_string()))
            .map_err(|e| e.to_string())
    };
    let anonymous = match crate::routes::configure_slides_routes::<MemoryDrive>()
        .with_state(state.clone())
        .oneshot(request()?)
        .await
    {
        Ok(response) => response,
        Err(never) => match never {},
    };
    assert_eq!(anonymous.status(), StatusCode::UNAUTHORIZED);
    let authenticated = match crate::routes::configure_slides_routes::<MemoryDrive>()
        .layer(axum::Extension(SlidesUser::new("alice", "Alice")))
        .with_state(state.clone())
        .oneshot(request()?)
        .await
    {
        Ok(response) => response,
        Err(never) => match never {},
    };
    assert_eq!(authenticated.status(), StatusCode::OK);
    let reopened = crate::storage::load_presentation_by_id(
        state.drive.as_ref().ok_or("drive")?,
        "alice",
        &deck.id,
    )
    .await?;
    assert!(reopened.slides[0]
        .elements
        .iter()
        .any(|e| e.id == "added-png"));
    Ok(())
}

#[tokio::test]
async fn missing_id_stale_revision_and_stale_slide_never_write() -> Result<(), String> {
    let (state, deck, payload) = fixture().await?;
    let drive = state.drive.as_ref().ok_or("drive")?;
    let key = format!("users/alice/presentations/{}.json", deck.id);
    let before = drive.get_object("gbo", &key).await?;
    let mut missing_id = payload.clone();
    missing_id["element"]["id"] = json!("");
    let mut stale_revision = payload.clone();
    stale_revision["source_revision"] = json!(0);
    let mut stale_slide = payload;
    stale_slide["source_slide_id"] = json!("missing-slide");
    for (request, expected) in [
        (missing_id, StatusCode::UNPROCESSABLE_ENTITY),
        (stale_revision, StatusCode::CONFLICT),
        (stale_slide, StatusCode::CONFLICT),
    ] {
        let result = add(
            &state,
            &SlidesUser::new("alice", "Alice"),
            &request,
            "alice",
            &deck.id,
            0,
        )
        .await;
        assert_eq!(result.err().map(|e| e.0), Some(expected));
        assert_eq!(drive.get_object("gbo", &key).await?, before);
    }
    Ok(())
}
