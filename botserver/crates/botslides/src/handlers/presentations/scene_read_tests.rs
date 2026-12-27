//! Handler-level proofs for the additive R05 presentation scene geometry read.
//!
//! Uses the real load / get-by-id handlers with an in-memory Drive so the
//! response shape, owner scope, package fallback and typed omissions are
//! exercised without a server, database row or browser.

use super::*;
use crate::auth::SlidesUser;
use crate::storage::{
    get_presentation_pptx_path, get_user_presentations_path, save_presentation_to_drive,
    DriveOps,
};
use crate::types::{LoadQuery, Presentation};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

#[derive(Clone, Default)]
struct MemoryDrive {
    objects: Arc<Mutex<HashMap<String, Vec<u8>>>>,
    fail_pptx_reads: Arc<Mutex<bool>>,
}

impl MemoryDrive {
    fn fail_pptx_reads(&self) {
        if let Ok(mut fail) = self.fail_pptx_reads.lock() {
            *fail = true;
        }
    }

    fn stored_deck(&self, owner: &str, deck_id: &str) -> Vec<u8> {
        let path = format!("{}/{}.json", get_user_presentations_path(owner), deck_id);
        let objects = self.objects.lock().expect("drive lock");
        objects
            .get(&format!("gbo/{path}"))
            .cloned()
            .expect("stored deck")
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
        if key.ends_with(".pptx") && *self.fail_pptx_reads.lock().map_err(|e| e.to_string())? {
            return Err("package read timed out".to_string());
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
        revoke_links: None,
    })
}

fn alice() -> SlidesUser {
    SlidesUser::new("user-a", "Alice")
}

fn bob() -> SlidesUser {
    SlidesUser::new("user-b", "Bob")
}

fn query(id: &str, geometry: Option<&str>) -> LoadQuery {
    LoadQuery {
        id: Some(id.to_string()),
        scene_geometry: geometry.map(str::to_string),
        include_scene_geometry: None,
    }
}

async fn seed_deck(drive: &MemoryDrive) -> Presentation {
    let mut deck = create_new_presentation("user-a");
    deck.name = "Scene consumer deck".to_string();
    if let Some(element) = deck.slides.first_mut().and_then(|slide| slide.elements.first_mut()) {
        element.content.text = Some("Geometry title".to_string());
        element.content.html = Some("<h1>Geometry title</h1>".to_string());
    }
    save_presentation_to_drive(drive, "user-a", &deck)
        .await
        .expect("seed deck");
    deck
}

fn assert_legacy_fields_preserved(value: &Value, deck: &Presentation) {
    let legacy = serde_json::to_value(deck).expect("legacy deck JSON");
    let legacy_object = legacy.as_object().expect("deck object");
    for (key, expected) in legacy_object {
        assert_eq!(&value[key], expected, "legacy field {key} changed");
    }
}

#[tokio::test(flavor = "current_thread")]
async fn legacy_load_response_is_unchanged_without_geometry_request() {
    let drive = MemoryDrive::default();
    let deck = seed_deck(&drive).await;
    let stored_before = drive.stored_deck("user-a", &deck.id);

    let Json(response) = handle_load_presentation(
        State(state(drive.clone())),
        alice(),
        Query(query(&deck.id, None)),
    )
    .await
    .expect("legacy load");

    assert_eq!(
        serde_json::to_string(&response).expect("response JSON"),
        serde_json::to_string(&deck).expect("legacy deck JSON"),
        "legacy response bytes must match the presentation JSON"
    );
    let value = serde_json::to_value(&response).expect("response value");
    assert!(value.get("scene_geometry").is_none());
    assert!(value.get("scene_geometry_source").is_none());
    assert!(value.get("scene_geometry_error").is_none());
    assert_eq!(drive.stored_deck("user-a", &deck.id), stored_before);
}

#[tokio::test(flavor = "current_thread")]
async fn requested_geometry_uses_model_fallback_when_package_is_absent() {
    let drive = MemoryDrive::default();
    let deck = seed_deck(&drive).await;
    let stored_before = drive.stored_deck("user-a", &deck.id);

    let Json(response) = handle_load_presentation(
        State(state(drive.clone())),
        alice(),
        Query(query(&deck.id, Some("1"))),
    )
    .await
    .expect("scene load");

    let value = serde_json::to_value(&response).expect("response value");
    assert_legacy_fields_preserved(&value, &deck);
    assert_eq!(value["scene_geometry_source"], "model");
    assert!(value.get("scene_geometry_error").is_none());
    let geometry = value
        .get("scene_geometry")
        .expect("additive scene geometry");
    assert_eq!(geometry["slide_count"], serde_json::json!(1));
    assert!(geometry["width_css_px"].as_f64().is_some_and(|width| width > 0.0));
    assert_eq!(geometry["slides"][0]["slide_name"], "Slide 1");
    assert!(geometry["slides"][0]["shapes"]
        .as_array()
        .is_some_and(|shapes| !shapes.is_empty()));
    assert_eq!(geometry["slides"][0]["static_frame_only"], true);
    assert_eq!(geometry["slides"][0]["animation_playback_validated"], false);
    assert_eq!(drive.stored_deck("user-a", &deck.id), stored_before);
}

