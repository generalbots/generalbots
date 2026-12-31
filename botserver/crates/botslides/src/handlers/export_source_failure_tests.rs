//! #4700 — storage read failures for the preserved source package must stay
//! distinct from missing (legacy regeneration), inaccessible and temporary
//! failures, and must never turn into a downloadable regenerated package or a
//! durable write-back.

use super::handle_export_presentation;
use crate::auth::SlidesUser;
use crate::handlers::presentations::handle_save_presentation;
use crate::storage::{
    content_digest, create_new_presentation, get_presentation_pptx_path,
    get_user_presentations_path, save_presentation_pptx, save_presentation_to_drive,
    save_source_binding, DriveOps,
};
use crate::types::{presentation_revision, Presentation, SourceBinding};
use crate::SlidesState;
use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode};
use axum::routing::post;
use axum::Router;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tower::ServiceExt;

#[derive(Clone, Default)]
struct MemoryDrive {
    objects: Arc<Mutex<HashMap<String, Vec<u8>>>>,
    fail_reads: Arc<Mutex<Option<(String, String)>>>,
}

impl MemoryDrive {
    fn fail_suffix(&self, suffix: &str, message: &str) {
        if let Ok(mut failure) = self.fail_reads.lock() {
            *failure = Some((suffix.to_string(), message.to_string()));
        }
    }

    fn clear_failures(&self) {
        if let Ok(mut failure) = self.fail_reads.lock() {
            *failure = None;
        }
    }

    fn get(&self, bucket: &str, key: &str) -> Option<Vec<u8>> {
        self.objects
            .lock()
            .ok()?
            .get(&format!("{bucket}/{key}"))
            .cloned()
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
        objects.insert(format!("{bucket}/{key}"), body);
        Ok(())
    }

    async fn get_object(&self, bucket: &str, key: &str) -> Result<Vec<u8>, String> {
        if let Ok(failure) = self.fail_reads.lock() {
            if let Some((suffix, message)) = failure.as_ref() {
                if key.ends_with(suffix.as_str()) {
                    return Err(message.clone());
                }
            }
        }
        let objects = self.objects.lock().map_err(|error| error.to_string())?;
        objects
            .get(&format!("{bucket}/{key}"))
            .cloned()
            .ok_or_else(|| "404 Not Found".to_string())
    }

    async fn list_objects(&self, _bucket: &str, _prefix: &str) -> Result<Vec<String>, String> {
        Ok(Vec::new())
    }

    async fn delete_object(&self, _bucket: &str, _key: &str) -> Result<(), String> {
        Ok(())
    }
}

fn state(drive: MemoryDrive) -> Arc<SlidesState<MemoryDrive>> {
    let manager =
        diesel::r2d2::ConnectionManager::<diesel::PgConnection>::new("postgres://localhost/unused");
    let conn = diesel::r2d2::Pool::builder()
        .max_size(1)
        .connection_timeout(std::time::Duration::from_millis(100))
        .build_unchecked(manager);
    Arc::new(SlidesState {
        drive: Some(drive),
        conn: Arc::new(conn),
        bucket_name: "test-bucket".to_string(),
        get_default_bot: Arc::new(|_conn: &mut diesel::PgConnection| {
            (uuid::Uuid::nil(), "test-bot".to_string())
        }),
        revoke_links: Some(Arc::new(|_: &str, _: &str| -> Result<(), String> { Ok(()) })),
    })
}

async fn as_user(
    mut request: Request<Body>,
    next: axum::middleware::Next,
) -> axum::response::Response {
    request
        .extensions_mut()
        .insert(SlidesUser::new("user-a", "Alice"));
    next.run(request).await
}

fn app(state: Arc<SlidesState<MemoryDrive>>) -> Router {
    Router::new()
        .route(
            "/api/slides/save",
            post(handle_save_presentation::<MemoryDrive>),
        )
        .route(
            "/api/slides/export",
            post(handle_export_presentation::<MemoryDrive>),
        )
        .with_state(state)
        .layer(axum::middleware::from_fn(as_user))
}

fn classification() -> Value {
    json!({
        "level": "internal",
        "label": "Internal",
        "exportAuthorized": true,
        "shareable": false
    })
}

