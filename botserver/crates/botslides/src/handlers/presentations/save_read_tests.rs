//! #3734 — the failure paths of a rename read: timeout, malformed JSON and a
//! failed metadata write. Every one must keep the edited deck (and its kept
//! package) byte for byte, answer a retryable error, never create a deck for a
//! missing id, and recover the edited title on retry.
//!
//! Self-contained fixture so this module never depends on a sibling test file
//! (and both test files stay inside the size limit).

use super::save::RenamePresentationRequest;
use super::*;
use crate::auth::SlidesUser;
use crate::storage::{
    create_new_presentation, get_presentation_pptx_path, get_user_presentations_path,
    save_presentation_to_drive, DriveOps,
};
use crate::types::Presentation;
use crate::SlidesState;
use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

#[derive(Clone, Default)]
struct MemoryDrive {
    objects: Arc<Mutex<HashMap<String, Vec<u8>>>>,
    reads: Arc<Mutex<usize>>,
    fail_reads_after: Arc<Mutex<Option<usize>>>,
    read_failure: Arc<Mutex<Option<String>>>,
    writes: Arc<Mutex<usize>>,
    fail_writes_after: Arc<Mutex<Option<usize>>>,
}

impl MemoryDrive {
    fn fail_reads_after(&self, successful_reads: usize) {
        self.fail_reads_after_with(successful_reads, "connection reset by peer");
    }

    fn fail_reads_after_with(&self, successful_reads: usize, message: &str) {
        if let Ok(mut limit) = self.fail_reads_after.lock() {
            *limit = Some(successful_reads);
        }
        if let Ok(mut failure) = self.read_failure.lock() {
            *failure = Some(message.to_string());
        }
    }

    fn allow_reads(&self) {
        if let Ok(mut limit) = self.fail_reads_after.lock() {
            *limit = None;
        }
    }

