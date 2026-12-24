//! Shared in-memory source store and real DOCX fixtures for the story save
//! service tests (#4681/#4792).

use std::collections::{BTreeMap, HashMap};
use std::io::{Cursor, Read};
use std::sync::Mutex;

use super::{doc_path, fingerprint_path, meta_path, package_path};
use crate::storage_docx_source::{content_fingerprint, DocxSourceStore};
use botlib::traits::{BoxFutureUnit, BoxFutureVecU8};

const W14_NS: &str = "http://schemas.microsoft.com/office/word/2010/wordml";

#[derive(Debug, Default)]
pub(crate) struct MemoryStore {
    objects: Mutex<HashMap<String, Vec<u8>>>,
    writes: Mutex<Vec<String>>,
}

impl MemoryStore {
    pub(crate) fn seed(&self, key: &str, bytes: Vec<u8>) {
        if let Ok(mut objects) = self.objects.lock() {
            objects.insert(key.to_string(), bytes);
        }
    }

    pub(crate) fn bytes(&self, key: &str) -> Option<Vec<u8>> {
        self.objects.lock().ok()?.get(key).cloned()
    }

    pub(crate) fn snapshot(&self) -> HashMap<String, Vec<u8>> {
        self.objects
            .lock()
            .map(|objects| objects.clone())
            .unwrap_or_default()
    }

    pub(crate) fn write_count(&self) -> usize {
        self.writes.lock().map(|writes| writes.len()).unwrap_or(0)
    }
}

impl DocxSourceStore for MemoryStore {
    fn read(&self, key: &str) -> BoxFutureVecU8 {
        let found = self.bytes(key);
        let missing = format!("missing object: {key}");
        Box::pin(async move { found.ok_or(missing) })
    }

    fn write(&self, key: &str, bytes: Vec<u8>, _content_type: &str) -> BoxFutureUnit {
        if let Ok(mut objects) = self.objects.lock() {
            objects.insert(key.to_string(), bytes);
        }
        if let Ok(mut writes) = self.writes.lock() {
            writes.push(key.to_string());
        }
        Box::pin(async { Ok(()) })
    }
}

pub(crate) fn zip_parts(bytes: &[u8]) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes.to_vec()))
        .map_err(|error| format!("open zip: {error}"))?;
    let mut parts = BTreeMap::new();
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|error| format!("zip entry {index}: {error}"))?;
        let name = entry
            .name()
            .map_err(|error| format!("zip entry {index} name: {error}"))?
            .to_string();
        let mut content = Vec::new();
        entry
            .read_to_end(&mut content)
            .map_err(|error| format!("read {name}: {error}"))?;
        parts.insert(name, content);
    }
    Ok(parts)
}

pub(crate) fn story_package_with_body(body: &str) -> Result<Vec<u8>, String> {
    use docx_rs::{Docx, Paragraph, Run};
    let seed = Docx::new()
        .add_paragraph(Paragraph::new().add_run(Run::new().add_text("seed")))
        .build();
    let mut cursor = Cursor::new(Vec::new());
    seed.pack(&mut cursor)
        .map_err(|error| format!("pack seed: {error}"))?;
    let seed_bytes = cursor.into_inner();
    let seed_doc = botcore::office_zip::read_part_text(&seed_bytes, "word/document.xml")?
        .ok_or_else(|| "seed document part missing".to_string())?;
    let body_start = seed_doc
        .find("<w:body")
        .ok_or_else(|| "seed document body missing".to_string())?;
    let suffix_start = seed_doc
        .rfind("</w:body>")
        .ok_or_else(|| "seed body closing tag missing".to_string())?;
    let mut prefix = seed_doc[..body_start].to_string();
    if !prefix.contains("xmlns:w14=") {
        let replacement = format!("<w:document xmlns:w14=\"{W14_NS}\" ");
        if !prefix.contains("<w:document ") {
            return Err("seed document root missing".to_string());
        }
        prefix = prefix.replacen("<w:document ", &replacement, 1);
    }
    let document = format!(
        "{prefix}<w:body>{body}<w:sectPr/>{suffix}",
        suffix = &seed_doc[suffix_start..]
    );
    let header = format!(
        concat!(
            r#"<w:hdr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" "#,
            r#"xmlns:w14="{W14_NS}">"#,
            r#"<w:p w14:paraId="HDR_ONCE"><w:r><w:t>Repeated header</w:t></w:r></w:p>"#,
            r#"<w:p w14:paraId="HDR_FIELD"><w:fldSimple w:instr=" PAGE ">"#,
            r#"<w:r><w:t>1</w:t></w:r></w:fldSimple></w:p></w:hdr>"#
        ),
        W14_NS = W14_NS
    );
    let footer = format!(
        concat!(
            r#"<w:ftr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" "#,
            r#"xmlns:w14="{W14_NS}">"#,
            r#"<w:p w14:paraId="FOOT_ONCE"><w:r><w:rPr><w:b/></w:rPr>"#,
            r#"<w:t>Footer</w:t></w:r></w:p></w:ftr>"#
        ),
        W14_NS = W14_NS
    );
    let mut edits = botcore::office_zip::PackageEdits::new();
    edits.put("word/document.xml", document.into_bytes());
    edits.add("word/header1.xml", header.into_bytes());
    edits.add("word/footer1.xml", footer.into_bytes());
    botcore::office_zip::rewrite_package_editing(&seed_bytes, &edits)
}

pub(crate) fn story_package() -> Result<Vec<u8>, String> {
    story_package_with_body(concat!(
        r#"<w:p w14:paraId="BODY_A"><w:r><w:t xml:space="preserve">Repeated </w:t></w:r></w:p>"#,
        r#"<w:p w14:paraId="BODY_B"><w:r><w:t>Second</w:t></w:r></w:p>"#
    ))
}

pub(crate) fn seed_document(
    store: &MemoryStore,
    namespace: &str,
    doc_id: &str,
    package: &[u8],
    content: &str,
    version: u64,
) {
    store.seed(&doc_path(namespace, doc_id), content.as_bytes().to_vec());
    store.seed(&package_path(namespace, doc_id), package.to_vec());
    let meta = serde_json::json!({
        "id": doc_id,
        "title": "Report",
        "version": version,
        "created_at": "2026-01-01T00:00:00Z",
        "classification": { "level": "internal", "label": "Internal" },
        "collaborators": ["bob"]
    });
    store.seed(
        &meta_path(namespace, doc_id),
        meta.to_string().into_bytes(),
    );
    let fingerprint = serde_json::json!({
        "content_hash": content_fingerprint(content),
        "docx_source": true,
    });
    store.seed(
        &fingerprint_path(namespace, doc_id),
        fingerprint.to_string().into_bytes(),
    );
}

pub(crate) fn assert_only_part_changed(
    before: &BTreeMap<String, Vec<u8>>,
    after: &BTreeMap<String, Vec<u8>>,
    part: &str,
) {
    assert_eq!(
        before.keys().collect::<Vec<_>>(),
        after.keys().collect::<Vec<_>>(),
        "package part list changed"
    );
    for (name, content) in before {
        if name == part {
            assert_ne!(after.get(name), Some(content), "target part did not change");
        } else {
            assert_eq!(after.get(name), Some(content), "unrelated part {name} changed");
        }
    }
}
