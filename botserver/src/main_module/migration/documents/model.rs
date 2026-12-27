//! Request/response shapes for legacy document ingestion.

use serde::{Deserialize, Serialize};

#[derive(Debug, Default, Deserialize)]
pub struct DocumentDryRunRequest {
    #[serde(default)]
    pub bot_id: Option<String>,
    /// Optional Drive prefix (relative to this bot's Drive tree) to scan.
    #[serde(default)]
    pub source_prefix: Option<String>,
    #[serde(default)]
    pub prefix: Option<String>,
    /// Inline documents for offline UAT/upload (path + base64 or UTF-8 text).
    #[serde(default)]
    pub files: Vec<DocumentFileInput>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DocumentFileInput {
    pub path: String,
    #[serde(default)]
    pub content_base64: Option<String>,
    #[serde(default)]
    pub text: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DocumentApplyItem {
    pub path: String,
    pub document_id: String,
    pub destination: String,
    pub status: String,
    pub version: u64,
    pub blocked_from_shared: bool,
    pub citation: String,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DocumentApplyCounts {
    pub files: usize,
    pub applied: usize,
    pub updated: usize,
    pub skipped_unchanged: usize,
    pub skipped_duplicate: usize,
    pub blocked: usize,
    pub failed: usize,
    pub total_changes: usize,
    pub qa_entries: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct DocumentApplyVerification {
    pub counts: DocumentApplyCounts,
    pub items: Vec<DocumentApplyItem>,
}
