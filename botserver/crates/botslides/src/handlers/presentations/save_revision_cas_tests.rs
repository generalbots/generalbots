//! #3716 — the deck JSON save is a conditional write against the exact storage
//! validator read before the edit. A second replica saving from the same
//! version is refused with `409 stale_revision` and the newer deck is kept.

use super::*;
use crate::auth::SlidesUser;
use crate::storage::{
    content_digest, create_new_presentation, get_user_presentations_path,
    save_presentation_to_drive_conditional, ConditionalWriteError, DeckSaveError, DriveOps,
    StoredObject,
};
use crate::types::{Presentation, SourceVersion};
use crate::SlidesState;
use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

#[derive(Clone, Default)]
struct ConditionalMemoryDrive {
    objects: Arc<Mutex<HashMap<String, Vec<u8>>>>,
    /// Simulates a concurrent replica that commits before our conditional PUT.
    inject_before_put: Arc<Mutex<Option<Vec<u8>>>>,
    /// Records whether each conditional PUT carried an existing-object ETag.
    preconditions: Arc<Mutex<Vec<bool>>>,
}

impl ConditionalMemoryDrive {
    fn key(bucket: &str, key: &str) -> String {
        format!("{bucket}/{key}")
    }

    fn seed(&self, bucket: &str, key: &str, bytes: Vec<u8>) {
        if let Ok(mut objects) = self.objects.lock() {
            objects.insert(Self::key(bucket, key), bytes);
        }
    }

    fn inject_conflict_with(&self, bytes: Vec<u8>) {
        if let Ok(mut inject) = self.inject_before_put.lock() {
            *inject = Some(bytes);
        }
    }

    fn stored(&self, bucket: &str, key: &str) -> Option<Vec<u8>> {
        self.objects
            .lock()
            .ok()
            .and_then(|objects| objects.get(&Self::key(bucket, key)).cloned())
    }

    fn precondition_flags(&self) -> Vec<bool> {
        self.preconditions
            .lock()
            .map(|flags| flags.clone())
            .unwrap_or_default()
    }

    fn version_of(bytes: &[u8]) -> SourceVersion {
        let digest = content_digest(bytes);
        SourceVersion {
            version: None,
            etag: Some(format!("\"{digest}\"")),
            digest: Some(digest),
        }
    }
}

impl DriveOps for ConditionalMemoryDrive {
    async fn put_object(
        &self,
        bucket: &str,
        key: &str,
        body: Vec<u8>,
        _content_type: &str,
    ) -> Result<(), String> {
        let mut objects = self.objects.lock().map_err(|e| e.to_string())?;
        objects.insert(Self::key(bucket, key), body);
        Ok(())
    }

    async fn get_object(&self, bucket: &str, key: &str) -> Result<Vec<u8>, String> {
        self.stored(bucket, key)
            .ok_or_else(|| "404 Not Found".to_string())
    }

    async fn get_object_versioned(
        &self,
        bucket: &str,
        key: &str,
    ) -> Result<StoredObject, String> {
        let bytes = self
            .stored(bucket, key)
            .ok_or_else(|| "versioned_storage_http_404".to_string())?;
        let version = Self::version_of(&bytes);
        Ok(StoredObject { bytes, version })
    }

    async fn put_object_if_match(
        &self,
        bucket: &str,
        key: &str,
        body: Vec<u8>,
        _content_type: &str,
        expected: Option<&SourceVersion>,
    ) -> Result<SourceVersion, ConditionalWriteError> {
        if let Ok(mut flags) = self.preconditions.lock() {
            flags.push(expected.is_some());
        }
        let full = Self::key(bucket, key);
        let mut objects = self
            .objects
            .lock()
            .map_err(|e| ConditionalWriteError::Failed(e.to_string()))?;
        if let Ok(mut inject) = self.inject_before_put.lock() {
            if let Some(bytes) = inject.take() {
                objects.insert(full.clone(), bytes);
            }
        }
        let current = objects.get(&full).map(|bytes| Self::version_of(bytes));
        match expected {
            None if current.is_some() => {
                return Err(ConditionalWriteError::Conflict {
                    current: current.unwrap_or_default(),
                });
            }
            Some(expected)
                if current
                    .as_ref()
                    .is_none_or(|current| !expected.matches(current)) =>
            {
                return Err(ConditionalWriteError::Conflict {
                    current: current.unwrap_or_default(),
                });
            }
            _ => {}
        }
        let version = Self::version_of(&body);
        objects.insert(full, body);
        Ok(version)
    }

    async fn list_objects(&self, _bucket: &str, _prefix: &str) -> Result<Vec<String>, String> {
        Ok(Vec::new())
    }

    async fn delete_object(&self, _bucket: &str, _key: &str) -> Result<(), String> {
        Ok(())
    }
}

