use super::pipeline::{
    ingest_document, plan_documents, plan_with_identity, sha256_hex, version_state,
};
use super::types::{Destination, DocumentKind, IndexEntry, IngestManifest};

const DOCX_FIXTURE: &[u8] = include_bytes!("../../tests/fixtures/q05_rollback_story.docx");
const XLSX_FIXTURE: &[u8] =
    include_bytes!("../../../../../bottemplates/sample-workday/legal-services/en/JUR-318 Daily review.xlsx");

fn manifest_with(entry: IndexEntry) -> IngestManifest {
    let mut manifest = IngestManifest::empty();
    manifest.entries.insert(entry.source_path.clone(), entry);
    manifest
}

fn sample_entry(path: &str, sha: &str) -> IndexEntry {
    IndexEntry {
        source_path: path.to_string(),
        sha256: sha.to_string(),
        version: 1,
        destination: Destination::Kb,
        document_id: "ingest-doc".to_string(),
        import_id: "import-1".to_string(),
        applied_at: "2026-12-26T00:00:00Z".to_string(),
    }
}

#[test]
fn markdown_policy_is_detected_redacted_and_routed_to_docs() {
    let body = "# Vacation Policy\n\nEmployees get thirty days. Contact uat.synthetic@example.invalid or disclosure SYNTHETIC_SECRET_4543_ALPHA.\n";
    let doc = match ingest_document("Drive/Handbook.md", body.as_bytes()) {
        Ok(doc) => doc,
        Err(error) => {
            assert!(false, "ingest failed: {error}");
            return;
        }
    };
    assert_eq!(doc.kind, DocumentKind::Policy);
    assert_eq!(doc.destination, Destination::Docs);
    assert!(doc.blocked_from_shared);
    assert!(!doc.html.contains("SYNTHETIC_SECRET_4543_ALPHA"));
    assert!(!doc.markdown.contains("uat.synthetic@example.invalid"));
    assert!(doc.redaction.has_secret);
    assert!(doc.redaction.has_pii);
    assert!(doc.metadata.sha256.len() == 64);
    assert_eq!(doc.metadata.source_path, "Drive/Handbook.md");
}

#[test]
fn faq_sheet_is_routed_to_kb_with_structured_entries() {
    let markdown = "| Question | Answer |\n| --- | --- |\n| What is the expense policy? | Submit receipts within 30 days. |\n";
    // Extracted through the markdown parser as a synthetic FAQ document.
    let doc = match ingest_document("Drive/FAQ.md", markdown.as_bytes()) {
        Ok(doc) => doc,
        Err(error) => {
            assert!(false, "ingest failed: {error}");
            return;
        }
    };
    assert_eq!(doc.destination, Destination::Kb);
    assert_eq!(doc.kind, DocumentKind::Faq);
    assert!(!doc.blocked_from_shared);
}

#[test]
fn docx_fixture_extracts_html_markdown_and_metadata() {
    let doc = match ingest_document("Legacy/Intranet.docx", DOCX_FIXTURE) {
        Ok(doc) => doc,
        Err(error) => {
            assert!(false, "docx failed: {error}");
            return;
        }
    };
    assert_eq!(doc.metadata.format, "docx");
    assert!(!doc.html.trim().is_empty());
    assert!(!doc.markdown.trim().is_empty());
    assert_eq!(doc.metadata.bytes, DOCX_FIXTURE.len());
    assert_eq!(doc.metadata.sha256, sha256_hex(DOCX_FIXTURE));
}

#[test]
fn xlsx_fixture_extracts_sheets_with_row_provenance() {
    let doc = match ingest_document("Legacy/Methodology.xlsx", XLSX_FIXTURE) {
        Ok(doc) => doc,
        Err(error) => {
            assert!(false, "xlsx failed: {error}");
            return;
        }
    };
    assert_eq!(doc.metadata.format, "xlsx");
    assert!(!doc.sheets.is_empty(), "workbook must expose sheets");
    assert!(!doc.sheets[0].rows.is_empty(), "sheet must expose rows");
    assert_eq!(doc.sheets[0].rows[0].row, 1);
    assert!(doc.html.contains("<table data-sheet="));
    assert!(doc.html.contains("<tr data-row=\"1\">"));
    assert_eq!(doc.destination, Destination::App);
}

#[test]
fn dry_run_counts_by_destination_flags_duplicates_and_blocked() {
    let policy = "# Security Policy\n\nRotate credentials.\n".as_bytes().to_vec();
    let secret = "password = super-secret-value\n".as_bytes().to_vec();
    let mut docs = Vec::new();
    if let Ok(doc) = ingest_document("policies/security.md", &policy) {
        docs.push(doc);
    }
    if let Ok(doc) = ingest_document("policies/security-copy.md", &policy) {
        docs.push(doc);
    }
    if let Ok(doc) = ingest_document("secrets/credentials.txt", &secret) {
        docs.push(doc);
    }
    let report = plan_documents("upload", "", &docs, &IngestManifest::empty());
    assert_eq!(report.counts.files, 3);
    assert_eq!(report.counts.duplicates, 1);
    assert_eq!(report.counts.secrets, 1);
    assert!(report.counts_by_destination.get("docs").copied().unwrap_or(0) >= 2);
    assert_eq!(report.counts_by_destination.get("vault").copied().unwrap_or(0), 1);
    assert!(!report.audit.is_empty());
    assert_eq!(docs[0].kind, DocumentKind::Policy);
}

