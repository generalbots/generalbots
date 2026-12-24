//! AI insert contract: stable operation ids and the revision precondition
//! (#3712).
//!
//! The editor freezes the target deck and sends one `operation_id` per queued
//! slide plus the deck revision it was created against. These tests drive the
//! real router and an in-memory Drive: replaying an operation id must insert
//! once, a stale revision must be refused without writing, and the revision
//! returned by an insert must be the one the next insert accepts.

use crate::auth::SlidesUser;
use crate::routes::configure_slides_routes;
use crate::storage::{
    create_new_presentation, load_presentation_by_id, save_presentation_to_drive, DriveOps,
};
use crate::SlidesState;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tower::ServiceExt;

#[derive(Clone, Default)]
struct MemoryDrive {
    objects: Arc<Mutex<HashMap<String, Vec<u8>>>>,
}

impl MemoryDrive {
    fn object_key(bucket: &str, key: &str) -> String {
        format!("{bucket}/{key}")
    }
}

impl DriveOps for MemoryDrive {
    async fn put_object(
        &self,
        bucket: &str,
        key: &str,
        body: Vec<u8>,
        _content_type: &str,
    ) -> Result<(), String> {
        let mut objects = self.objects.lock().map_err(|error| error.to_string())?;
        objects.insert(Self::object_key(bucket, key), body);
        Ok(())
    }

    async fn get_object(&self, bucket: &str, key: &str) -> Result<Vec<u8>, String> {
        let objects = self.objects.lock().map_err(|error| error.to_string())?;
        objects
            .get(&Self::object_key(bucket, key))
            .cloned()
            .ok_or_else(|| "404 Not Found".to_string())
    }

    async fn list_objects(&self, bucket: &str, prefix: &str) -> Result<Vec<String>, String> {
        let needle = Self::object_key(bucket, prefix);
        let objects = self.objects.lock().map_err(|error| error.to_string())?;
        let mut keys: Vec<String> = objects
            .keys()
            .filter(|key| key.starts_with(&needle))
            .map(|key| key[needle.len()..].to_string())
            .collect();
        keys.sort();
        Ok(keys)
    }

    async fn delete_object(&self, bucket: &str, key: &str) -> Result<(), String> {
        let mut objects = self.objects.lock().map_err(|error| error.to_string())?;
        objects.remove(&Self::object_key(bucket, key));
        Ok(())
    }
}

fn slides_state(drive: MemoryDrive) -> Arc<SlidesState<MemoryDrive>> {
    let manager =
        diesel::r2d2::ConnectionManager::<diesel::PgConnection>::new("postgres://localhost/unused");
    let conn = diesel::r2d2::Pool::builder()
        .max_size(1)
        .build_unchecked(manager);
    Arc::new(SlidesState {
        drive: Some(drive),
        conn: Arc::new(conn),
        bucket_name: "test-bucket".to_string(),
        get_default_bot: Arc::new(|_conn: &mut diesel::PgConnection| {
            (uuid::Uuid::nil(), "test-bot".to_string())
        }),
        revoke_links: None,
    })
}

async fn as_alice(
    mut request: axum::http::Request<axum::body::Body>,
    next: axum::middleware::Next,
) -> axum::response::Response {
    request
        .extensions_mut()
        .insert(SlidesUser::new("user-a", "Alice"));
    next.run(request).await
}

fn app(state: Arc<SlidesState<MemoryDrive>>) -> axum::Router {
    configure_slides_routes::<MemoryDrive>()
        .layer(axum::middleware::from_fn(as_alice))
        .with_state(state)
}

fn json_post(uri: &str, body: &str) -> Request<Body> {
    Request::builder()
        .method("POST")
        .uri(uri)
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .expect("request")
}

async fn json_body(response: axum::response::Response) -> serde_json::Value {
    let bytes = axum::body::to_bytes(response.into_body(), 256 * 1024)
        .await
        .expect("body");
    serde_json::from_slice(&bytes).expect("json body")
}

async fn seeded_deck(drive: &MemoryDrive) -> crate::types::Presentation {
    let deck = create_new_presentation("user-a");
    save_presentation_to_drive(drive, "user-a", &deck)
        .await
        .expect("seed deck");
    deck
}

fn insert_body(deck: &str, operation_id: &str, revision: Option<u64>) -> String {
    let mut body = serde_json::json!({
        "presentation_id": deck,
        "layout": "title_content",
        "batch_id": "batch-1",
        "operation_id": operation_id,
        "title": "Generated heading",
        "body": "Generated body",
    });
    if let Some(revision) = revision {
        body["revision"] = serde_json::json!(revision);
    }
    body.to_string()
}