fn state(drive: ConditionalMemoryDrive) -> Arc<SlidesState<ConditionalMemoryDrive>> {
    let manager =
        diesel::r2d2::ConnectionManager::<diesel::PgConnection>::new("postgres://localhost/unused");
    let conn = diesel::r2d2::Pool::builder()
        .max_size(1)
        .build_unchecked(manager);
    Arc::new(SlidesState {
        drive: Some(drive),
        conn: Arc::new(conn),
        bucket_name: "gbo".to_string(),
        get_default_bot: Arc::new(|_conn: &mut diesel::PgConnection| {
            (uuid::Uuid::nil(), "test-bot".to_string())
        }),
        revoke_links: None,
    })
}

fn save_request(id: &str, name: &str, revision: Option<u64>) -> SavePresentationRequest {
    SavePresentationRequest {
        id: Some(id.to_string()),
        name: Some(name.to_string()),
        slides: None,
        theme: None,
        revision,
        new_blank: None,
        diagram_updates: None,
        sections: None,
    }
}

fn deck_key(deck: &Presentation) -> String {
    format!(
        "{}/{}.json",
        get_user_presentations_path("user-a"),
        deck.id
    )
}

#[tokio::test]
async fn a_conditional_deck_write_refuses_a_version_that_moved() {
    let drive = ConditionalMemoryDrive::default();
    let mut deck = create_new_presentation("user-a");
    deck.name = "Opened".to_string();
    let opened = serde_json::to_vec(&deck).expect("serialize opened deck");
    let key = deck_key(&deck);
    drive.seed("gbo", &key, opened.clone());
    let opened_version = ConditionalMemoryDrive::version_of(&opened);
    let newer = b"{\"newer\":true}".to_vec();
    drive.seed("gbo", &key, newer.clone());

    let error = save_presentation_to_drive_conditional(
        &drive,
        "user-a",
        &deck,
        Some(&opened_version),
    )
    .await
    .expect_err("a stale validator must refuse the write");
    assert!(matches!(error, DeckSaveError::Conflict { .. }));
    assert_eq!(drive.stored("gbo", &key).as_deref(), Some(newer.as_slice()));
}

#[tokio::test]
async fn a_second_replica_deck_save_is_refused_with_stale_revision() {
    let drive = ConditionalMemoryDrive::default();
    let mut deck = create_new_presentation("user-a");
    deck.name = "Opened".to_string();
    let key = deck_key(&deck);
    drive.seed(
        "gbo",
        &key,
        serde_json::to_vec(&deck).expect("serialize opened deck"),
    );

    // The other replica commits a newer deck after this save read its version,
    // so the storage conditional write must report a conflict.
    let mut newer = deck.clone();
    newer.name = "Newer replica".to_string();
    newer.updated_at = deck.updated_at + chrono::Duration::seconds(5);
    let newer_bytes = serde_json::to_vec(&newer).expect("serialize newer deck");
    let newer_revision = crate::types::presentation_revision(&newer);
    drive.inject_conflict_with(newer_bytes.clone());

    let result = handle_save_presentation(
        State(state(drive.clone())),
        SlidesUser::new("user-a", "Alice"),
        Json(save_request(&deck.id, "Stale edit", Some(crate::types::presentation_revision(&deck)))),
    )
    .await;

    let (status, Json(body)) = match result {
        Ok(_) => panic!("a concurrent deck save must not overwrite the newer deck"),
        Err(error) => error,
    };
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], "stale_revision");
    assert_eq!(body["current_revision"].as_u64(), Some(newer_revision));
    assert_eq!(
        drive.stored("gbo", &key).as_deref(),
        Some(newer_bytes.as_slice()),
        "the newer deck must stay byte for byte"
    );
    assert_eq!(
        drive.precondition_flags(),
        vec![true],
        "an existing deck save must carry the loaded validator"
    );
}

#[tokio::test]
async fn a_new_deck_save_uses_a_create_only_precondition() {
    let drive = ConditionalMemoryDrive::default();
    let Json(body) = handle_save_presentation(
        State(state(drive.clone())),
        SlidesUser::new("user-a", "Alice"),
        Json(SavePresentationRequest {
            id: Some("fresh-deck".to_string()),
            name: Some("Fresh".to_string()),
            slides: None,
            theme: None,
            revision: None,
            new_blank: Some(true),
            diagram_updates: None,
            sections: None,
        }),
    )
    .await
    .expect("a new deck saves");
    assert!(body.success);
    assert_eq!(
        drive.precondition_flags(),
        vec![false],
        "a missing deck must be created with If-None-Match, not overwritten"
    );
    let stored = drive
        .stored("gbo", "users/user-a/presentations/fresh-deck.json")
        .expect("the new deck JSON exists");
    let stored: Presentation = serde_json::from_slice(&stored).expect("stored deck JSON");
    assert_eq!(stored.name, "Fresh");
}
