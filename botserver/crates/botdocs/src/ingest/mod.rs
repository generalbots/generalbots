//! Legacy document ingestion core (#4543): offline `.docx`/`.xlsx`/`.ods`/`.md`
//! extraction, classification, PII/secret redaction audit, structured FAQ
//! extraction, destination dry-run planning and idempotent version math.

pub mod classify;
pub mod extract;
pub mod faq;
pub mod pipeline;
pub mod redact;
pub mod types;

pub use classify::{classify, Classification};
pub use extract::{extract, RawExtract};
pub use pipeline::{
    document_id_for_path, ingest_document, plan_documents, plan_with_identity, sha256_hex,
    version_state, DocumentCounts, DocumentDryRunReport, DocumentPlanItem, RedactionAuditEntry,
};
pub use redact::{redact_fields, redact_text};
pub use types::{
    Destination, DestinationCounts, DocumentKind, DocumentMetadata, Heading, IndexEntry,
    IngestManifest, IngestedDocument, QaEntry, RedactionAudit, RedactionFinding, SheetData,
    SheetRow,
};

#[cfg(test)]
mod tests;
