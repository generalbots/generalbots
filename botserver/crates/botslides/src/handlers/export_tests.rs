//! #4700 — handler/service proofs for revisioned export and save-back policy.

use super::check_export_revision;
use super::handle_export_presentation;
use crate::auth::SlidesUser;
use crate::handlers::presentations::{handle_load_presentation, handle_save_presentation};
use crate::storage::{
    create_new_presentation, get_presentation_pptx_path, get_user_presentations_path,
    save_presentation_pptx, save_presentation_to_drive, DriveOps,
};
use crate::types::{presentation_revision, ExportRequest, Presentation};
use crate::SlidesState;
use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode};
use axum::routing::{get, post};
use axum::Router;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tower::ServiceExt;

#[derive(Clone, Default)]
struct MemoryDrive {
    objects: Arc<Mutex<HashMap<String, Vec<u8>>>>,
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
            "/api/slides/load",
            get(handle_load_presentation::<MemoryDrive>),
        )
        .route("/api/slides/export", post(handle_export_presentation::<MemoryDrive>))
        .with_state(state)
        .layer(axum::middleware::from_fn(as_user))
}

fn internal_classification() -> Value {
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
    deck.name = "Quarterly review".to_string();
    deck.classification = Some(internal_classification());
    (deck, package)
}

async fn seed(drive: &MemoryDrive, deck: &Presentation, package: &[u8]) {
    save_presentation_to_drive(drive, "user-a", deck)
        .await
        .expect("seed deck");
    save_presentation_pptx(drive, "user-a", &deck.id, package)
        .await
        .expect("seed source package");
}

fn export_request(id: &str, revision: Option<u64>) -> Request<Body> {
    let body = match revision {
        Some(revision) => json!({"id": id, "format": "pptx", "revision": revision}),
        None => json!({"id": id, "format": "pptx"}),
    };
    Request::builder()
        .method("POST")
        .uri("/api/slides/export")
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .expect("export request")
}

