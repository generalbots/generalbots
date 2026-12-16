//! #4201 — conditional source writes: stale versions are refused without
//! altering the newer object, and a backend without atomic CAS falls back to a
//! unique safe copy.

use super::*;
use crate::storage::{
    content_digest, write_source_object, ConditionalWriteError, DriveOps,
};
use crate::types::{SourceBinding, SourceVersion, SOURCE_VERSION_CONFLICT};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

const OWNER: &str = "user-1";
const BUCKET: &str = "bot.gbai";

#[derive(Clone, Default)]
struct MemoryDrive {
    objects: Arc<Mutex<HashMap<String, Vec<u8>>>>,
    revoked: Arc<Mutex<Vec<String>>>,
}

impl MemoryDrive {
    fn get(&self, key: &str) -> Vec<u8> {
        let objects = self.objects.lock().expect("objects");
        objects
            .get(&format!("{BUCKET}/{key}"))
            .cloned()
            .unwrap_or_default()
    }

    fn revoked_keys(&self) -> Vec<String> {
        self.revoked.lock().expect("revoked").clone()
    }

    fn revoke(&self, bucket: &str, key: &str) -> Result<(), String> {
        self.revoked
            .lock()
            .map_err(|e| e.to_string())?
            .push(format!("{bucket}/{key}"));
        Ok(())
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

    async fn put_object_if_match(
        &self,
        bucket: &str,
        key: &str,
        body: Vec<u8>,
        _content_type: &str,
        expected: Option<&SourceVersion>,
    ) -> Result<SourceVersion, ConditionalWriteError> {
        let mut objects = self
            .objects
            .lock()
            .map_err(|e| ConditionalWriteError::Failed(e.to_string()))?;
        let full = format!("{bucket}/{key}");
        let current_bytes = objects.get(&full).cloned();
        let current = current_bytes
            .as_deref()
            .map(|bytes| SourceVersion {
                version: None,
                etag: None,
                digest: Some(content_digest(bytes)),
            })
            .unwrap_or_default();
        match expected {
            None if current_bytes.is_some() => {
                return Err(ConditionalWriteError::Conflict { current });
            }
            Some(expected) if current_bytes.is_none() || !expected.matches(&current) => {
                return Err(ConditionalWriteError::Conflict { current });
            }
            _ => {}
        }
        let digest = content_digest(&body);
        objects.insert(full, body);
        Ok(SourceVersion {
            version: None,
            etag: None,
            digest: Some(digest),
        })
    }
}

#[tokio::test]
async fn a_conditional_write_conflict_leaves_the_newer_object_intact() {
    let drive = MemoryDrive::default();
    let key = "users/user-1/deck.pptx";
    drive
        .put_object(BUCKET, key, b"newer external".to_vec(), "application/pptx")
        .await
        .expect("seed newer");
    let expected = SourceVersion {
        version: None,
        etag: None,
        digest: Some(content_digest(b"opened version")),
    };
    let error = write_source_object(
        &drive,
        BUCKET,
        key,
        b"stale patch".to_vec(),
        Some(&expected),
        |_, _| Ok(()),
    )
    .await
    .expect_err("a stale version must be refused");
    match error {
        ConditionalWriteError::Conflict { current } => assert_eq!(
            current.digest.as_deref(),
            Some(content_digest(b"newer external").as_str())
        ),
        other => panic!("expected a version conflict, got {other:?}"),
    }
    assert_eq!(
        drive.get(key),
        b"newer external",
        "the rejected stale write must not alter the newer file"
    );
}

#[tokio::test]
async fn a_stale_save_back_returns_mismatch_fields_and_keeps_the_newer_source() {
    let drive = MemoryDrive::default();
    let source = "users/user-1/deck.pptx";
    drive
        .put_object(BUCKET, source, b"newer external".to_vec(), "application/pptx")
        .await
        .expect("seed newer");
    let mut binding = Some(SourceBinding {
        bucket: BUCKET.to_string(),
        path: source.to_string(),
        digest: Some(content_digest(b"opened version")),
        model_revision: Some(42),
        baseline_revision: Some(10),
        ..SourceBinding::default()
    });
    let error = write_source_back(
        &drive,
        BUCKET,
        source,
        OWNER,
        "deck-1",
        Some(BUCKET),
        true,
        b"stale patch".to_vec(),
        &mut binding,
        |_, _| Ok(()),
    )
    .await
    .expect_err("stale save-back must be refused");
    assert_eq!(error.code, SOURCE_VERSION_CONFLICT);
    let conflict = error.conflict.expect("mismatch conflict details");
    assert_eq!(
        conflict.stored_digest.as_deref(),
        Some(content_digest(b"opened version").as_str())
    );
    assert_eq!(
        conflict.incoming_digest.as_deref(),
        Some(content_digest(b"newer external").as_str())
    );
    assert_eq!(drive.get(source), b"newer external");
}

#[derive(Clone, Default)]
struct UnconditionalDrive {
    objects: Arc<Mutex<HashMap<String, Vec<u8>>>>,
}

impl DriveOps for UnconditionalDrive {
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

#[tokio::test]
async fn a_backend_without_conditional_writes_saves_a_unique_copy() {
    let drive = UnconditionalDrive::default();
    let source = "users/user-1/deck.pptx";
    drive
        .put_object(BUCKET, source, b"opened version".to_vec(), "application/pptx")
        .await
        .expect("seed source");
    let mut binding = Some(SourceBinding {
        bucket: BUCKET.to_string(),
        path: source.to_string(),
        digest: Some(content_digest(b"opened version")),
        ..SourceBinding::default()
    });
    let outcome = write_source_back(
        &drive,
        BUCKET,
        source,
        OWNER,
        "deck-1",
        Some(BUCKET),
        true,
        b"patched".to_vec(),
        &mut binding,
        |_, _| Ok(()),
    )
    .await
    .expect("unique copy fallback");
    assert!(outcome.used_unique_copy);
    assert!(!outcome.in_place);
    assert_ne!(outcome.target.path, source);
    assert!(outcome.target.path.contains(".gbslides-"));
    assert_eq!(
        drive.get_object(BUCKET, source).await.expect("source"),
        b"opened version",
        "the opened file must be left untouched"
    );
    assert_eq!(
        drive
            .get_object(BUCKET, &outcome.target.path)
            .await
            .expect("unique copy"),
        b"patched"
    );
}

#[tokio::test]
async fn a_stale_conflict_or_missing_precondition_does_not_revoke_the_newer_object_links() {
    let drive = MemoryDrive::default();
    let key = "users/user-1/deck.pptx";
    drive
        .put_object(BUCKET, key, b"newer external".to_vec(), "application/pptx")
        .await
        .expect("seed newer");
    let expected = SourceVersion {
        version: None,
        etag: None,
        digest: Some(content_digest(b"opened version")),
    };
    let error = write_source_object(
        &drive,
        BUCKET,
        key,
        b"stale patch".to_vec(),
        Some(&expected),
        |bucket, key| drive.revoke(bucket, key),
    )
    .await
    .expect_err("a stale version must be refused");
    assert!(matches!(error, ConditionalWriteError::Conflict { .. }));
    assert!(
        drive.revoked_keys().is_empty(),
        "a refused write must not strip the sharing of the newer object"
    );
    assert_eq!(drive.get(key), b"newer external");

    let error = write_source_object(
        &drive,
        BUCKET,
        key,
        b"stale patch".to_vec(),
        Some(&SourceVersion::default()),
        |bucket, key| drive.revoke(bucket, key),
    )
    .await
    .expect_err("an unknown precondition must be refused");
    assert_eq!(error, ConditionalWriteError::MissingPrecondition);
    assert!(drive.revoked_keys().is_empty());
}

#[tokio::test]
async fn a_changed_sibling_falls_back_to_a_unique_copy_without_touching_it() {
    let drive = MemoryDrive::default();
    let source = "users/user-1/deck.pptx";
    let sibling = "users/user-1/deck.gbslides.pptx";
    drive
        .put_object(BUCKET, sibling, b"newer sibling".to_vec(), "application/pptx")
        .await
        .expect("seed sibling");
    let mut binding = Some(SourceBinding {
        bucket: BUCKET.to_string(),
        path: source.to_string(),
        sibling_path: Some(sibling.to_string()),
        sibling_digest: Some(content_digest(b"opened sibling")),
        ..SourceBinding::default()
    });
    let outcome = write_source_back(
        &drive,
        BUCKET,
        source,
        OWNER,
        "deck-1",
        Some(BUCKET),
        false,
        b"rebuilt".to_vec(),
        &mut binding,
        |_, _| Ok(()),
    )
    .await
    .expect("changed sibling uses a unique copy");
    assert!(outcome.used_unique_copy);
    assert!(!outcome.in_place);
    assert_ne!(outcome.target.path, sibling);
    assert!(outcome.target.path.contains(".gbslides-"));
    assert_eq!(
        drive.get(sibling),
        b"newer sibling",
        "the existing sibling must not be overwritten"
    );
    assert_eq!(
        drive
            .get_object(BUCKET, &outcome.target.path)
            .await
            .expect("unique copy"),
        b"rebuilt"
    );
    let stored = binding.expect("binding updated");
    assert_eq!(
        stored.sibling_path.as_deref(),
        Some(outcome.target.path.as_str())
    );
    assert_eq!(
        stored.sibling_digest.as_deref(),
        Some(content_digest(b"rebuilt").as_str())
    );
}

#[tokio::test]
async fn save_back_trims_source_coordinates_before_authorising_and_writing() {
    let drive = MemoryDrive::default();
    let source = "users/user-1/deck.pptx";
    drive
        .put_object(BUCKET, source, b"opened".to_vec(), "application/pptx")
        .await
        .expect("seed source");
    let mut binding = Some(SourceBinding {
        bucket: BUCKET.to_string(),
        path: source.to_string(),
        digest: Some(content_digest(b"opened")),
        ..SourceBinding::default()
    });
    let outcome = write_source_back(
        &drive,
        "  bot.gbai  ",
        "  users/user-1/deck.pptx  ",
        OWNER,
        "deck-1",
        Some(BUCKET),
        true,
        b"patched".to_vec(),
        &mut binding,
        |_, _| Ok(()),
    )
    .await
    .expect("trimmed save-back");
    assert_eq!(outcome.target.bucket, BUCKET);
    assert_eq!(outcome.target.path, source);
    assert_eq!(drive.get(source), b"patched");
}
