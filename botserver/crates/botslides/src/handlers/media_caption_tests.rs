//! Handler regressions complement core parity and real S3 wire tests: the
//! authenticated production handler must validate and use CAS, never plain PUT.
use super::*;
use crate::storage::{
    content_digest, create_new_presentation, ConditionalWriteError, StoredObject,
};
use crate::types::{Presentation, SourceVersion};
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Mutex,
};

const VTT: &str = "WEBVTT\n\n00:00.000 --> 00:01.500\nOne\n\n00:01.500 --> 00:03.000\nTwo";
#[derive(Clone, Default)]
struct Drive {
    objects: Arc<Mutex<HashMap<String, Vec<u8>>>>,
    race: Arc<Mutex<Option<Vec<u8>>>>,
    plain_writes: Arc<AtomicUsize>,
    conditional_writes: Arc<AtomicUsize>,
}
impl DriveOps for Drive {
    async fn put_object(&self, b: &str, k: &str, v: Vec<u8>, _: &str) -> Result<(), String> {
        self.plain_writes.fetch_add(1, Ordering::SeqCst);
        self.objects.lock().unwrap().insert(format!("{b}/{k}"), v);
        Ok(())
    }
    async fn get_object(&self, b: &str, k: &str) -> Result<Vec<u8>, String> {
        self.objects
            .lock()
            .unwrap()
            .get(&format!("{b}/{k}"))
            .cloned()
            .ok_or("404 Not Found".into())
    }
    async fn list_objects(&self, _: &str, _: &str) -> Result<Vec<String>, String> {
        Ok(vec![])
    }
    async fn delete_object(&self, _: &str, _: &str) -> Result<(), String> {
        Ok(())
    }
    async fn get_object_versioned(&self, b: &str, k: &str) -> Result<StoredObject, String> {
        let bytes = self.get_object(b, k).await?;
        Ok(StoredObject {
            version: SourceVersion {
                digest: Some(content_digest(&bytes)),
                ..Default::default()
            },
            bytes,
        })
    }
    async fn put_object_if_match(
        &self,
        b: &str,
        k: &str,
        v: Vec<u8>,
        _: &str,
        expected: Option<&SourceVersion>,
    ) -> Result<SourceVersion, ConditionalWriteError> {
        self.conditional_writes.fetch_add(1, Ordering::SeqCst);
        let mut objects = self.objects.lock().unwrap();
        let key = format!("{b}/{k}");
        if let Some(newer) = self.race.lock().unwrap().take() {
            objects.insert(key.clone(), newer);
        }
        let current = SourceVersion {
            digest: objects.get(&key).map(|bytes| content_digest(bytes)),
            ..Default::default()
        };
        if !expected.is_some_and(|v| v.matches(&current)) {
            return Err(ConditionalWriteError::Conflict { current });
        }
        let version = SourceVersion {
            digest: Some(content_digest(&v)),
            ..Default::default()
        };
        objects.insert(key, v);
        Ok(version)
    }
}
fn key(deck: &Presentation) -> String {
    format!("gbo/users/caption-owner/presentations/{}.json", deck.id)
}
fn setup() -> (Drive, Presentation, Arc<SlidesState<Drive>>) {
    let drive = Drive::default();
    let mut deck = create_new_presentation("caption-owner");
    deck.slides[0].media = Some(vec![serde_json::from_value(serde_json::json!({
        "id":"stable-media","media_type":"video","src":"/authorized-fixture.webm",
        "x":0,"y":0,"width":320,"height":180,
        "captions":{"language":"en","webvtt":VTT}
    }))
    .unwrap()]);
    drive
        .objects
        .lock()
        .unwrap()
        .insert(key(&deck), serde_json::to_vec(&deck).unwrap());
    let manager =
        diesel::r2d2::ConnectionManager::<diesel::PgConnection>::new("postgres://localhost/unused");
    let conn = diesel::r2d2::Pool::builder()
        .max_size(1)
        .connection_timeout(std::time::Duration::from_millis(5))
        .build_unchecked(manager);
    let state = Arc::new(SlidesState {
        drive: Some(drive.clone()),
        conn: Arc::new(conn),
        bucket_name: "gbo".into(),
        get_default_bot: Arc::new(|_| (uuid::Uuid::nil(), "fixture".into())),
        revoke_links: None,
    });
    (drive, deck, state)
}
fn request(deck: &Presentation, text: &str) -> UpdateMediaRequest {
    serde_json::from_value(serde_json::json!({"presentation_id":deck.id,"slide_index":0,"slide_id":deck.slides[0].id,
        "media_id":"stable-media","expected_updated_at":deck.updated_at.to_rfc3339(),"captions":{"language":"ja","webvtt":text}})).unwrap()
}
async fn update(
    state: Arc<SlidesState<Drive>>,
    req: UpdateMediaRequest,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    handle_update_media(
        State(state),
        SlidesUser::new("caption-owner", "Fixture"),
        Json(req),
    )
    .await
}