fn save_request(id: &str, revision: u64) -> Request<Body> {
    let body = json!({
        "id": id,
        "name": "Cold reopen save",
        "revision": revision
    });
    Request::builder()
        .method("POST")
        .uri("/api/slides/save")
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .expect("save request")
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

#[test]
fn an_export_selected_at_the_current_revision_is_allowed() {
    let presentation = create_new_presentation("owner");
    let revision = presentation_revision(&presentation);
    let request: ExportRequest = serde_json::from_str(&format!(
        r#"{{"id":"{}","format":"pptx","revision":{}}}"#,
        presentation.id, revision
    ))
    .expect("export request");
    assert!(check_export_revision(&request, &presentation).is_ok());
}

#[test]
fn an_export_selected_at_an_older_revision_is_refused_with_409() {
    let presentation = create_new_presentation("owner");
    let revision = presentation_revision(&presentation);
    let request: ExportRequest = serde_json::from_str(&format!(
        r#"{{"id":"{}","format":"pptx","revision":{}}}"#,
        presentation.id,
        revision.saturating_sub(1)
    ))
    .expect("export request");
    let (status, body) = check_export_revision(&request, &presentation)
        .expect_err("stale export must be refused");
    assert_eq!(status, axum::http::StatusCode::CONFLICT);
    assert_eq!(body.0["code"], "stale_revision");
    assert_eq!(body.0["revision"], revision.saturating_sub(1));
    assert_eq!(body.0["current_revision"], revision);
    assert_eq!(body.0["retryable"], false);
}

#[test]
fn an_out_of_range_patch_is_refused_and_never_reported_as_an_in_place_save() {
    let (mut deck, package) = fixture_deck();
    deck.slides[0].elements[0].x = 1.0e30;
    let exported = crate::pptx::export_pptx_with_original(&deck, Some(&package))
        .expect("regenerated recovery preview");
    assert!(exported.refused, "geometry_out_of_range must refuse write-back");
    assert_eq!(exported.reason, Some("patch_refused"));
    assert_eq!(exported.patch.warning_codes(), "geometry_out_of_range");
    assert!(!exported.in_place);
    assert!(exported.fidelity.starts_with("regenerated"));
}

#[tokio::test]
async fn stale_revision_export_route_returns_409_without_touching_the_source() {
    let drive = MemoryDrive::default();
    let (deck, package) = fixture_deck();
    seed(&drive, &deck, &package).await;
    let current = presentation_revision(&deck);
    let stale = current.saturating_sub(1);
    let source_path = get_presentation_pptx_path("user-a", &deck.id);
    let before = drive
        .get_object("gbo", &source_path)
        .await
        .expect("seeded package");

    let response = app(state(drive.clone()))
        .oneshot(export_request(&deck.id, Some(stale)))
        .await
        .expect("export response");
    let (status, _, bytes) = response_parts(response).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let body: Value = serde_json::from_slice(&bytes).expect("refusal JSON");
    assert_eq!(body["code"], "stale_revision");
    assert_eq!(body["revision"].as_u64(), Some(stale));
    assert_eq!(body["current_revision"].as_u64(), Some(current));
    assert_eq!(body["retryable"], false);
    assert!(
        !bytes.starts_with(b"PK"),
        "a stale export must not return a silently regenerated package"
    );
    assert_eq!(
        drive.get_object("gbo", &source_path).await.expect("source"),
        before,
        "a stale export must not mutate the source package"
    );
}

#[tokio::test]
async fn current_revision_export_route_returns_the_preserved_package() {
    let drive = MemoryDrive::default();
    let (deck, package) = fixture_deck();
    seed(&drive, &deck, &package).await;
    let current = presentation_revision(&deck);

    let response = app(state(drive.clone()))
        .oneshot(export_request(&deck.id, Some(current)))
        .await
        .expect("export response");
    let (status, headers, bytes) = response_parts(response).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        header(&headers, "content-type")
            .is_some_and(|value| value.contains("presentationml.presentation")),
        "{headers:?}"
    );
    assert_eq!(header(&headers, "x-gb-pptx-fidelity"), Some("preserved"));
    assert_eq!(header(&headers, "x-gb-pptx-fidelity-reason"), Some("none"));
    assert_eq!(header(&headers, "x-gb-pptx-warning-codes"), Some("none"));
    assert!(bytes.starts_with(b"PK"), "response must be a PPTX zip");
    assert!(crate::pptx::load_pptx(&bytes).is_ok(), "export stays readable");
}

#[tokio::test]
async fn unreadable_source_export_route_returns_409_refusal() {
    let drive = MemoryDrive::default();
    let (deck, _) = fixture_deck();
    seed(&drive, &deck, b"not a powerpoint package").await;
    let current = presentation_revision(&deck);

    let response = app(state(drive))
        .oneshot(export_request(&deck.id, Some(current)))
        .await
        .expect("export response");
    let (status, _, bytes) = response_parts(response).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let body: Value = serde_json::from_slice(&bytes).expect("refusal JSON");
    assert_eq!(body["code"], "slides_export_refused");
    assert_eq!(body["reason"], "source_unreadable");
    assert_eq!(body["retryable"], false);
    assert!(
        !bytes.starts_with(b"PK"),
        "an unreadable source must not return a regenerated recovery download"
    );
}

#[tokio::test]
async fn refused_patch_exports_return_409_refusals() {
    let cases = [
        (
            "empty_presentation",
            (|deck: &mut Presentation| deck.slides.clear()) as fn(&mut Presentation),
        ),
        (
            "geometry_out_of_range",
            (|deck: &mut Presentation| deck.slides[0].elements[0].x = 1.0e30)
                as fn(&mut Presentation),
        ),
    ];
    for (warning, mutate) in cases {
        let label = "patch_refused";
        let drive = MemoryDrive::default();
        let (mut deck, package) = fixture_deck();
        mutate(&mut deck);
        seed(&drive, &deck, &package).await;
        let current = presentation_revision(&deck);
        let response = app(state(drive))
            .oneshot(export_request(&deck.id, Some(current)))
            .await
            .expect("export response");
        let (status, _, bytes) = response_parts(response).await;
        assert_eq!(status, StatusCode::CONFLICT, "{warning}");
        let body: Value = serde_json::from_slice(&bytes).expect("refusal JSON");
        assert_eq!(body["code"], "slides_export_refused", "{warning}");
        assert_eq!(body["reason"], label, "{warning}");
        assert_eq!(body["warnings"], warning, "{warning}");
        assert_eq!(body["retryable"], false, "{warning}");
        assert!(
            !bytes.starts_with(b"PK"),
            "{warning}: refusal must not return a regenerated download"
        );
    }
}

