//! #4186 — Drive-backed source-version guard for canvas element updates.
//!
//! An external replacement of the opened Drive source must refuse the canvas
//! edit before the model/revision is persisted, returning the typed conflict
//! options and leaving the source and stored deck untouched. A matching source
//! and a local-only deck keep the existing update behavior.

use super::*;
use crate::auth::SlidesUser;
use crate::storage::{
    content_digest, get_presentation_source_path, get_user_presentations_path,
    load_presentation_by_id, save_presentation_to_drive, save_source_binding, DriveOps,
};
use crate::types::{presentation_revision, Presentation, SourceBinding};
use crate::SlidesState;
use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use serde_json::json;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

const OWNER: &str = "user-a";
const BUCKET: &str = "test-bucket";

#[derive(Clone, Default)]
struct MemoryDrive {
    objects: Arc<Mutex<HashMap<String, Vec<u8>>>>,
}

impl MemoryDrive {
    fn get(&self, bucket: &str, key: &str) -> Option<Vec<u8>> {
        self.objects
            .lock()
            .ok()
            .and_then(|objects| objects.get(&format!("{bucket}/{key}")).cloned())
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
        .connection_timeout(std::time::Duration::from_millis(100))
        .build_unchecked(manager);
    Arc::new(SlidesState {
        drive: Some(drive),
        conn: Arc::new(conn),
        bucket_name: BUCKET.to_string(),
        get_default_bot: Arc::new(|_conn: &mut diesel::PgConnection| {
            (uuid::Uuid::nil(), "test-bot".to_string())
        }),
        revoke_links: None,
    })
}

async fn seed_source_deck(
    drive: &MemoryDrive,
    source_bytes: &[u8],
) -> (Presentation, String, String, String) {
    let deck = crate::storage::create_new_presentation(OWNER);
    let element_id = deck.slides[0].elements[0].id.clone();
    let source_path = format!("users/{OWNER}/{}.pptx", deck.id);
    let mut deck = deck;
    deck.source_bucket = Some(BUCKET.to_string());
    deck.source_path = Some(source_path.clone());
    save_presentation_to_drive(drive, OWNER, &deck)
        .await
        .expect("seed deck JSON");
    drive
        .put_object(BUCKET, &source_path, source_bytes.to_vec(), "application/pptx")
        .await
        .expect("seed source bytes");
    let revision = presentation_revision(&deck);
    save_source_binding(
        drive,
        OWNER,
        &deck.id,
        &SourceBinding {
            bucket: BUCKET.to_string(),
            path: source_path.clone(),
            digest: Some(content_digest(source_bytes)),
            model_revision: Some(revision),
            baseline_revision: Some(revision),
            pending_edits: false,
            ..SourceBinding::default()
        },
    )
    .await
    .expect("seed source binding");
    let deck_path = format!(
        "{}/{}.json",
        get_user_presentations_path(OWNER),
        deck.id
    );
    (deck, source_path, deck_path, element_id)
}

fn update_payload(deck_id: &str, element_id: &str, x: f64) -> serde_json::Value {
    json!({
        "presentation_id": deck_id,
        "slide_index": 0,
        "element_id": element_id,
        "x": x
    })
}

#[tokio::test]
async fn stale_drive_source_refuses_element_update_and_keeps_both_sides_untouched() {
    let drive = MemoryDrive::default();
    let original_source = b"opened source bytes".to_vec();
    let (deck, source_path, deck_path, element_id) =
        seed_source_deck(&drive, &original_source).await;
    let binding_path = get_presentation_source_path(OWNER, &deck.id);
    let binding_before = drive.get("gbo", &binding_path).expect("seeded binding");
    let deck_before = drive.get("gbo", &deck_path).expect("seeded deck");

    let external_source = b"external replacement bytes".to_vec();
    drive
        .put_object(BUCKET, &source_path, external_source.clone(), "application/pptx")
        .await
        .expect("external replacement");

    let result = handle_update_element(
        State(state(drive.clone())),
        SlidesUser::new(OWNER, "Alice"),
        Json(update_payload(&deck.id, &element_id, 321.0)),
    )
    .await;

    let (status, Json(body)) = result.err().expect("stale source must refuse the edit");
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], "source_version_conflict");
    assert_eq!(body["success"], false);
    assert_eq!(body["save"], "not-saved");
    assert_eq!(body["retryable"], false);
    let options = body["options"].as_array().expect("conflict options");
    for expected in ["save_my_copy", "reload_from_drive", "review_changes"] {
        assert!(
            options.iter().any(|option| option == expected),
            "missing conflict option {expected}"
        );
    }
    assert_eq!(body["conflict"]["code"], "source_version_conflict");
    assert_eq!(body["presentation_id"], deck.id.as_str());
    assert_eq!(body["stored_digest"].as_str(), Some(content_digest(&original_source).as_str()));
    assert_eq!(body["incoming_digest"].as_str(), Some(content_digest(&external_source).as_str()));

    assert_eq!(
        drive.get("gbo", &deck_path),
        Some(deck_before),
        "the refused edit must not update the stored model or revision"
    );
    assert_eq!(
        drive.get("gbo", &binding_path),
        Some(binding_before),
        "the refused edit must not rewrite the source binding"
    );
    assert_eq!(
        drive.get(BUCKET, &source_path),
        Some(external_source),
        "the external source bytes must not be overwritten"
    );
    let stored: Presentation = serde_json::from_slice(
        &drive.get("gbo", &deck_path).expect("stored deck"),
    )
    .expect("deck JSON");
    let element = stored.slides[0]
        .elements
        .iter()
        .find(|element| element.id == element_id)
        .expect("element");
    assert_ne!(element.x, 321.0, "stored element keeps its pre-conflict geometry");
}

