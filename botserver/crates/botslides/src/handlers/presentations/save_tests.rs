//! #3734 — a read failure during rename must never replace the edited deck.
//!
//! The save path used `.ok().unwrap_or_else(blank_deck)`: a transient Drive
//! read/parse failure became a fresh one-slide deck, and the rename then wrote
//! that blank deck over the stored JSON. This test seeds an edited deck, makes
//! the handler's own load fail (the scope probe before it still succeeds, as in
//! the real request) and asserts a retryable 503 with the stored deck untouched.

use super::*;
use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use crate::auth::SlidesUser;
use crate::storage::{create_new_presentation, save_presentation_to_drive, DriveOps};
use crate::types::Presentation;
use crate::SlidesState;

#[derive(Clone, Default)]
struct MemoryDrive {
    objects: Arc<Mutex<HashMap<String, Vec<u8>>>>,
    reads: Arc<Mutex<usize>>,
    /// Reads after this many successes fail with a transient error.
    fail_reads_after: Arc<Mutex<Option<usize>>>,
}

impl MemoryDrive {
    fn fail_reads_after(&self, successful_reads: usize) {
        if let Ok(mut limit) = self.fail_reads_after.lock() {
            *limit = Some(successful_reads);
        }
    }

    fn get(&self, key: &str) -> Option<Vec<u8>> {
        let objects = self.objects.lock().ok()?;
        objects.get(key).cloned()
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
        let mut objects = self.objects.lock().map_err(|e| e.to_string())?;
        objects.insert(format!("{bucket}/{key}"), body);
        Ok(())
    }

    async fn get_object(&self, bucket: &str, key: &str) -> Result<Vec<u8>, String> {
        let read = {
            let mut reads = self.reads.lock().map_err(|e| e.to_string())?;
            *reads += 1;
            *reads
        };
        let fail_after = match self.fail_reads_after.lock() {
            Ok(limit) => *limit,
            Err(error) => return Err(error.to_string()),
        };
        if fail_after.is_some_and(|limit| read > limit) {
            return Err("connection reset by peer".to_string());
        }
        let objects = self.objects.lock().map_err(|e| e.to_string())?;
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
    state_with_drive(Some(drive))
}

fn state_without_drive() -> Arc<SlidesState<MemoryDrive>> {
    state_with_drive(None)
}

fn state_with_drive(drive: Option<MemoryDrive>) -> Arc<SlidesState<MemoryDrive>> {
    let manager =
        diesel::r2d2::ConnectionManager::<diesel::PgConnection>::new("postgres://localhost/unused");
    let conn = diesel::r2d2::Pool::builder()
        .max_size(1)
        .build_unchecked(manager);
    Arc::new(SlidesState {
        drive,
        conn: Arc::new(conn),
        bucket_name: "test-bucket".to_string(),
        get_default_bot: Arc::new(|_conn: &mut diesel::PgConnection| {
            (uuid::Uuid::nil(), "test-bot".to_string())
        }),
        revoke_links: None,
    })
}

#[tokio::test]
async fn a_read_failure_during_rename_keeps_the_edited_deck() {
    let drive = MemoryDrive::default();
    let mut deck = create_new_presentation("user-a");
    deck.name = "Edited deck".to_string();
    deck.slides[0].notes = Some("kept".to_string());
    save_presentation_to_drive(&drive, "user-a", &deck)
        .await
        .expect("seed edited deck");
    let key = format!(
        "gbo/{}/{}.json",
        crate::storage::get_user_presentations_path("user-a"),
        deck.id
    );
    let before = drive.get(&key).expect("seeded deck bytes");

    // The scope probe that runs before the save read still succeeds; the save's
    // own read fails — the window in which the old code fabricated a blank deck.
    drive.fail_reads_after(1);

    let result = handle_rename_presentation(
        State(state(drive.clone())),
        SlidesUser::new("user-a", "Alice"),
        Json(RenamePresentationRequest {
            presentation_id: deck.id.clone(),
            title: "Renamed deck".to_string(),
        }),
    )
    .await;

    let (status, Json(body)) = match result {
        Ok(_) => panic!("a failed read must not answer success"),
        Err(error) => error,
    };
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["code"], "deck_read_failed");
    assert_eq!(body["retryable"], true);

