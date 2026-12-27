//! Q03 (#4720) — executable dual-path proof that a chat/agent verb route and
//! the direct editor route/handler share the same server save/export policy.
//!
//! The chat path resolves the real `verb_endpoint` binding and posts the
//! mapped body to its bound route through `configure_slides_routes()`. The
//! direct path posts the editor body to the same route (or calls the handler).
//! Both operate on the same tenant/document fixture and must produce identical
//! allow/refusal outcomes, including revision and classification policy.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use axum::body::{to_bytes, Body};
use axum::http::{HeaderMap, Method, Request, StatusCode};
use axum::Router;
use botslides::auth::SlidesUser;
use botslides::handlers::handle_save_presentation;
use botslides::storage::{
    create_new_presentation, get_presentation_pptx_path, get_user_presentations_path,
    save_presentation_pptx, save_presentation_to_drive, DriveOps,
};
use botslides::types::{presentation_revision, Presentation, SavePresentationRequest};
use botslides::SlidesState;
use serde_json::{json, Map, Value};
use tower::ServiceExt;

use crate::apps::commands::verb_endpoint;

const OWNER: &str = "user-q03";
const DECK_ID: &str = "deck-q03";

#[derive(Clone, Default)]
struct MemoryDrive {
    objects: Arc<Mutex<HashMap<String, Vec<u8>>>>,
}

impl MemoryDrive {
    fn get(&self, bucket: &str, key: &str) -> Option<Vec<u8>> {
        let objects = self.objects.lock().ok()?;
        objects.get(&format!("{bucket}/{key}")).cloned()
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
        bucket_name: "tenant-q03".to_string(),
        get_default_bot: Arc::new(|_conn: &mut diesel::PgConnection| {
            (uuid::Uuid::nil(), "q03-bot".to_string())
        }),
        revoke_links: None,
    })
}

fn app(state: Arc<SlidesState<MemoryDrive>>) -> Router {
    botslides::routes::configure_slides_routes::<MemoryDrive>().with_state(state)
}

fn request(method: &str, uri: &str, body: Value, user_id: &str) -> Request<Body> {
    let mut request = Request::builder()
        .method(Method::from_bytes(method.as_bytes()).expect("method"))
        .uri(uri)
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .expect("build request");
    request
        .extensions_mut()
        .insert(SlidesUser::new(user_id, "Alice"));
    request
}

async fn response_parts(
    response: axum::response::Response,
) -> (StatusCode, HeaderMap, Vec<u8>) {
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = to_bytes(response.into_body(), 16 * 1024 * 1024)
        .await
        .expect("response body")
        .to_vec();
    (status, headers, bytes)
}

fn header<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name).and_then(|value| value.to_str().ok())
}

fn fixture(export_authorized: bool) -> (Presentation, Vec<u8>) {
    let seed = create_new_presentation(OWNER);
    let package = botslides::pptx::export_to_pptx(&seed).expect("fixture package");
    let mut deck = botslides::pptx::load_pptx(&package).expect("fixture reimport");
    deck.id = DECK_ID.to_string();
    deck.owner_id = OWNER.to_string();
    deck.name = "Quarterly review".to_string();
    deck.classification = Some(json!({
        "level": "internal",
        "label": "Internal",
        "exportAuthorized": export_authorized,
        "shareable": false
    }));
    (deck, package)
}

async fn seed(drive: &MemoryDrive, deck: &Presentation, package: &[u8]) {
    save_presentation_to_drive(drive, OWNER, deck)
        .await
        .expect("seed deck");
    save_presentation_pptx(drive, OWNER, DECK_ID, package)
        .await
        .expect("seed package");
}

fn deck_key() -> String {
    format!(
        "{}/{}.json",
        get_user_presentations_path(OWNER),
        DECK_ID
    )
}

fn mapped_params(
    binding: &crate::apps::commands::VerbEndpoint,
    params: Map<String, Value>,
) -> Value {
    Value::Object(binding.map_params(&params))
}