fn fixture_deck() -> (Presentation, Vec<u8>) {
    let seed = create_new_presentation("user-a");
    let package = crate::pptx::export_to_pptx(&seed).expect("fixture package");
    let mut deck = crate::pptx::load_pptx(&package).expect("fixture reimport");
    deck.id = seed.id;
    deck.owner_id = "user-a".to_string();
    deck.name = "Source failure fixture".to_string();
    deck.classification = Some(classification());
    (deck, package)
}

async fn seed(drive: &MemoryDrive, deck: &Presentation, package: &[u8]) {
    save_presentation_to_drive(drive, "user-a", deck)
        .await
        .expect("seed deck");
    save_presentation_pptx(drive, "user-a", &deck.id, package)
        .await
        .expect("seed package");
}

fn export_request(id: &str, revision: u64) -> Request<Body> {
    Request::builder()
        .method("POST")
        .uri("/api/slides/export")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({"id": id, "format": "pptx", "revision": revision}).to_string(),
        ))
        .expect("export request")
}

async fn response_parts(
    response: axum::response::Response,
) -> (StatusCode, HeaderMap, Vec<u8>) {
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = axum::body::to_bytes(response.into_body(), 16 * 1024 * 1024)
        .await
        .expect("response body");
    (status, headers, bytes.to_vec())
}

fn header<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name).and_then(|value| value.to_str().ok())
}

#[tokio::test]
async fn temporary_source_read_failure_refuses_export_and_retry_preserves_the_package() {
    let drive = MemoryDrive::default();
    let (deck, package) = fixture_deck();
    let revision = presentation_revision(&deck);
    let package_path = get_presentation_pptx_path("user-a", &deck.id);
    seed(&drive, &deck, &package).await;
    drive.fail_suffix(".pptx", "connection reset by peer");

    let response = app(state(drive.clone()))
        .oneshot(export_request(&deck.id, revision))
        .await
        .expect("export response");
    let (status, _, bytes) = response_parts(response).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    let body: Value = serde_json::from_slice(&bytes).expect("refusal JSON");
    assert_eq!(body["code"], "slides_export_refused");
    assert_eq!(body["reason"], "source_unreadable");
    assert_eq!(body["failure"], "temporary");
    assert_eq!(body["retryable"], true);
    assert!(!bytes.starts_with(b"PK"), "no regenerated download is produced");
    assert_eq!(
        drive.get("gbo", &package_path).expect("source package"),
        package,
        "a failed read must not mutate or delete the stored source package"
    );

    drive.clear_failures();
    let response = app(state(drive))
        .oneshot(export_request(&deck.id, revision))
        .await
        .expect("retry export response");
    let (status, headers, bytes) = response_parts(response).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(header(&headers, "x-gb-pptx-fidelity"), Some("preserved"));
    assert_eq!(header(&headers, "x-gb-pptx-fidelity-reason"), Some("none"));
    assert!(bytes.starts_with(b"PK"));
}

#[tokio::test]
async fn inaccessible_source_read_failure_refuses_export_without_download() {
    let drive = MemoryDrive::default();
    let (deck, package) = fixture_deck();
    let revision = presentation_revision(&deck);
    seed(&drive, &deck, &package).await;
    drive.fail_suffix(".pptx", "403 AccessDenied");

    let response = app(state(drive))
        .oneshot(export_request(&deck.id, revision))
        .await
        .expect("export response");
    let (status, _, bytes) = response_parts(response).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let body: Value = serde_json::from_slice(&bytes).expect("refusal JSON");
    assert_eq!(body["code"], "slides_export_refused");
    assert_eq!(body["reason"], "source_unreadable");
    assert_eq!(body["failure"], "inaccessible");
    assert_eq!(body["retryable"], false);
    assert!(!bytes.starts_with(b"PK"), "no regenerated download is produced");
}

#[tokio::test]
async fn a_readable_unclassified_legacy_deck_exports_with_the_internal_default() {
    let drive = MemoryDrive::default();
    let (mut deck, package) = fixture_deck();
    deck.classification = None;
    let source_path = format!("users/user-a/{}.pptx", deck.id);
    deck.source_bucket = Some("test-bucket".to_string());
    deck.source_path = Some(source_path.clone());
    let revision = presentation_revision(&deck);
    seed(&drive, &deck, &package).await;
    drive
        .put_object("test-bucket", &source_path, package.clone(), "application/pptx")
        .await
        .expect("seed Drive source");

    let response = app(state(drive))
        .oneshot(export_request(&deck.id, revision))
        .await
        .expect("export response");
    let (status, headers, bytes) = response_parts(response).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(header(&headers, "x-gb-pptx-fidelity"), Some("preserved"));
    assert_eq!(header(&headers, "x-gb-classification-level"), Some("internal"));
    assert!(bytes.starts_with(b"PK"));
}

