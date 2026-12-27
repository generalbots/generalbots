//! Offline dry-run planner and idempotent versioning math for legacy document
//! ingestion (#4543). Pure functions: no Drive/DB/HTTP here.

use chrono::{SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use uuid::Uuid;

use super::classify::classify;
use super::extract::{extract, extension_of, strip_tags};
use super::faq;
use super::redact::{redact_fields, redact_text};
use super::types::{
    Destination, DestinationCounts, DocumentKind, DocumentMetadata, Heading, IngestManifest,
    IngestedDocument, QaEntry, RedactionAudit, SheetData, SheetRow,
};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocumentCounts {
    pub files: usize,
    pub supported: usize,
    pub unsupported: usize,
    pub blocked: usize,
    pub pii: usize,
    pub secrets: usize,
    pub duplicates: usize,
    pub new: usize,
    pub unchanged: usize,
    pub changed: usize,
    pub qa_entries: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocumentPlanItem {
    pub status: String,
    pub action: String,
    pub version: u64,
    pub duplicate_of: Option<String>,
    pub document_id: String,
    pub metadata: DocumentMetadata,
    pub kind: DocumentKind,
    pub destination: Destination,
    pub app: Option<String>,
    pub blocked_from_shared: bool,
    pub redaction: RedactionAudit,
    pub headings: Vec<Heading>,
    pub sheets: Vec<SheetData>,
    pub qa: Vec<QaEntry>,
    pub html: String,
    pub markdown: String,
    pub text: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RedactionAuditEntry {
    pub path: String,
    pub destination: Destination,
    pub action: String,
    pub category: String,
    pub rule: String,
    pub count: usize,
    pub location: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocumentDryRunReport {
    pub format: String,
    pub version: u32,
    pub import_id: String,
    pub generated_at: String,
    pub source: String,
    pub prefix: String,
    pub counts_by_destination: BTreeMap<String, usize>,
    pub counts: DocumentCounts,
    pub items: Vec<DocumentPlanItem>,
    pub audit: Vec<RedactionAuditEntry>,
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    format!("{:x}", hasher.finalize())
}

/// Deterministic document id per source path so re-import versions the same doc.
pub fn document_id_for_path(path: &str) -> String {
    let id = Uuid::new_v5(&Uuid::NAMESPACE_URL, path.as_bytes());
    format!("ingest-{id}")
}

/// Ingest, redact, classify and extract Q&A for one file.
pub fn ingest_document(path: &str, bytes: &[u8]) -> Result<IngestedDocument, String> {
    let extension = extension_of(path);
    let raw = match extract(path, bytes) {
        Ok(raw) => raw,
        Err(error) if error == "unsupported-document-format" => {
            return Ok(archive_stub(path, &extension, bytes));
        }
        Err(error) => return Err(error),
    };

    let mut audit = RedactionAudit::default();
    let (title, title_audit) = redact_text(&raw.title, &format!("{path}:title"));
    audit.merge(title_audit);
    let (author, author_audit) = redact_text(&raw.author, &format!("{path}:author"));
    audit.merge(author_audit);
    let (html, html_audit) = redact_text(&raw.html, &format!("{path}:body"));
    audit.merge(html_audit);
    let (markdown, markdown_audit) = redact_text(&raw.markdown, &format!("{path}:markdown"));
    audit.merge(markdown_audit);
    let (text, text_audit) = redact_text(&strip_tags(&html), &format!("{path}:text"));
    audit.merge(text_audit);

    let mut sheets = Vec::with_capacity(raw.sheets.len());
    for sheet in &raw.sheets {
        let mut rows = Vec::with_capacity(sheet.rows.len());
        for row in &sheet.rows {
            let location = format!("{path}:sheet:{}:row:{}", sheet.name, row.row);
            let fields: Vec<(String, String)> = row
                .cells
                .iter()
                .enumerate()
                .map(|(index, cell)| (format!("col{}", index + 1), cell.clone()))
                .collect();
            let (clean, row_audit) = redact_fields(&fields, &location);
            audit.merge(row_audit);
            rows.push(SheetRow {
                row: row.row,
                cells: clean.into_iter().map(|(_, value)| value).collect(),
            });
        }
        sheets.push(SheetData {
            name: sheet.name.clone(),
            rows,
        });
    }

    let headings: Vec<Heading> = raw
        .headings
        .iter()
        .map(|heading| {
            let (clean, heading_audit) =
                redact_text(&heading.text, &format!("{path}:heading"));
            audit.merge(heading_audit);
            Heading {
                level: heading.level,
                text: clean,
            }
        })
        .collect();

    let qa = faq::extract(path, &sheets, &markdown, &text);
    let classification = classify(path, &raw.format, &sheets, &qa, &audit, &text);
    let sha256 = sha256_hex(bytes);
    let metadata = DocumentMetadata {
        title,
        author,
        created: raw.created,
        modified: raw.modified,
        source_path: path.to_string(),
        sha256,
        bytes: bytes.len(),
        format: raw.format,
    };
    Ok(IngestedDocument {
        document_id: document_id_for_path(path),
        metadata,
        kind: classification.kind,
        destination: classification.destination,
        app: classification.app,
        blocked_from_shared: classification.blocked_from_shared || audit.blocked_from_shared,
        html,
        markdown,
        text,
        headings,
        sheets,
        qa,
        redaction: audit,
    })
}

fn archive_stub(path: &str, extension: &str, bytes: &[u8]) -> IngestedDocument {
    let name = path.rsplit('/').next().unwrap_or(path);
    let title = match name.rsplit_once('.') {
        Some((stem, _)) => stem.to_string(),
        None => name.to_string(),
    };
    IngestedDocument {
        document_id: document_id_for_path(path),
        metadata: DocumentMetadata {
            title,
            author: String::new(),
            created: String::new(),
            modified: String::new(),
            source_path: path.to_string(),
            sha256: sha256_hex(bytes),
            bytes: bytes.len(),
            format: extension.to_string(),
        },
        kind: DocumentKind::Archive,
        destination: Destination::Archive,
        app: None,
        blocked_from_shared: true,
        html: String::new(),
        markdown: String::new(),
        text: String::new(),
        headings: Vec::new(),
        sheets: Vec::new(),
        qa: Vec::new(),
        redaction: RedactionAudit {
            redacted: false,
            blocked_from_shared: true,
            findings: Vec::new(),
            has_secret: false,
            has_pii: false,
        },
    }
}

/// Build the repeatable dry-run report against the persisted manifest.
pub fn plan_documents(
    source: &str,
    prefix: &str,
    documents: &[IngestedDocument],
    manifest: &IngestManifest,
) -> DocumentDryRunReport {
    let import_id = Uuid::new_v4().to_string();
    let generated_at = Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true);
    plan_with_identity(source, prefix, import_id, generated_at, documents, manifest)
}

pub fn plan_with_identity(
    source: &str,
    prefix: &str,
    import_id: String,
    generated_at: String,
    documents: &[IngestedDocument],
    manifest: &IngestManifest,
) -> DocumentDryRunReport {
    let mut counts = DocumentCounts::default();
    let mut destinations = DestinationCounts::default();
    let mut items = Vec::with_capacity(documents.len());
    let mut audit = Vec::new();
    let mut first_by_hash: BTreeMap<String, String> = BTreeMap::new();

    for doc in documents {
        counts.files += 1;
        let supported = !doc.metadata.format.is_empty()
            && matches!(
                doc.metadata.format.as_str(),
                "docx" | "xlsx" | "xls" | "xlsb" | "ods" | "md" | "markdown"
            );
        if supported {
            counts.supported += 1;
        } else {
            counts.unsupported += 1;
        }
        if doc.blocked_from_shared {
            counts.blocked += 1;
        }
        if doc.redaction.has_pii {
            counts.pii += 1;
        }
        if doc.redaction.has_secret {
            counts.secrets += 1;
        }
        counts.qa_entries += doc.qa.len();
        destinations.increment(doc.destination);

        let path = doc.metadata.source_path.clone();
        let sha = doc.metadata.sha256.clone();
        let duplicate_of = first_by_hash.get(&sha).cloned();
        if duplicate_of.is_some() {
            counts.duplicates += 1;
        } else {
            first_by_hash.insert(sha.clone(), path.clone());
        }

        let (status, version) = version_state(&path, &sha, manifest);
        let effective_status = if duplicate_of.is_some() {
            "duplicate".to_string()
        } else {
            status.clone()
        };
        let action = match effective_status.as_str() {
            "unchanged" => "skip",
            "duplicate" => "skip_duplicate",
            "changed" => "update",
            "new" if doc.blocked_from_shared => "block_and_store",
            "new" => "create",
            _ => "create",
        };
        match effective_status.as_str() {
            "new" => counts.new += 1,
            "unchanged" => counts.unchanged += 1,
            "changed" => counts.changed += 1,
            _ => {}
        }
        for finding in &doc.redaction.findings {
            audit.push(RedactionAuditEntry {
                path: path.clone(),
                destination: doc.destination,
                action: action.to_string(),
                category: finding.category.clone(),
                rule: finding.rule.clone(),
                count: finding.count,
                location: finding.location.clone(),
            });
        }
        items.push(DocumentPlanItem {
            status: effective_status,
            action: action.to_string(),
            version,
            duplicate_of,
            document_id: doc.document_id.clone(),
            metadata: doc.metadata.clone(),
            kind: doc.kind,
            destination: doc.destination,
            app: doc.app.clone(),
            blocked_from_shared: doc.blocked_from_shared,
            redaction: doc.redaction.clone(),
            headings: doc.headings.clone(),
            sheets: doc.sheets.clone(),
            qa: doc.qa.clone(),
            html: doc.html.clone(),
            markdown: doc.markdown.clone(),
            text: doc.text.clone(),
        });
    }

    DocumentDryRunReport {
        format: "gb-document-ingestion".to_string(),
        version: 1,
        import_id,
        generated_at,
        source: source.to_string(),
        prefix: prefix.to_string(),
        counts_by_destination: destinations.to_map(),
        counts,
        items,
        audit,
    }
}

pub fn version_state(path: &str, sha256: &str, manifest: &IngestManifest) -> (String, u64) {
    match manifest.entries.get(path) {
        None => ("new".to_string(), 1),
        Some(entry) if entry.sha256 == sha256 => ("unchanged".to_string(), entry.version),
        Some(entry) => ("changed".to_string(), entry.version.saturating_add(1)),
    }
}

impl DocumentDryRunReport {
    /// Counts of the apply verification shape.
    pub fn summary(&self) -> serde_json::Value {
        serde_json::json!({
            "files": self.counts.files,
            "supported": self.counts.supported,
            "unsupported": self.counts.unsupported,
            "blocked": self.counts.blocked,
            "pii": self.counts.pii,
            "secrets": self.counts.secrets,
            "duplicates": self.counts.duplicates,
            "new": self.counts.new,
            "unchanged": self.counts.unchanged,
            "changed": self.counts.changed,
            "qa_entries": self.counts.qa_entries,
        })
    }
}