    let after = drive.get(&key).expect("stored deck must still exist");
    assert_eq!(after, before, "the edited deck must not be replaced");
    let stored: Presentation = serde_json::from_slice(&after).expect("stored deck JSON");
    assert_eq!(stored.name, "Edited deck");
    assert_eq!(stored.slides.len(), deck.slides.len());
    assert_eq!(stored.slides[0].notes.as_deref(), Some("kept"));
}

#[tokio::test]
async fn a_save_without_drive_is_refused_instead_of_acknowledged() {
    let result = handle_save_presentation(
        State(state_without_drive()),
        SlidesUser::new("user-a", "Alice"),
        Json(SavePresentationRequest {
            id: Some("local-deck".to_string()),
            name: Some("Renamed deck".to_string()),
            slides: None,
            theme: None,
            revision: None,
            new_blank: None,
            diagram_updates: None,
            sections: None,
        }),
    )
    .await;

    let (status, Json(body)) = match result {
        Ok(_) => panic!("a save without storage must not answer success"),
        Err(error) => error,
    };
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["code"], "slides_save_unavailable");
    assert_eq!(body["retryable"], true);
}

#[tokio::test]
async fn a_new_deck_save_reports_the_json_object_it_created() {
    let drive = MemoryDrive::default();
    let result = handle_save_presentation(
        State(state(drive.clone())),
        SlidesUser::new("user-a", "Alice"),
        Json(SavePresentationRequest {
            id: Some("new-deck".to_string()),
            name: Some("Quarterly Review".to_string()),
            slides: None,
            theme: None,
            revision: None,
            new_blank: Some(true),
            diagram_updates: None,
            sections: None,
        }),
    )
    .await;

    let Json(body) = result.expect("a deck saved to Drive answers success");
    assert_eq!(body.success, true);
    assert_eq!(body.fidelity.as_deref(), Some("model_only"));
    let target = body.target.expect("the success receipt must name the object");
    assert_eq!(target.bucket, "gbo");
    assert_eq!(
        target.path,
        "users/user-a/presentations/new-deck.json",
        "the receipt names the deck's durable identity (#4140)"
    );
    assert!(target.in_place);
    let stored = drive
        .get(&format!("gbo/{}", target.path))
        .expect("the deck JSON is on Drive at the reported path");
    let stored: Presentation = serde_json::from_slice(&stored).expect("stored deck JSON");
    assert_eq!(stored.name, "Quarterly Review");
    assert_eq!(stored.id, "new-deck");
}

#[tokio::test]
async fn a_stale_model_revision_save_is_refused_without_overwriting() {
    let drive = MemoryDrive::default();
    let mut deck = create_new_presentation("user-a");
    deck.name = "Original".to_string();
    save_presentation_to_drive(&drive, "user-a", &deck)
        .await
        .expect("seed deck");
    let key = format!(
        "gbo/{}/{}.json",
        crate::storage::get_user_presentations_path("user-a"),
        deck.id
    );
    let before = drive.get(&key).expect("seeded deck bytes");
    let current_revision = deck.updated_at.timestamp_millis().max(0) as u64;
    let result = handle_save_presentation(
        State(state(drive.clone())),
        SlidesUser::new("user-a", "Alice"),
        Json(SavePresentationRequest {
            id: Some(deck.id.clone()),
            name: Some("Stale edit".to_string()),
            slides: None,
            theme: None,
            revision: Some(current_revision.saturating_sub(1)),
            new_blank: None,
            diagram_updates: None,
            sections: None,
        }),
    )
    .await;
    let (status, Json(body)) = match result {
        Ok(_) => panic!("a stale revision must not save"),
        Err(error) => error,
    };
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], "stale_revision");
    assert_eq!(
        body["revision"].as_u64(),
        Some(current_revision.saturating_sub(1))
    );
    assert_eq!(body["current_revision"].as_u64(), Some(current_revision));
    assert_eq!(body["retryable"], false);
    assert_eq!(
        drive.get(&key),
        Some(before),
        "a stale save must not touch the stored deck"
    );
}