    fn fail_writes_after(&self, successful_writes: usize) {
        if let Ok(mut limit) = self.fail_writes_after.lock() {
            *limit = Some(successful_writes);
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
        let write = {
            let mut writes = self.writes.lock().map_err(|e| e.to_string())?;
            *writes += 1;
            *writes
        };
        let fail_after = match self.fail_writes_after.lock() {
            Ok(limit) => *limit,
            Err(error) => return Err(error.to_string()),
        };
        if fail_after.is_some_and(|limit| write > limit) {
            return Err("quota exceeded".to_string());
        }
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
            let message = match self.read_failure.lock() {
                Ok(failure) => failure
                    .clone()
                    .unwrap_or_else(|| "connection reset by peer".to_string()),
                Err(error) => return Err(error.to_string()),
            };
            return Err(message);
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
    let manager =
        diesel::r2d2::ConnectionManager::<diesel::PgConnection>::new("postgres://localhost/unused");
    let conn = diesel::r2d2::Pool::builder()
        .max_size(1)
        // A failed scope probe falls back to a DB lookup; never wait the
        // default 30 s on the unavailable test database.
        .connection_timeout(std::time::Duration::from_millis(100))
        .build_unchecked(manager);
    Arc::new(SlidesState {
        drive: Some(drive),
        conn: Arc::new(conn),
        bucket_name: "test-bucket".to_string(),
        get_default_bot: Arc::new(|_conn: &mut diesel::PgConnection| {
            (uuid::Uuid::nil(), "test-bot".to_string())
        }),
    })
}

#[tokio::test]
async fn a_timed_out_read_during_rename_keeps_the_deck_and_package() {
    let drive = MemoryDrive::default();
    let mut deck = create_new_presentation("user-a");
    deck.name = "Edited deck".to_string();
    save_presentation_to_drive(&drive, "user-a", &deck)
        .await
        .expect("seed edited deck");
    let package = b"original-package-bytes".to_vec();
    let package_key = format!(
        "gbo/{}",
        get_presentation_pptx_path("user-a", &deck.id)
    );
    drive
        .put_object(
            "gbo",
            &get_presentation_pptx_path("user-a", &deck.id),
            package.clone(),
            "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        )
        .await
        .expect("seed package");
    let key = format!(
        "gbo/{}/{}.json",
        crate::storage::get_user_presentations_path("user-a"),
        deck.id
    );
    let before = drive.get(&key).expect("seeded deck bytes");

    // Read #1 is the scope probe (still succeeds); read #2 is the save load.
    drive.fail_reads_after_with(1, "request timed out after 30s");

    let result = handle_rename_presentation(
        State(state(drive.clone())),
        SlidesUser::new("user-a", "Alice"),
        Json(RenamePresentationRequest {
            presentation_id: deck.id.clone(),
            title: "Renamed deck".to_string(),
        }),
    )
    .await;

    let (status, Json(body)) = result.err().expect("a timed-out read must not answer success");
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["code"], "deck_read_failed");
    assert_eq!(body["retryable"], true);

    assert_eq!(
        drive.get(&key).expect("stored deck must still exist"),
        before,
        "the edited deck must not be replaced"
    );
    assert_eq!(
        drive.get(&package_key).expect("stored package must still exist"),
        package,
        "the preserved PPTX must not be overwritten or deleted"
    );
}

#[tokio::test]
async fn a_malformed_stored_deck_during_rename_is_not_replaced() {
    let drive = MemoryDrive::default();
    let deck_id = "malformed-deck";
    let path = format!(
        "{}/{deck_id}.json",
        crate::storage::get_user_presentations_path("user-a")
    );
    let key = format!("gbo/{path}");
    let broken = b"{ this is not a presentation".to_vec();
    drive
        .put_object("gbo", &path, broken.clone(), "application/json")
        .await
        .expect("seed malformed deck");

    let result = handle_rename_presentation(
        State(state(drive.clone())),
        SlidesUser::new("user-a", "Alice"),
        Json(RenamePresentationRequest {
            presentation_id: deck_id.to_string(),
            title: "Renamed deck".to_string(),
        }),
    )
    .await;

    let (status, Json(body)) = result.err().expect("a parse failure must not answer success");
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["code"], "deck_read_failed");
    assert_eq!(body["retryable"], true);
    assert_eq!(
        drive.get(&key).expect("the malformed deck must still exist"),
        broken,
        "a parse failure must not be rewritten as a blank deck"
    );
}

#[tokio::test]
async fn a_failed_metadata_write_during_rename_keeps_the_deck_and_package() {
    let drive = MemoryDrive::default();
    let mut deck = create_new_presentation("user-a");
    deck.name = "Edited deck".to_string();
    save_presentation_to_drive(&drive, "user-a", &deck)
        .await
        .expect("seed edited deck");
    let package = b"original-package-bytes".to_vec();
    let package_key = format!(
        "gbo/{}",
        get_presentation_pptx_path("user-a", &deck.id)
    );
    drive
        .put_object(
            "gbo",
            &get_presentation_pptx_path("user-a", &deck.id),
            package.clone(),
            "application/octet-stream",
        )
        .await
        .expect("seed package");
    let key = format!(
        "gbo/{}/{}.json",
        crate::storage::get_user_presentations_path("user-a"),
        deck.id
    );
    let before = drive.get(&key).expect("seeded deck bytes");

    drive.fail_writes_after(0);

    let result = handle_rename_presentation(
        State(state(drive.clone())),
        SlidesUser::new("user-a", "Alice"),
        Json(RenamePresentationRequest {
            presentation_id: deck.id.clone(),
            title: "Renamed deck".to_string(),
        }),
    )
    .await;

    let (status, _body) = result.err().expect("a failed metadata write must not answer success");
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(
        drive.get(&key).expect("stored deck must still exist"),
        before,
        "a failed write must leave the edited deck byte-for-byte"
    );
    assert_eq!(
        drive.get(&package_key).expect("stored package must still exist"),
        package,
        "a failed metadata write must not touch the package"
    );
}

#[tokio::test]
async fn a_rename_of_a_missing_deck_never_creates_one() {
    let drive = MemoryDrive::default();
    let deck_id = "missing-deck";
    let key = format!(
        "gbo/{}/{deck_id}.json",
        crate::storage::get_user_presentations_path("user-a")
    );

    let result = handle_rename_presentation(
        State(state(drive.clone())),
        SlidesUser::new("user-a", "Alice"),
        Json(RenamePresentationRequest {
            presentation_id: deck_id.to_string(),
            title: "Renamed deck".to_string(),
        }),
    )
    .await;

    let (status, Json(body)) = result.err().expect("a rename cannot create a deck");
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["error"], "Presentation not found");
    assert!(
        drive.get(&key).is_none(),
        "a missing deck must not be resurrected under the same id"
    );
}

#[tokio::test]
async fn a_retry_after_a_failed_read_renames_the_kept_deck() {
    let drive = MemoryDrive::default();
    let mut deck = create_new_presentation("user-a");
    deck.name = "Edited deck".to_string();
    deck.slides[0].notes = Some("kept".to_string());
    save_presentation_to_drive(&drive, "user-a", &deck)
        .await
        .expect("seed edited deck");

    drive.fail_reads_after(1);
    let first = handle_rename_presentation(
        State(state(drive.clone())),
        SlidesUser::new("user-a", "Alice"),
        Json(RenamePresentationRequest {
            presentation_id: deck.id.clone(),
            title: "Renamed deck".to_string(),
        }),
    )
    .await;
    assert!(first.is_err(), "the first attempt must fail retryably");

    drive.allow_reads();
    let Json(body) = handle_rename_presentation(
        State(state(drive.clone())),
        SlidesUser::new("user-a", "Alice"),
        Json(RenamePresentationRequest {
            presentation_id: deck.id.clone(),
            title: "Renamed deck".to_string(),
        }),
    )
    .await
    .expect("the retry succeeds once the read recovers");
    assert!(body.success);

    let key = format!(
        "gbo/{}/{}.json",
        crate::storage::get_user_presentations_path("user-a"),
        deck.id
    );
    let stored: Presentation =
        serde_json::from_slice(&drive.get(&key).expect("stored deck")).expect("stored deck JSON");
    assert_eq!(stored.name, "Renamed deck");
    assert_eq!(stored.slides.len(), deck.slides.len());
    assert_eq!(stored.slides[0].notes.as_deref(), Some("kept"));
}