#[tokio::test]
async fn slides_save_verb_and_direct_route_allow_same_policy_and_target() {
    let (deck, package) = fixture(true);
    let revision = presentation_revision(&deck);
    let drive_agent = MemoryDrive::default();
    let drive_direct = MemoryDrive::default();
    seed(&drive_agent, &deck, &package).await;
    seed(&drive_direct, &deck, &package).await;
    let binding = verb_endpoint("slides.save").expect("slides.save is bound");
    assert_eq!(binding.method, "POST");
    assert_eq!(binding.path, "/api/slides/save");

    let mut params = Map::new();
    params.insert("file_id".to_string(), json!(DECK_ID));
    params.insert("name".to_string(), json!("Shared save"));
    params.insert("revision".to_string(), json!(revision));
    let chat = app(state(drive_agent.clone()))
        .oneshot(request(
            binding.method,
            binding.path,
            mapped_params(binding, params),
            OWNER,
        ))
        .await
        .expect("chat route response");
    let direct = app(state(drive_direct.clone()))
        .oneshot(request(
            "POST",
            "/api/slides/save",
            json!({"id": DECK_ID, "name": "Shared save", "revision": revision}),
            OWNER,
        ))
        .await
        .expect("direct route response");
    let (chat_status, _, chat_bytes) = response_parts(chat).await;
    let (direct_status, _, direct_bytes) = response_parts(direct).await;
    assert_eq!(chat_status, StatusCode::OK, "chat save must be allowed");
    assert_eq!(direct_status, chat_status);
    let chat_body: Value = serde_json::from_slice(&chat_bytes).expect("chat JSON");
    let direct_body: Value = serde_json::from_slice(&direct_bytes).expect("direct JSON");
    for field in ["success", "fidelity", "reason", "code", "retryable", "target"] {
        assert_eq!(
            chat_body.get(field),
            direct_body.get(field),
            "save outcome {field} differs"
        );
    }
    assert_eq!(chat_body["success"], Value::Bool(true));
    assert_eq!(chat_body["target"]["path"], json!(deck_key()));
    assert_eq!(chat_body["target"]["bucket"], json!("gbo"));
    for (label, drive) in [("agent", &drive_agent), ("direct", &drive_direct)] {
        let stored: Presentation = serde_json::from_slice(
            &drive
                .get("gbo", &deck_key())
                .unwrap_or_else(|| panic!("{label} deck missing")),
        )
        .expect("stored deck JSON");
        assert_eq!(stored.name, "Shared save", "{label} deck name");
    }
}

#[tokio::test]
async fn slides_save_verb_and_direct_handler_refuse_stale_revision_identically() {
    let (deck, package) = fixture(true);
    let stale = presentation_revision(&deck).saturating_sub(1);
    let drive_agent = MemoryDrive::default();
    let drive_direct = MemoryDrive::default();
    seed(&drive_agent, &deck, &package).await;
    seed(&drive_direct, &deck, &package).await;
    let before_agent = drive_agent.get("gbo", &deck_key()).expect("before agent");
    let before_direct = drive_direct.get("gbo", &deck_key()).expect("before direct");
    let binding = verb_endpoint("slides.save").expect("slides.save is bound");

    let mut params = Map::new();
    params.insert("file_id".to_string(), json!(DECK_ID));
    params.insert("name".to_string(), json!("Stale edit"));
    params.insert("revision".to_string(), json!(stale));
    let chat = app(state(drive_agent.clone()))
        .oneshot(request(
            binding.method,
            binding.path,
            mapped_params(binding, params),
            OWNER,
        ))
        .await
        .expect("chat route response");
    let (chat_status, _, chat_bytes) = response_parts(chat).await;
    let chat_body: Value = serde_json::from_slice(&chat_bytes).expect("chat JSON");

    let direct = handle_save_presentation::<MemoryDrive>(
        axum::extract::State(state(drive_direct.clone())),
        SlidesUser::new(OWNER, "Alice"),
        axum::Json(SavePresentationRequest {
            new_blank: None,
            id: Some(DECK_ID.to_string()),
            name: Some("Stale edit".to_string()),
            slides: None,
            theme: None,
            revision: Some(stale),
            diagram_updates: None,
        }),
    )
    .await;
    let (direct_status, axum::Json(direct_body)) =
        direct.expect_err("stale direct handler save must be refused");
    assert_eq!(chat_status, StatusCode::CONFLICT);
    assert_eq!(direct_status, chat_status);
    assert_eq!(chat_body["code"], json!("stale_revision"));
    assert_eq!(chat_body["retryable"], Value::Bool(false));
    assert_eq!(
        chat_body, direct_body,
        "agent route and direct handler refusal payloads must match"
    );
    assert_eq!(drive_agent.get("gbo", &deck_key()), Some(before_agent));
    assert_eq!(drive_direct.get("gbo", &deck_key()), Some(before_direct));
}

