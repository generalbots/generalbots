//! #3267 — shared doubles for the Docs save-back tests: an in-memory bucket that
//! hands out ETags, and a policy that records revocations so the ordering is
//! observable.

use super::*;
use crate::storage_save_back_error::SaveBackError;
use botlib::traits::{BoxFutureOptionDriveMeta, BoxFutureUnit, BoxFutureVecU8, DriveObjectMetadata};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone)]
pub(super) struct Stored {
    pub(super) bytes: Vec<u8>,
    pub(super) content_type: String,
}

/// In-memory bucket. Keys are `(bucket, object key)`; `events` is shared with
/// the policy so a test can prove the revocation happened before the write.
#[derive(Debug, Default)]
pub(super) struct MemoryStore {
    objects: Mutex<HashMap<(String, String), Stored>>,
    pub(super) events: Arc<Mutex<Vec<String>>>,
}

impl MemoryStore {
    pub(super) fn new() -> Self {
        Self::default()
    }

    pub(super) fn seed(&self, bucket: &str, key: &str, bytes: Vec<u8>, content_type: &str) {
        if let Ok(mut objects) = self.objects.lock() {
            objects.insert(
                (bucket.to_string(), key.to_string()),
                Stored {
                    bytes,
                    content_type: content_type.to_string(),
                },
            );
        }
    }

    pub(super) fn bytes(&self, bucket: &str, key: &str) -> Option<Vec<u8>> {
        let objects = self.objects.lock().ok()?;
        objects
            .get(&(bucket.to_string(), key.to_string()))
            .map(|stored| stored.bytes.clone())
    }

    pub(super) fn keys(&self) -> Vec<String> {
        let Ok(objects) = self.objects.lock() else {
            return Vec::new();
        };
        let mut keys: Vec<String> = objects.keys().map(|(_, key)| key.clone()).collect();
        keys.sort();
        keys
    }

    pub(super) fn log(&self) -> Vec<String> {
        self.events
            .lock()
            .map(|events| events.clone())
            .unwrap_or_default()
    }
}

/// Stable stand-in for an S3 ETag: changes when the bytes change.
pub(super) fn etag(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("\"{hash:016x}\"")
}

impl SaveBackStore for MemoryStore {
    fn read(&self, bucket: &str, key: &str) -> BoxFutureVecU8 {
        let found = self.bytes(bucket, key);
        let missing = format!("missing object: {bucket}/{key}");
        Box::pin(async move { found.ok_or(missing) })
    }

    fn write(&self, bucket: &str, key: &str, bytes: Vec<u8>, content_type: &str) -> BoxFutureUnit {
        if let Ok(mut events) = self.events.lock() {
            events.push(format!("write:{bucket}/{key}"));
        }
        let stored = Stored {
            bytes,
            content_type: content_type.to_string(),
        };
        match self.objects.lock() {
            Ok(mut objects) => {
                objects.insert((bucket.to_string(), key.to_string()), stored);
                Box::pin(async { Ok(()) })
            }
            Err(error) => {
                let message = format!("memory store unavailable: {error}");
                Box::pin(async move { Err(message) })
            }
        }
    }

    fn metadata(&self, bucket: &str, key: &str) -> BoxFutureOptionDriveMeta {
        let found = self.objects.lock().ok().and_then(|objects| {
            objects
                .get(&(bucket.to_string(), key.to_string()))
                .map(|stored| DriveObjectMetadata {
                    size: stored.bytes.len() as u64,
                    content_type: Some(stored.content_type.clone()),
                    last_modified: None,
                    etag: Some(etag(&stored.bytes)),
                })
        });
        Box::pin(async move { Ok(found) })
    }

    fn delete(&self, bucket: &str, key: &str) -> BoxFutureUnit {
        if let Ok(mut objects) = self.objects.lock() {
            objects.remove(&(bucket.to_string(), key.to_string()));
            Box::pin(async { Ok(()) })
        } else {
            Box::pin(async { Err("memory store unavailable".to_string()) })
        }
    }
}

/// Policy double: records revocations on the same log and can deny the write.
pub(super) struct RecordingPolicy {
    read_only: bool,
    revoke_fails: bool,
    pub(super) events: Arc<Mutex<Vec<String>>>,
}