#[tokio::test]
async fn caption_handler_reparses_then_persists_through_conditional_write() {
    let (drive, deck, state) = setup();
    let text = VTT.replace("One", "  日本 <b>literal\nsecond line  ");
    let result = update(state, request(&deck, &text)).await.unwrap();
    assert_eq!(result.0["success"], true);
    let stored: Presentation =
        serde_json::from_slice(&drive.objects.lock().unwrap()[&key(&deck)]).unwrap();
    let track = stored.slides[0].media.as_ref().unwrap()[0]
        .captions
        .as_ref()
        .unwrap();
    assert_eq!(track.webvtt, text);
    assert_eq!(track.language, "ja");
    assert_eq!(drive.plain_writes.load(Ordering::SeqCst), 0);
    assert_eq!(drive.conditional_writes.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn caption_handler_refuses_invalid_stale_oversize_and_missing_without_a_write() {
    let (drive, deck, state) = setup();
    let original = drive.objects.lock().unwrap()[&key(&deck)].clone();
    for mode in ["invalid", "oversize", "stale", "missing", "wrong-slide"] {
        let mut req = request(&deck, VTT);
        let expected = match mode {
            "invalid" => {
                req.captions.as_mut().unwrap().webvtt =
                    VTT.replace("00:01.500 --> 00:03.000", "00:03.000 --> 00:01.500");
                StatusCode::UNPROCESSABLE_ENTITY
            }
            "oversize" => {
                req.captions.as_mut().unwrap().webvtt = "x".repeat(262145);
                StatusCode::UNPROCESSABLE_ENTITY
            }
            "stale" => {
                req.expected_updated_at = Some("old".into());
                StatusCode::CONFLICT
            }
            "missing" => {
                req.media_id = "missing".into();
                StatusCode::NOT_FOUND
            }
            _ => {
                req.slide_id = Some("different-slide".into());
                StatusCode::CONFLICT
            }
        };
        assert_eq!(update(state.clone(), req).await.unwrap_err().0, expected);
        assert_eq!(drive.objects.lock().unwrap()[&key(&deck)], original);
    }
    assert_eq!(drive.plain_writes.load(Ordering::SeqCst), 0);
    assert_eq!(drive.conditional_writes.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn caption_handler_cas_conflict_keeps_the_newer_deck() {
    let (drive, deck, state) = setup();
    let mut newer = deck.clone();
    newer.name = "External edit".into();
    let bytes = serde_json::to_vec(&newer).unwrap();
    *drive.race.lock().unwrap() = Some(bytes.clone());
    assert_eq!(
        update(state, request(&deck, VTT)).await.unwrap_err().0,
        StatusCode::CONFLICT
    );
    assert_eq!(drive.objects.lock().unwrap()[&key(&deck)], bytes);
    assert_eq!(drive.plain_writes.load(Ordering::SeqCst), 0);
    assert_eq!(drive.conditional_writes.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn caption_handler_requires_authenticated_identity() {
    use tower::ServiceExt;
    let (_, deck, state) = setup();
    let app = axum::Router::new()
        .route("/update", axum::routing::post(handle_update_media::<Drive>))
        .with_state(state);
    let response = app
        .oneshot(
            axum::http::Request::builder()
                .method("POST")
                .uri("/update")
                .header("Content-Type", "application/json")
                .body(axum::body::Body::from(
                    serde_json::to_vec(&request(&deck, VTT)).unwrap(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn caption_handler_other_principal_cannot_replace_the_owners_track() {
    let (drive, deck, state) = setup();
    let original = drive.objects.lock().unwrap()[&key(&deck)].clone();
    let result = handle_update_media(
        State(state),
        SlidesUser::new("unrelated-user", "Unrelated"),
        Json(request(&deck, VTT)),
    )
    .await;
    assert!(result.is_err());
    assert_eq!(drive.objects.lock().unwrap()[&key(&deck)], original);
    assert_eq!(drive.plain_writes.load(Ordering::SeqCst), 0);
    assert_eq!(drive.conditional_writes.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn add_media_refuses_invalid_image_url_without_writing() {
    let (drive, deck, state) = setup();
    let before = drive.objects.lock().unwrap()[&key(&deck)].clone();
    let payload = serde_json::json!({
        "presentation_id": deck.id,
        "slide_index": 0,
        "media": {
            "id": "broken-image",
            "media_type": "image",
            "src": "not-a-url",
            "x": 0, "y": 0, "width": 320, "height": 180
        }
    });
    let error = handle_add_media(
        State(state),
        SlidesUser::new("caption-owner", "Fixture"),
        Json(payload),
    )
    .await
    .expect_err("invalid image URL must be rejected");
    assert_eq!(error.0, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error.1.0["code"], "invalid_media_url");
    assert_eq!(drive.objects.lock().unwrap()[&key(&deck)], before);
    assert_eq!(drive.plain_writes.load(Ordering::SeqCst), 0);
    assert_eq!(drive.conditional_writes.load(Ordering::SeqCst), 0);
}
