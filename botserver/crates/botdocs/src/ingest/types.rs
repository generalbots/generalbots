//! Data model for legacy document ingestion (#4543).

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Destination {
    Docs,
    Kb,
    Research,
    App,
    Vault,
    Archive,
}

impl Destination {
    pub const ALL: [Destination; 6] = [
        Destination::Docs,
        Destination::Kb,
        Destination::Research,
        Destination::App,
        Destination::Vault,
        Destination::Archive,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::Docs => "docs",
            Self::Kb => "kb",
            Self::Research => "research",
            Self::App => "app",
            Self::Vault => "vault",
            Self::Archive => "archive",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DocumentKind {
    Policy,
    Faq,
    Reference,
    Procedure,
    Data,
    WorkRecord,
    Secret,
    Archive,
    Contract,
}

impl DocumentKind {
    pub fn key(self) -> &'static str {
        match self {
            Self::Policy => "policy",
            Self::Faq => "faq",
            Self::Reference => "reference",
            Self::Procedure => "procedure",
            Self::Data => "data",
            Self::WorkRecord => "work_record",
            Self::Secret => "secret",
            Self::Archive => "archive",
            Self::Contract => "contract",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RedactionFinding {
    /// `secret` or `pii`.
    pub category: String,
    pub rule: String,
    pub count: usize,
    pub location: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RedactionAudit {
    pub redacted: bool,
    pub blocked_from_shared: bool,
    pub findings: Vec<RedactionFinding>,
    pub has_secret: bool,
    pub has_pii: bool,
}

impl RedactionAudit {
    pub fn merge(&mut self, other: RedactionAudit) {
        self.redacted = self.redacted || other.redacted;
        self.blocked_from_shared = self.blocked_from_shared || other.blocked_from_shared;
        self.has_secret = self.has_secret || other.has_secret;
        self.has_pii = self.has_pii || other.has_pii;
        self.findings.extend(other.findings);
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Heading {
    pub level: usize,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SheetRow {
    /// 1-based row number inside the worksheet, preserved for citations.
    pub row: usize,
    pub cells: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SheetData {
    pub name: String,
    pub rows: Vec<SheetRow>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QaEntry {
    pub question: String,
    pub answer: String,
    pub source_path: String,
    pub locator: String,
    pub citation: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocumentMetadata {
    pub title: String,
    pub author: String,
    pub created: String,
    pub modified: String,
    pub source_path: String,
    pub sha256: String,
    pub bytes: usize,
    pub format: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IngestedDocument {
    pub document_id: String,
    pub metadata: DocumentMetadata,
    pub kind: DocumentKind,
    pub destination: Destination,
    /// Named structured app target (people, products, campaigns, xrm…).
    pub app: Option<String>,
    pub blocked_from_shared: bool,
    pub html: String,
    pub markdown: String,
    pub text: String,
    pub headings: Vec<Heading>,
    pub sheets: Vec<SheetData>,
    pub qa: Vec<QaEntry>,
    pub redaction: RedactionAudit,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DestinationCounts {
    pub docs: usize,
    pub kb: usize,
    pub research: usize,
    pub app: usize,
    pub vault: usize,
    pub archive: usize,
}

impl DestinationCounts {
    pub fn increment(&mut self, destination: Destination) {
        match destination {
            Destination::Docs => self.docs += 1,
            Destination::Kb => self.kb += 1,
            Destination::Research => self.research += 1,
            Destination::App => self.app += 1,
            Destination::Vault => self.vault += 1,
            Destination::Archive => self.archive += 1,
        }
    }

    pub fn total(&self) -> usize {
        self.docs + self.kb + self.research + self.app + self.vault + self.archive
    }

    pub fn to_map(&self) -> BTreeMap<String, usize> {
        let mut map = BTreeMap::new();
        for destination in Destination::ALL {
            let value = match destination {
                Destination::Docs => self.docs,
                Destination::Kb => self.kb,
                Destination::Research => self.research,
                Destination::App => self.app,
                Destination::Vault => self.vault,
                Destination::Archive => self.archive,
            };
            map.insert(destination.key().to_string(), value);
        }
        map
    }
}

/// Persisted idempotency record for one source path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexEntry {
    pub source_path: String,
    pub sha256: String,
    pub version: u64,
    pub destination: Destination,
    pub document_id: String,
    pub import_id: String,
    pub applied_at: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct IngestManifest {
    pub format: String,
    pub version: u32,
    pub entries: BTreeMap<String, IndexEntry>,
}

impl IngestManifest {
    pub fn empty() -> Self {
        Self {
            format: "gb-document-ingest-index".to_string(),
            version: 1,
            entries: BTreeMap::new(),
        }
    }
}
