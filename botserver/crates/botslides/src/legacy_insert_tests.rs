//! Legacy server-rendered insert path (#3712).
//!
//! The insert-element modal and its per-type forms are plain HTMX markup that
//! must work before `11_insert_dialog.js` adopts them. These tests drive the
//! assembled router with both body encodings the shell can produce — the
//! `json-enc` extension sends JSON, a bare HTMX form sends urlencoded — and
//! prove the insert is persisted and the refreshed slide is returned.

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

fn post(uri: &str, content_type: &str, body: String) -> Request<Body> {
    Request::builder()
        .method("POST")
        .uri(uri)
        .header("content-type", content_type)
        .body(Body::from(body))
        .expect("request")
}

async fn body_text(response: axum::response::Response) -> String {
    let bytes = axum::body::to_bytes(response.into_body(), 256 * 1024)
        .await
        .expect("body");
    String::from_utf8_lossy(&bytes).to_string()
}

async fn seeded_deck(drive: &MemoryDrive) -> crate::types::Presentation {
    let deck = create_new_presentation("user-a");
    save_presentation_to_drive(drive, "user-a", &deck)
        .await
        .expect("seed deck");
    deck
}

#[tokio::test]
async fn urlencoded_legacy_form_inserts_and_returns_the_slide() {
    let drive = MemoryDrive::default();
    let deck = seeded_deck(&drive).await;
    let body = format!(
        "presentation_id={}&slide_index=0&element_type=text&text=Legacy+text&font_size=18",
        deck.id
    );

    let response = app(slides_state(drive.clone()))
        .oneshot(post(
            "/suite/slides/forms/insert-apply",
            "application/x-www-form-urlencoded",
            body,
        ))
        .await
        .expect("response");
    assert_eq!(response.status(), StatusCode::OK);
    let html = body_text(response).await;
    assert!(
        html.contains("class=\"sl-view\""),
        "the refreshed slide must be returned: {html}"
    );
    assert!(
        html.contains("hx-swap-oob"),
        "the legacy modal must be cleared out of band: {html}"
    );

    let reloaded = load_presentation_by_id(&drive, "user-a", &deck.id)
        .await
        .expect("reload deck");
    let inserted = reloaded.slides[0]
        .elements
        .last()
        .expect("inserted element");
    assert_eq!(inserted.element_type, "text");
    assert_eq!(inserted.content.text.as_deref(), Some("Legacy text"));
    assert_eq!(inserted.style.font_size, Some(18.0));
}

#[tokio::test]
async fn json_legacy_form_from_the_shell_inserts_a_shape() {
    let drive = MemoryDrive::default();
    let deck = seeded_deck(&drive).await;
    let body = serde_json::json!({
        "presentation_id": deck.id,
        "slide_index": "0",
        "element_type": "shape",
        "shape_type": "star",
        "fill": "#3b82f6",
        "width": "240",
        "height": "140",
    })
    .to_string();

    let response = app(slides_state(drive.clone()))
        .oneshot(post(
            "/suite/slides/forms/insert-apply",
            "application/json",
            body,
        ))
        .await
        .expect("response");
    assert_eq!(response.status(), StatusCode::OK);

    let reloaded = load_presentation_by_id(&drive, "user-a", &deck.id)
        .await
        .expect("reload deck");
    let inserted = reloaded.slides[0]
        .elements
        .last()
        .expect("inserted element");
    assert_eq!(inserted.element_type, "shape");
    assert_eq!(inserted.content.shape_type.as_deref(), Some("star"));
    assert_eq!(inserted.width, 240.0);
}

#[tokio::test]
async fn invalid_slide_keeps_the_modal_open_with_an_error() {
    let drive = MemoryDrive::default();
    let deck = seeded_deck(&drive).await;
    let body = format!(
        "presentation_id={}&slide_index=99&element_type=text&text=Out+of+range",
        deck.id
    );

    let response = app(slides_state(drive))
        .oneshot(post(
            "/suite/slides/forms/insert-apply",
            "application/x-www-form-urlencoded",
            body,
        ))
        .await
        .expect("response");
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response
            .headers()
            .get("hx-retarget")
            .and_then(|value| value.to_str().ok()),
        Some("#slides-modal-container"),
        "an error must stay inside the modal"
    );
    let html = body_text(response).await;
    assert!(
        html.contains("sl-error"),
        "the failure must be rendered for the user: {html}"
    );
}