#[tokio::test]
async fn save_source_package_read_failure_is_not_written_and_keeps_the_source() {
    let cases = [
        ("connection reset by peer", "source_read_failed", true),
        ("403 AccessDenied", "source_inaccessible", false),
    ];
    for (message, expected_code, expected_retryable) in cases {
        let drive = MemoryDrive::default();
        let (mut deck, package) = fixture_deck();
        let source_path = format!("users/user-a/{}.pptx", deck.id);
        deck.source_bucket = Some("test-bucket".to_string());
        deck.source_path = Some(source_path.clone());
        let revision = presentation_revision(&deck);
        seed(&drive, &deck, &package).await;
        drive
            .put_object("test-bucket", &source_path, package.clone(), "application/pptx")
            .await
            .expect("seed source object");
        let binding = SourceBinding {
            bucket: "test-bucket".to_string(),
            path: source_path.clone(),
            digest: Some(content_digest(&package)),
            model_revision: Some(revision),
            baseline_revision: Some(revision),
            ..Default::default()
        };
        save_source_binding(&drive, "user-a", &deck.id, &binding)
            .await
            .expect("seed binding");
        drive.fail_suffix(".pptx", message);

        let body = json!({
            "id": deck.id,
            "name": "Must not report durable",
            "revision": revision
        });
        let response = app(state(drive.clone()))
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/slides/save")
                    .header("content-type", "application/json")
                    .body(Body::from(body.to_string()))
                    .expect("save request"),
            )
            .await
            .expect("save response");
        let (status, _, bytes) = response_parts(response).await;
        assert_eq!(status, StatusCode::OK, "{message}");
        let saved: Value = serde_json::from_slice(&bytes).expect("save JSON");
        assert_eq!(saved["success"], true, "{message}");
        assert_eq!(saved["fidelity"], "not_written", "{message}");
        assert_eq!(saved["reason"], expected_code, "{message}");
        assert_eq!(saved["code"], expected_code, "{message}");
        assert_eq!(saved["retryable"], expected_retryable, "{message}");
        assert!(saved.get("target").is_none(), "{message}: no durable target");
        assert!(!bytes.starts_with(b"PK"), "{message}");
        assert_eq!(
            drive
                .get("test-bucket", &source_path)
                .expect("source object remains"),
            package,
            "{message}: the opened source object must stay intact"
        );
        let stored_path = format!(
            "{}/{}.json",
            get_user_presentations_path("user-a"),
            deck.id
        );
        let stored: Presentation = serde_json::from_slice(
            &drive.get("gbo", &stored_path).expect("stored deck JSON"),
        )
        .expect("stored deck parses");
        assert_eq!(stored.name, "Must not report durable", "{message}");
    }
}

#[tokio::test]
async fn deck_read_failures_stay_distinct_and_never_download() {
    let cases = [
        ("403 AccessDenied", StatusCode::FORBIDDEN, "slides_export_inaccessible", false),
        (
            "connection reset by peer",
            StatusCode::SERVICE_UNAVAILABLE,
            "slides_export_read_failed",
            true,
        ),
    ];
    for (message, expected_status, expected_code, expected_retryable) in cases {
        let drive = MemoryDrive::default();
        let (deck, package) = fixture_deck();
        let revision = presentation_revision(&deck);
        seed(&drive, &deck, &package).await;
        drive.fail_suffix(".json", message);

        let response = app(state(drive))
            .oneshot(export_request(&deck.id, revision))
            .await
            .expect("export response");
        let (status, _, bytes) = response_parts(response).await;
        assert_eq!(status, expected_status, "{message}");
        let body: Value = serde_json::from_slice(&bytes).expect("read failure JSON");
        assert_eq!(body["code"], expected_code, "{message}");
        assert_eq!(body["retryable"], expected_retryable, "{message}");
        assert!(!bytes.starts_with(b"PK"), "{message}");
    }
}
