//! #2042/#3264 — shared doubles for the DOCX source tests: an in-memory bucket,
//! package readers and the fixture loader.

use super::*;
use std::collections::HashMap;
use std::io::Read;
use std::sync::Mutex;

#[derive(Debug, Clone)]
pub(super) struct StoredObject {
    pub(super) bytes: Vec<u8>,
    pub(super) content_type: String,
}

/// In-memory stand-in for the Drive bucket. Reading after
/// `remove_from_cache` is what a restart looks like to the save path.
#[derive(Debug, Default)]
pub(super) struct MemoryStore {
    objects: Mutex<HashMap<String, StoredObject>>,
}

impl MemoryStore {
    pub(super) fn stored(&self, key: &str) -> Option<StoredObject> {
        self.objects.lock().ok()?.get(key).cloned()
    }

    pub(super) fn bytes(&self, key: &str) -> Option<Vec<u8>> {
        self.stored(key).map(|object| object.bytes)
    }
}

impl DocxSourceStore for MemoryStore {
    fn read(&self, key: &str) -> BoxFutureVecU8 {
        let found = self.bytes(key);
        let missing = format!("missing object: {key}");
        Box::pin(async move { found.ok_or(missing) })
    }

    fn write(&self, key: &str, bytes: Vec<u8>, content_type: &str) -> BoxFutureUnit {
        let object = StoredObject {
            bytes,
            content_type: content_type.to_string(),
        };
        match self.objects.lock() {
            Ok(mut objects) => {
                objects.insert(key.to_string(), object);
                Box::pin(async { Ok(()) })
            }
            Err(error) => {
                let message = format!("memory store unavailable: {error}");
                Box::pin(async move { Err(message) })
            }
        }
    }
}

pub(super) fn new_doc_id(label: &str) -> String {
    format!("{label}-{}", uuid::Uuid::new_v4())
}

pub(super) fn sample_docx(text: &str) -> Vec<u8> {
    use docx_rs::{Docx, Paragraph, Run};
    let docx = Docx::new().add_paragraph(Paragraph::new().add_run(Run::new().add_text(text)));
    let mut buffer = std::io::Cursor::new(Vec::new());
    docx.build()
        .pack(&mut buffer)
        .expect("pack the sample DOCX");
    buffer.into_inner()
}

pub(super) fn parts(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes.to_vec())).expect("zip");
    let mut out = Vec::new();
    for index in 0..archive.len() {
        let mut file = archive.by_index(index).expect("zip entry");
        let name = file.name().map(|name| name.to_string()).unwrap_or_else(|_| String::new());
        let mut content = Vec::new();
        file.read_to_end(&mut content).expect("read zip entry");
        out.push((name, content));
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

pub(super) fn document_xml(bytes: &[u8]) -> String {
    parts(bytes)
        .into_iter()
        .find(|(name, _)| name == "word/document.xml")
        .map(|(_, content)| String::from_utf8_lossy(&content).to_string())
        .unwrap_or_else(String::new)
}

pub(super) fn is_docx(bytes: &[u8]) -> bool {
    zip::ZipArchive::new(std::io::Cursor::new(bytes.to_vec())).is_ok()
}

pub(super) fn resume_fixture() -> Option<Vec<u8>> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../bottest/tests/fixtures/office-fidelity/Alex_Rivera_Resume_Futuristic.docx");
    std::fs::read(path).ok()
}

pub(super) fn paragraph_fragments(xml: &str) -> Vec<String> {
    crate::docx_patch::scan_paragraphs(xml)
        .iter()
        .map(|span| xml[span.start..span.end].to_string())
        .collect()
}