#[tokio::test]
async fn replaying_a_committed_operation_id_inserts_once() {
    let drive = MemoryDrive::default();
    let deck = seeded_deck(&drive).await;
    let before = deck.slides.len();

    let first = app(slides_state(drive.clone()))
        .oneshot(json_post(
            "/api/slides/slide/add",
            &insert_body(&deck.id, "batch-1:insert:1", None),
        ))
        .await
        .expect("first insert");
    assert_eq!(first.status(), StatusCode::OK);
    let first = json_body(first).await;
    assert_eq!(first["success"], true);
    assert_eq!(first["replayed"], false, "the first attempt is not a replay");
    let revision = first["revision"].as_u64().expect("revision returned");

    // The client lost the reply and retries the same operation, still frozen
    // on the revision the first attempt used.
    let replay = app(slides_state(drive.clone()))
        .oneshot(json_post(
            "/api/slides/slide/add",
            &insert_body(&deck.id, "batch-1:insert:1", Some(revision)),
        ))
        .await
        .expect("replay insert");
    assert_eq!(replay.status(), StatusCode::OK);
    let replay = json_body(replay).await;
    assert_eq!(replay["success"], true);
    assert_eq!(replay["replayed"], true, "the retry was not recognised");
    assert_eq!(replay["revision"].as_u64(), Some(revision));

    let reloaded = load_presentation_by_id(&drive, "user-a", &deck.id)
        .await
        .expect("reload deck");
    assert_eq!(reloaded.slides.len(), before + 1, "the replay duplicated");
    let added = reloaded.slides.last().expect("generated slide");
    assert_eq!(
        added.elements[0].content.text.as_deref(),
        Some("Generated heading"),
        "the replay replaced or lost the generated heading"
    );
}

#[tokio::test]
async fn a_stale_revision_is_refused_without_writing() {
    let drive = MemoryDrive::default();
    let deck = seeded_deck(&drive).await;
    let before = deck.slides.len();

    let accepted = app(slides_state(drive.clone()))
        .oneshot(json_post(
            "/api/slides/slide/add",
            &insert_body(&deck.id, "batch-1:insert:1", None),
        ))
        .await
        .expect("first insert");
    let revision = json_body(accepted).await["revision"]
        .as_u64()
        .expect("revision returned");

    let stale = app(slides_state(drive.clone()))
        .oneshot(json_post(
            "/api/slides/slide/add",
            &insert_body(&deck.id, "batch-1:insert:2", Some(revision - 1)),
        ))
        .await
        .expect("stale insert");
    assert_eq!(
        stale.status(),
        StatusCode::CONFLICT,
        "a stale snapshot must not append"
    );
    let stale = json_body(stale).await;
    assert_eq!(stale["code"], "stale_revision");
    assert_eq!(stale["current_revision"].as_u64(), Some(revision));
    assert!(
        stale["error"]
            .as_str()
            .is_some_and(|error| error.contains("stale revision")),
        "the refusal is not explicit: {stale}"
    );

    let reloaded = load_presentation_by_id(&drive, "user-a", &deck.id)
        .await
        .expect("reload deck");
    assert_eq!(reloaded.slides.len(), before + 1, "the stale insert wrote");

    // The same operation, rebased on the revision the service returned, lands.
    let rebased = app(slides_state(drive.clone()))
        .oneshot(json_post(
            "/api/slides/slide/add",
            &insert_body(&deck.id, "batch-1:insert:2", Some(revision)),
        ))
        .await
        .expect("rebased insert");
    assert_eq!(rebased.status(), StatusCode::OK);
}

#[tokio::test]
async fn each_insert_returns_the_revision_the_next_insert_accepts() {
    let drive = MemoryDrive::default();
    let deck = seeded_deck(&drive).await;

    let first = app(slides_state(drive.clone()))
        .oneshot(json_post(
            "/api/slides/slide/add",
            &insert_body(&deck.id, "batch-1:insert:1", None),
        ))
        .await
        .expect("first insert");
    let first_revision = json_body(first).await["revision"]
        .as_u64()
        .expect("revision returned");

    let second = app(slides_state(drive.clone()))
        .oneshot(json_post(
            "/api/slides/slide/add",
            &insert_body(&deck.id, "batch-1:insert:2", Some(first_revision)),
        ))
        .await
        .expect("second insert");
    assert_eq!(second.status(), StatusCode::OK);
    let second_revision = json_body(second).await["revision"]
        .as_u64()
        .expect("revision returned");
    assert!(
        second_revision > first_revision,
        "every accepted insert must advance the revision"
    );

    // The old snapshot is stale even for a brand new operation id.
    let stale = app(slides_state(drive.clone()))
        .oneshot(json_post(
            "/api/slides/slide/add",
            &insert_body(&deck.id, "batch-1:insert:3", Some(first_revision)),
        ))
        .await
        .expect("stale insert");
    assert_eq!(stale.status(), StatusCode::CONFLICT);
}

#[tokio::test]
async fn a_form_insert_without_operation_or_revision_still_appends() {
    let drive = MemoryDrive::default();
    let deck = seeded_deck(&drive).await;
    let before = deck.slides.len();
    let router = app(slides_state(drive.clone()));

    for _ in 0..2 {
        // The HTMX new-slide form knows neither an operation id nor a
        // revision; the historical append behaviour must survive.
        let response = router
            .clone()
            .oneshot(json_post(
                "/api/slides/slide/add",
                &serde_json::json!({
                    "presentation_id": deck.id,
                    "layout": "two_column",
                    "position": 1,
                })
                .to_string(),
            ))
            .await
            .expect("form insert");
        assert_eq!(response.status(), StatusCode::OK);
    }

    let reloaded = load_presentation_by_id(&drive, "user-a", &deck.id)
        .await
        .expect("reload deck");
    assert_eq!(reloaded.slides.len(), before + 2, "append behaviour changed");
    assert!(
        reloaded
            .slides
            .iter()
            .all(|slide| !slide.id.starts_with("ops-")),
        "a form insert must keep a random slide id"
    );
}