#[test]
fn apply_versioning_is_idempotent_and_versions_changed_content() {
    let body = b"# Expense Policy\n\nReceipts within 30 days.\n";
    let doc = match ingest_document("policies/expense.md", body) {
        Ok(doc) => doc,
        Err(error) => {
            assert!(false, "ingest failed: {error}");
            return;
        }
    };
    let first = plan_with_identity(
        "upload",
        "",
        "import-1".to_string(),
        "t1".to_string(),
        std::slice::from_ref(&doc),
        &IngestManifest::empty(),
    );
    assert_eq!(first.counts.new, 1);
    assert_eq!(first.items[0].version, 1);

    let manifest = manifest_with(sample_entry(
        "policies/expense.md",
        &doc.metadata.sha256,
    ));
    let second = plan_with_identity(
        "upload",
        "",
        "import-2".to_string(),
        "t2".to_string(),
        std::slice::from_ref(&doc),
        &manifest,
    );
    assert_eq!(second.counts.unchanged, 1);
    assert_eq!(second.counts.new, 0);
    assert_eq!(second.counts.changed, 0);
    assert_eq!(second.items[0].action, "skip");

    let changed = b"# Expense Policy\n\nReceipts within 60 days.\n";
    let mut new_doc = match ingest_document("policies/expense.md", changed) {
        Ok(doc) => doc,
        Err(error) => {
            assert!(false, "ingest failed: {error}");
            return;
        }
    };
    new_doc.document_id = doc.document_id.clone();
    let third = plan_with_identity(
        "upload",
        "",
        "import-3".to_string(),
        "t3".to_string(),
        &[new_doc],
        &manifest,
    );
    assert_eq!(third.counts.changed, 1);
    assert_eq!(third.items[0].version, 2);
    let (status, version) = version_state(
        "policies/expense.md",
        &sha256_hex(changed),
        &manifest,
    );
    assert_eq!(status, "changed");
    assert_eq!(version, 2);
}

#[test]
fn unsupported_file_is_archived_instead_of_indexed() {
    let doc = match ingest_document("archive/legacy.pdf", b"%PDF-1.4") {
        Ok(doc) => doc,
        Err(_) => {
            assert!(false, "unsupported stub expected");
            return;
        }
    };
    assert_eq!(doc.destination, Destination::Archive);
    assert!(doc.blocked_from_shared);
}

fn minimal_ods() -> Option<Vec<u8>> {
    use std::io::{Cursor, Write};
    use zip::write::SimpleFileOptions;
    use zip::{CompressionMethod, ZipWriter};

    let content = r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0">
<office:body><office:spreadsheet>
<table:table table:name="FAQ">
<table:table-row><table:table-cell office:value-type="string"><text:p>Question</text:p></table:table-cell><table:table-cell office:value-type="string"><text:p>Answer</text:p></table:table-cell></table:table-row>
<table:table-row><table:table-cell office:value-type="string"><text:p>What is the vacation policy?</text:p></table:table-cell><table:table-cell office:value-type="string"><text:p>Thirty days.</text:p></table:table-cell></table:table-row>
</table:table></office:spreadsheet></office:body></office:document-content>"#;
    let manifest = r#"<?xml version="1.0" encoding="UTF-8"?>
<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0">
<manifest:file-entry manifest:full-path="/" manifest:media-type="application/vnd.oasis.opendocument.spreadsheet"/>
<manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/>
</manifest:manifest>"#;
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    writer.start_file("mimetype", options).ok()?;
    writer
        .write_all(b"application/vnd.oasis.opendocument.spreadsheet")
        .ok()?;
    writer.start_file("META-INF/manifest.xml", options).ok()?;
    writer.write_all(manifest.as_bytes()).ok()?;
    writer.start_file("content.xml", options).ok()?;
    writer.write_all(content.as_bytes()).ok()?;
    writer.finish().ok().map(|cursor| cursor.into_inner())
}

#[test]
fn ods_faq_workbook_becomes_structured_kb_entries() {
    let Some(bytes) = minimal_ods() else {
        assert!(false, "could not build ODS fixture");
        return;
    };
    let doc = match ingest_document("Legacy/Methodology.ods", &bytes) {
        Ok(doc) => doc,
        Err(error) => {
            assert!(false, "ods failed: {error}");
            return;
        }
    };
    assert_eq!(doc.metadata.format, "ods");
    assert_eq!(doc.destination, Destination::Kb);
    assert_eq!(doc.kind, DocumentKind::Faq);
    assert!(!doc.qa.is_empty(), "FAQ rows must be extracted");
    assert!(doc.qa[0].citation.contains("Methodology.ods"));
    assert!(doc.qa[0].citation.contains("row:2"));
}
