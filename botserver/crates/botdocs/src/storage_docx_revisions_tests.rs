use std::collections::HashMap;
use std::sync::Mutex;

use botlib::traits::{BoxFutureUnit, BoxFutureVecU8};

use super::*;
use crate::docx_fidelity::revisions::{
    decide_revision, track_replacement, DecideRevisionRequest, RevisionError,
    TrackReplacementRequest,
};
use crate::storage_docx_source::DocxSourceStore;
use crate::storage_docx_story::{doc_path, meta_path, package_path};
use botooxml::text_revision::{RevisionDecision, RevisionKind};

#[derive(Debug)]
struct MemoryStore {
    objects: Mutex<HashMap<String, Vec<u8>>>,
}

impl MemoryStore {
    fn new() -> Self {
        Self { objects: Mutex::new(HashMap::new()) }
    }
    fn seed(&self, key: &str, bytes: &[u8]) {
        if let Ok(mut map) = self.objects.lock() {
            map.insert(key.to_string(), bytes.to_vec());
        }
    }
    fn snapshot(&self) -> Option<HashMap<String, Vec<u8>>> {
        self.objects.lock().ok().map(|map| map.clone())
    }
}

impl DocxSourceStore for MemoryStore {
    fn read(&self, key: &str) -> BoxFutureVecU8 {
        let found = self.objects.lock().ok().and_then(|map| map.get(key).cloned());
        let missing = format!("missing object: {key}");
        Box::pin(async move { found.ok_or(missing) })
    }
    fn write(&self, key: &str, bytes: Vec<u8>, _content_type: &str) -> BoxFutureUnit {
        if let Ok(mut map) = self.objects.lock() {
            map.insert(key.to_string(), bytes);
        }
        Box::pin(async { Ok(()) })
    }
}

fn package_with_pay_now() -> Result<Vec<u8>, String> {
    let mut buffer = std::io::Cursor::new(Vec::new());
    docx_rs::Docx::new()
        .add_paragraph(docx_rs::Paragraph::new().add_run(
            docx_rs::Run::new().add_text("Pay now").bold(),
        ))
        .build()
        .pack(&mut buffer)
        .map_err(|error| format!("pack fixture: {error}"))?;
    Ok(buffer.into_inner())
}

fn seeded() -> Result<MemoryStore, String> {
    let store = MemoryStore::new();
    store.seed(&doc_path("alice", "doc-1"), b"<p><strong>Pay now</strong></p>");
    store.seed(&meta_path("alice", "doc-1"), br#"{"title":"Revision Doc","version":1}"#);
    store.seed(&package_path("alice", "doc-1"), &package_with_pay_now()?);
    Ok(store)
}

#[tokio::test]
async fn noop_track_and_refused_decision_leave_every_object_byte_identical() -> Result<(), String> {
    let store = seeded()?;
    let before = store.snapshot().ok_or("store snapshot")?;
    let noop = apply_revision_with_store(
        &store,
        "alice",
        "doc-1",
        Some(1),
        |xml| {
            track_replacement(
                xml,
                &TrackReplacementRequest {
                    part: DOCUMENT_PART,
                    paragraph: 0,
                    start: 4,
                    end: 7,
                    replacement: "now",
                    author: "Alice",
                    date: "2026-01-01T00:00:00Z",
                },
            )
        },
    )
    .await
    .map_err(|error| error.code().to_string())?;
    assert!(!noop.changed);
    assert_eq!((noop.previous_version, noop.version), (1, 1));
    assert_eq!(store.snapshot(), Some(before.clone()));

    let refused = apply_revision_with_store(
        &store,
        "alice",
        "doc-1",
        Some(1),
        |xml| {
            decide_revision(
                xml,
                &DecideRevisionRequest {
                    part: DOCUMENT_PART,
                    revision_id: "99",
                    kind: RevisionKind::Insert,
                    decision: RevisionDecision::Accept,
                    selection_start: None,
                    selection_end: None,
                },
            )
        },
    )
    .await;
    assert!(matches!(refused, Err(RevisionSaveError::Revision(RevisionError::RevisionNotFound))));
    assert_eq!(store.snapshot(), Some(before));

    let stale = apply_revision_with_store(
        &store,
        "alice",
        "doc-1",
        Some(0),
        |_| Ok(None),
    )
    .await;
    assert!(matches!(stale, Err(RevisionSaveError::VersionConflict(_))));
    Ok(())
}