impl RecordingPolicy {
    pub(super) fn new(store: &MemoryStore) -> Self {
        Self {
            read_only: false,
            revoke_fails: false,
            events: Arc::clone(&store.events),
        }
    }

    pub(super) fn read_only(store: &MemoryStore) -> Self {
        Self {
            read_only: true,
            revoke_fails: false,
            events: Arc::clone(&store.events),
        }
    }

    pub(super) fn fail_revoke(store: &MemoryStore) -> Self {
        Self {
            read_only: false,
            revoke_fails: true,
            events: Arc::clone(&store.events),
        }
    }
}

impl SaveBackPolicy for RecordingPolicy {
    fn authorize(&self, bucket: &str, key: &str) -> Result<(), SaveBackError> {
        if self.read_only {
            return Err(SaveBackError::ReadOnly {
                bucket: bucket.to_string(),
                key: key.to_string(),
            });
        }
        Ok(())
    }

    fn revoke(&self, bucket: &str, key: &str) -> Result<(), String> {
        if let Ok(mut events) = self.events.lock() {
            events.push(format!("revoke:{bucket}/{key}"));
        }
        if self.revoke_fails {
            return Err("revoke failed".to_string());
        }
        Ok(())
    }
}

pub(super) const BOT: &str = "alice.gbai";
pub(super) const SOURCE: &str = "users/alice/.gbdrive/report.docx";
pub(super) const USER: &str = "alice";
pub(super) const DOC: &str = "drive-users-alice-.gbdrive-report-docx";

pub(super) fn sample_docx(text: &str) -> Vec<u8> {
    use docx_rs::{Docx, Paragraph, Run};
    let docx = Docx::new().add_paragraph(Paragraph::new().add_run(Run::new().add_text(text)));
    let mut buffer = std::io::Cursor::new(Vec::new());
    if docx.build().pack(&mut buffer).is_err() {
        return Vec::new();
    }
    buffer.into_inner()
}

/// A valid DOCX package whose `word/document.xml` body is `body`.
pub(super) fn docx_with_document(body: &str) -> Result<Vec<u8>, String> {
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><w:body>{body}<w:sectPr/></w:body></w:document>"#
    );
    let seed = docx_rs::Docx::new()
        .add_paragraph(docx_rs::Paragraph::new().add_run(docx_rs::Run::new().add_text("seed")))
        .build();
    let mut cursor = std::io::Cursor::new(Vec::new());
    seed.pack(&mut cursor).map_err(|error| format!("pack seed: {error}"))?;
    crate::package_zip::rewrite_package(
        &cursor.into_inner(),
        &[crate::docx_patch::DOCUMENT_PART],
        |name, _content| match name {
            crate::docx_patch::DOCUMENT_PART => Ok(Some(xml.as_bytes().to_vec())),
            _ => Ok(None),
        },
    )
    .map_err(|error| format!("rewrite package: {error}"))
}

/// A minimal ODF text package: a ZIP whose first, stored entry is the ODF text
/// mimetype. This is what a real `.odt` looks like to the format gate (#3269).
pub(super) fn odt_package() -> Vec<u8> {
    use std::io::Write;
    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let stored = zip::write::FileOptions::<()>::default()
        .compression_method(zip::CompressionMethod::Stored);
    writer
        .start_file("mimetype", stored)
        .expect("start the ODT mimetype entry");
    writer
        .write_all(b"application/vnd.oasis.opendocument.text")
        .expect("write the ODT mimetype");
    let deflated = zip::write::FileOptions::<()>::default()
        .compression_method(zip::CompressionMethod::Deflated);
    writer
        .start_file("content.xml", deflated)
        .expect("start the ODT content part");
    writer
        .write_all(
            b"<office:document-content><office:body><office:text><text:p>odt</text:p></office:text></office:body></office:document-content>",
        )
        .expect("write the ODT content part");
    writer.finish().expect("finish the ODT package").into_inner()
}

/// A bucket holding one DOCX at [`SOURCE`].
pub(super) fn seeded_source(docx: Vec<u8>) -> MemoryStore {
    let store = MemoryStore::new();
    store.seed(BOT, SOURCE, docx, DOCX_CONTENT_TYPE);
    store
}