#[tokio::test]
async fn slides_export_verb_and_direct_route_allow_same_policy_and_download() {
    let (deck, package) = fixture(true);
    let revision = presentation_revision(&deck);
    let drive_agent = MemoryDrive::default();
    let drive_direct = MemoryDrive::default();
    seed(&drive_agent, &deck, &package).await;
    seed(&drive_direct, &deck, &package).await;
    let binding = verb_endpoint("slides.export").expect("slides.export is bound");
    assert_eq!(binding.method, "POST");
    assert_eq!(binding.path, "/api/slides/export");

    let mut params = Map::new();
    params.insert("file_id".to_string(), json!(DECK_ID));
    params.insert("format".to_string(), json!("pptx"));
    params.insert("revision".to_string(), json!(revision));
    let chat = app(state(drive_agent))
        .oneshot(request(
            binding.method,
            binding.path,
            mapped_params(binding, params),
            OWNER,
        ))
        .await
        .expect("chat export");
    let direct = app(state(drive_direct))
        .oneshot(request(
            "POST",
            "/api/slides/export",
            json!({"id": DECK_ID, "format": "pptx", "revision": revision}),
            OWNER,
        ))
        .await
        .expect("direct export");
    let (chat_status, chat_headers, chat_bytes) = response_parts(chat).await;
    let (direct_status, direct_headers, direct_bytes) = response_parts(direct).await;
    assert_eq!(chat_status, StatusCode::OK);
    assert_eq!(direct_status, chat_status);
    for name in [
        "content-type",
        "x-gb-pptx-fidelity",
        "x-gb-pptx-fidelity-reason",
        "x-gb-pptx-warning-codes",
        "x-gb-classification-level",
    ] {
        assert_eq!(
            header(&chat_headers, name),
            header(&direct_headers, name),
            "export header {name} differs"
        );
    }
    assert_eq!(header(&chat_headers, "x-gb-pptx-fidelity"), Some("preserved"));
    assert_eq!(
        chat_bytes, direct_bytes,
        "agent and direct exports must produce the same preserved package"
    );
    assert!(chat_bytes.starts_with(b"PK"));
    assert!(botslides::pptx::load_pptx(&chat_bytes).is_ok());
}

#[tokio::test]
async fn slides_export_verb_and_direct_route_refuse_denied_classification_identically() {
    let (deck, package) = fixture(false);
    let revision = presentation_revision(&deck);
    let drive_agent = MemoryDrive::default();
    let drive_direct = MemoryDrive::default();
    seed(&drive_agent, &deck, &package).await;
    seed(&drive_direct, &deck, &package).await;
    let package_key = get_presentation_pptx_path(OWNER, DECK_ID);
    let before_agent = drive_agent.get("gbo", &package_key).expect("before package");
    let before_direct = drive_direct.get("gbo", &package_key).expect("before package");
    let binding = verb_endpoint("slides.export").expect("slides.export is bound");

    let mut params = Map::new();
    params.insert("file_id".to_string(), json!(DECK_ID));
    params.insert("format".to_string(), json!("pptx"));
    params.insert("revision".to_string(), json!(revision));
    let chat = app(state(drive_agent.clone()))
        .oneshot(request(
            binding.method,
            binding.path,
            mapped_params(binding, params),
            OWNER,
        ))
        .await
        .expect("chat export response");
    let direct = app(state(drive_direct.clone()))
        .oneshot(request(
            "POST",
            "/api/slides/export",
            json!({"id": DECK_ID, "format": "pptx", "revision": revision}),
            OWNER,
        ))
        .await
        .expect("direct export response");
    let (chat_status, _, chat_bytes) = response_parts(chat).await;
    let (direct_status, _, direct_bytes) = response_parts(direct).await;
    let chat_body: Value = serde_json::from_slice(&chat_bytes).expect("chat JSON");
    let direct_body: Value = serde_json::from_slice(&direct_bytes).expect("direct JSON");
    assert_eq!(chat_status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(direct_status, chat_status);
    assert_eq!(chat_body["code"], json!("artifact_export_policy_denied"));
    assert_eq!(chat_body, direct_body);
    assert_eq!(drive_agent.get("gbo", &package_key), Some(before_agent));
    assert_eq!(drive_direct.get("gbo", &package_key), Some(before_direct));
}