#[tokio::test(flavor = "current_thread")]
async fn package_backed_geometry_uses_the_preserved_package() {
    let drive = MemoryDrive::default();
    let deck = seed_deck(&drive).await;
    let package = crate::pptx::export_to_pptx(&deck).expect("fixture package");
    drive
        .put_object(
            "gbo",
            &get_presentation_pptx_path("user-a", &deck.id),
            package,
            "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        )
        .await
        .expect("seed package");

    let Json(response) = handle_load_presentation(
        State(state(drive)),
        alice(),
        Query(query(&deck.id, Some("true"))),
    )
    .await
    .expect("package scene load");
    let value = serde_json::to_value(&response).expect("response value");
    assert_eq!(value["scene_geometry_source"], "package");
    assert!(value["scene_geometry"].is_object());
    assert!(value.get("scene_geometry_error").is_none());
}

#[tokio::test(flavor = "current_thread")]
async fn get_by_id_accepts_the_include_scene_geometry_alias() {
    let drive = MemoryDrive::default();
    let deck = seed_deck(&drive).await;
    let request = LoadQuery {
        id: None,
        scene_geometry: None,
        include_scene_geometry: Some("on".to_string()),
    };
    let Json(response) = handle_get_presentation_by_id(
        State(state(drive)),
        alice(),
        Query(request),
        Path(deck.id.clone()),
    )
    .await
    .expect("get by id scene read");
    let value = serde_json::to_value(&response).expect("response value");
    assert_legacy_fields_preserved(&value, &deck);
    assert_eq!(value["scene_geometry_source"], "model");
    assert!(value["scene_geometry"].is_object());
}

#[tokio::test(flavor = "current_thread")]
async fn unreadable_package_is_a_typed_retryable_omission() {
    let drive = MemoryDrive::default();
    let deck = seed_deck(&drive).await;
    drive.fail_pptx_reads();

    let Json(response) = handle_load_presentation(
        State(state(drive.clone())),
        alice(),
        Query(query(&deck.id, Some("1"))),
    )
    .await
    .expect("deck read still succeeds");
    let value = serde_json::to_value(&response).expect("response value");
    assert_legacy_fields_preserved(&value, &deck);
    assert!(value.get("scene_geometry").is_none());
    assert!(value.get("scene_geometry_source").is_none());
    assert_eq!(value["scene_geometry_error"]["code"], "scene_package_unavailable");
    assert_eq!(value["scene_geometry_error"]["retryable"], true);
}

#[tokio::test(flavor = "current_thread")]
async fn unsupported_package_is_a_typed_non_retryable_omission() {
    let drive = MemoryDrive::default();
    let deck = seed_deck(&drive).await;
    drive
        .put_object(
            "gbo",
            &get_presentation_pptx_path("user-a", &deck.id),
            b"not a presentation package".to_vec(),
            "application/octet-stream",
        )
        .await
        .expect("seed invalid package");

    let Json(response) = handle_load_presentation(
        State(state(drive)),
        alice(),
        Query(query(&deck.id, Some("1"))),
    )
    .await
    .expect("deck read still succeeds");
    let value = serde_json::to_value(&response).expect("response value");
    assert_legacy_fields_preserved(&value, &deck);
    assert!(value.get("scene_geometry").is_none());
    assert!(value.get("scene_geometry_source").is_none());
    assert_eq!(value["scene_geometry_error"]["code"], "scene_package_unsupported");
    assert_eq!(value["scene_geometry_error"]["retryable"], false);
}

#[tokio::test(flavor = "current_thread")]
async fn geometry_request_does_not_bypass_owner_scope() {
    let drive = MemoryDrive::default();
    let deck = seed_deck(&drive).await;
    let result = handle_load_presentation(
        State(state(drive)),
        bob(),
        Query(query(&deck.id, Some("1"))),
    )
    .await;
    let (status, Json(body)) = result.err().expect("another owner must not read the deck");
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(body.get("scene_geometry").is_none());
    assert!(body.get("slides").is_none());
}