#[tokio::test]
async fn one_save_then_cold_reopen_then_export_uses_the_persisted_revision() {
    let drive = MemoryDrive::default();
    let (deck, package) = fixture_deck();
    seed(&drive, &deck, &package).await;
    let old_revision = presentation_revision(&deck);

    let response = app(state(drive.clone()))
        .oneshot(save_request(&deck.id, old_revision))
        .await
        .expect("save response");
    let (status, _, bytes) = response_parts(response).await;
    assert_eq!(status, StatusCode::OK);
    let saved: Value = serde_json::from_slice(&bytes).expect("save JSON");
    assert_eq!(saved["success"], true);
    assert_eq!(saved["fidelity"], "model_only");
    let expected_path = format!(
        "{}/{}.json",
        get_user_presentations_path("user-a"),
        deck.id
    );
    assert_eq!(saved["target"]["path"].as_str(), Some(expected_path.as_str()));

    // Cold reopen: brand-new state/router instance sharing only persisted bytes.
    let reopen_uri = format!("/api/slides/load?id={}", deck.id);
    let response = app(state(drive.clone()))
        .oneshot(
            Request::builder()
                .method("GET")
                .uri(reopen_uri)
                .body(Body::empty())
                .expect("load request"),
        )
        .await
        .expect("load response");
    let (status, _, bytes) = response_parts(response).await;
    assert_eq!(status, StatusCode::OK);
    let reopened: Presentation = serde_json::from_slice(&bytes).expect("reopened deck");
    assert_eq!(reopened.name, "Cold reopen save");
    let current_revision = presentation_revision(&reopened);
    assert!(current_revision > old_revision);

    let response = app(state(drive.clone()))
        .oneshot(export_request(&deck.id, Some(current_revision)))
        .await
        .expect("current export response");
    let (status, headers, bytes) = response_parts(response).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(header(&headers, "x-gb-pptx-fidelity"), Some("preserved"));
    assert!(bytes.starts_with(b"PK"));

    let response = app(state(drive))
        .oneshot(export_request(&deck.id, Some(old_revision)))
        .await
        .expect("stale export response");
    let (status, _, bytes) = response_parts(response).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let body: Value = serde_json::from_slice(&bytes).expect("stale JSON");
    assert_eq!(body["code"], "stale_revision");
    assert_eq!(body["revision"].as_u64(), Some(old_revision));
    assert_eq!(
        body["current_revision"].as_u64(),
        Some(current_revision)
    );
}

#[tokio::test]
async fn an_out_of_range_geometry_save_is_not_written_and_names_no_target() {
    let drive = MemoryDrive::default();
    let (mut deck, package) = fixture_deck();
    deck.source_bucket = Some("test-bucket".to_string());
    deck.source_path = Some(format!("users/user-a/{}.pptx", deck.id));
    deck.slides[0].elements[0].x = 1.0e30;
    seed(&drive, &deck, &package).await;
    let current = presentation_revision(&deck);

    let response = app(state(drive))
        .oneshot(save_request(&deck.id, current))
        .await
        .expect("save response");
    let (status, _, bytes) = response_parts(response).await;
    assert_eq!(status, StatusCode::OK);
    let body: Value = serde_json::from_slice(&bytes).expect("save JSON");
    assert_eq!(body["success"], true);
    assert_eq!(body["fidelity"], "not_written");
    assert_eq!(body["reason"], "patch_refused");
    assert_eq!(body["code"], "patch_refused");
    assert_eq!(body["retryable"], false);
    assert!(body.get("target").is_none(), "nothing durable was written");
    assert_eq!(
        body["patch"]["warnings"][0]["code"], "geometry_out_of_range",
        "patch refusal stays observable"
    );
}