#[tokio::test]
async fn a_matching_revision_save_is_applied_and_publishes_the_new_revision() {
    let drive = MemoryDrive::default();
    let mut deck = create_new_presentation("user-a");
    deck.name = "Original".to_string();
    save_presentation_to_drive(&drive, "user-a", &deck)
        .await
        .expect("seed deck");
    let key = format!(
        "gbo/{}/{}.json",
        crate::storage::get_user_presentations_path("user-a"),
        deck.id
    );
    let current_revision = deck.updated_at.timestamp_millis().max(0) as u64;
    let Json(body) = handle_save_presentation(
        State(state(drive.clone())),
        SlidesUser::new("user-a", "Alice"),
        Json(SavePresentationRequest {
            id: Some(deck.id.clone()),
            name: Some("Updated".to_string()),
            slides: None,
            theme: None,
            revision: Some(current_revision),
            new_blank: None,
            diagram_updates: None,
            sections: None,
        }),
    )
    .await
    .expect("a save built on the current revision succeeds");
    assert!(body.success);
    let new_revision = body.model_revision.expect("new revision");
    assert!(new_revision > current_revision);
    let stored: Presentation =
        serde_json::from_slice(&drive.get(&key).expect("stored deck")).expect("deck JSON");
    assert_eq!(stored.name, "Updated");
    assert_eq!(crate::types::presentation_revision(&stored), new_revision);
}

#[tokio::test]
async fn an_ordinary_save_keeps_non_contiguous_sections_byte_for_byte() {
    let drive = MemoryDrive::default();
    let mut deck = create_new_presentation("user-a");
    let theme = deck.theme.clone();
    deck.slides = ["s10", "s2", "s1", "s3"]
        .iter()
        .map(|id| {
            let mut slide = crate::utils::create_blank_slide(&theme);
            slide.id = (*id).to_string();
            slide
        })
        .collect();
    deck.sections = vec![
        crate::types::PresentationSection {
            id: "{11111111-1111-1111-1111-111111111111}".to_string(),
            name: "Board".to_string(),
            start: 0,
            start_key: Some("s10".to_string()),
            slide_ids: vec!["s10".to_string(), "s2".to_string(), "s3".to_string()],
        },
        crate::types::PresentationSection {
            id: "{22222222-2222-2222-2222-222222222222}".to_string(),
            name: "Appendix".to_string(),
            start: 2,
            start_key: Some("s1".to_string()),
            slide_ids: vec!["s1".to_string()],
        },
    ];
    let expected_sections = deck.sections.clone();
    save_presentation_to_drive(&drive, "user-a", &deck)
        .await
        .expect("seed deck");
    let key = format!(
        "gbo/{}/{}.json",
        crate::storage::get_user_presentations_path("user-a"),
        deck.id
    );

    let Json(body) = handle_save_presentation(
        State(state(drive.clone())),
        SlidesUser::new("user-a", "Alice"),
        Json(SavePresentationRequest {
            id: Some(deck.id.clone()),
            name: Some("Renamed".to_string()),
            slides: None,
            theme: None,
            revision: None,
            new_blank: None,
            diagram_updates: None,
            sections: None,
        }),
    )
    .await
    .expect("ordinary save succeeds");
    assert!(body.success);
    let stored: Presentation =
        serde_json::from_slice(&drive.get(&key).expect("stored deck")).expect("deck JSON");
    assert_eq!(
        stored.sections, expected_sections,
        "an ordinary save must not move slides between non-contiguous sections"
    );
}