#[tokio::test]
async fn matching_drive_source_still_updates_and_persists_the_element() {
    let drive = MemoryDrive::default();
    let source = b"opened source bytes".to_vec();
    let (deck, source_path, deck_path, element_id) = seed_source_deck(&drive, &source).await;
    let old_revision = presentation_revision(&deck);

    let Json(body) = handle_update_element(
        State(state(drive.clone())),
        SlidesUser::new(OWNER, "Alice"),
        Json(update_payload(&deck.id, &element_id, 245.0)),
    )
    .await
    .expect("a matching source allows the edit");
    assert_eq!(body["success"], true);
    assert_eq!(body["message"], "Element updated");
    let new_revision = body["model_revision"].as_u64().expect("new revision");
    assert!(new_revision > old_revision);

    let stored: Presentation = serde_json::from_slice(
        &drive.get("gbo", &deck_path).expect("stored deck"),
    )
    .expect("deck JSON");
    let element = stored.slides[0]
        .elements
        .iter()
        .find(|element| element.id == element_id)
        .expect("element");
    assert_eq!(element.x, 245.0);
    assert_eq!(presentation_revision(&stored), new_revision);
    assert_eq!(
        drive.get(BUCKET, &source_path),
        Some(source),
        "a non-conflict model update leaves the Drive source untouched"
    );
}

#[tokio::test]
async fn local_deck_without_drive_source_keeps_the_existing_update_behavior() {
    let drive = MemoryDrive::default();
    let deck = crate::storage::create_new_presentation(OWNER);
    let element_id = deck.slides[0].elements[0].id.clone();
    save_presentation_to_drive(&drive, OWNER, &deck)
        .await
        .expect("seed local deck");

    let Json(body) = handle_update_element(
        State(state(drive.clone())),
        SlidesUser::new(OWNER, "Alice"),
        Json(update_payload(&deck.id, &element_id, 199.0)),
    )
    .await
    .expect("local-only deck still updates");
    assert_eq!(body["success"], true);

    let reopened = load_presentation_by_id(&drive, OWNER, &deck.id)
        .await
        .expect("reopen deck");
    let element = reopened.slides[0]
        .elements
        .iter()
        .find(|element| element.id == element_id)
        .expect("element");
    assert_eq!(element.x, 199.0);
    let binding = crate::storage::load_source_binding(&drive, OWNER, &deck.id)
        .await
        .expect("binding read");
    assert!(binding.is_none(), "local deck has no Drive source binding");
}
