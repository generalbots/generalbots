use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackChange {
    pub id: String,
    pub change_type: String,
    pub author_id: String,
    pub author_name: String,
    pub timestamp: DateTime<Utc>,
    pub original_text: Option<String>,
    pub new_text: Option<String>,
    pub position: usize,
    pub length: usize,
    pub accepted: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentComment {
    pub id: String,
    pub author_id: String,
    pub author_name: String,
    pub content: String,
    pub position: usize,
    pub length: usize,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    #[serde(default)]
    pub replies: Vec<CommentReply>,
    #[serde(default)]
    pub resolved: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommentReply {
    pub id: String,
    pub author_id: String,
    pub author_name: String,
    pub content: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TableOfContents {
    pub id: String,
    pub title: String,
    pub entries: Vec<TocEntry>,
    pub max_level: u32,
    pub show_page_numbers: bool,
    pub use_hyperlinks: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TocEntry {
    pub id: String,
    pub text: String,
    pub level: u32,
    pub page_number: Option<u32>,
    pub position: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Footnote {
    pub id: String,
    pub reference_mark: String,
    pub content: String,
    pub position: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Endnote {
    pub id: String,
    pub reference_mark: String,
    pub content: String,
    pub position: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentStyle {
    pub id: String,
    pub name: String,
    pub style_type: String,
    pub based_on: Option<String>,
    pub next_style: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_family: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_size: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_weight: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_style: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line_spacing: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub space_before: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub space_after: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_align: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub indent_left: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub indent_right: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub indent_first_line: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OutlineItem {
    pub id: String,
    pub text: String,
    pub level: u32,
    pub position: usize,
    pub length: usize,
    pub style_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentComparison {
    pub id: String,
    pub original_doc_id: String,
    pub modified_doc_id: String,
    pub created_at: DateTime<Utc>,
    pub differences: Vec<DocumentDiff>,
    pub summary: ComparisonSummary,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentDiff {
    pub diff_type: String,
    pub position: usize,
    pub original_text: Option<String>,
    pub modified_text: Option<String>,
    pub length: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComparisonSummary {
    pub insertions: u32,
    pub deletions: u32,
    pub modifications: u32,
    pub total_changes: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CollabMessage {
    pub msg_type: String,
    pub doc_id: String,
    pub user_id: String,
    pub user_name: String,
    pub user_color: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub length: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    /// #3013 — how many characters a deletion delta removes. The browser
    /// sends `removeLength`; without this field serde dropped it and the
    /// re-broadcast frame carried only `position`, so every remote Backspace
    /// was a silent no-op on the peer.
    #[serde(
        default,
        rename = "removeLength",
        skip_serializing_if = "Option::is_none"
    )]
    pub remove_length: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    /// #3012 — the suite (`collab.js::send`) sends epoch millis; an RFC 3339
    /// string was the only accepted shape, so `serde_json::from_str` failed on
    /// every browser frame and cursor/selection/typing/edit messages were
    /// silently dropped instead of broadcast. Both shapes now deserialize,
    /// and an omitted value defaults instead of failing the frame.
    #[serde(default = "Utc::now", deserialize_with = "deserialize_ws_timestamp")]
    pub timestamp: DateTime<Utc>,
}

/// Deserialize a WebSocket timestamp sent as RFC3339 text or epoch millis
/// (the same contract the sheet server accepts, #2447).
fn deserialize_ws_timestamp<'de, D>(deserializer: D) -> Result<DateTime<Utc>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    use serde::de::Error as _;

    #[derive(Deserialize)]
    #[serde(untagged)]
    enum WsTimestamp {
        Rfc3339(String),
        EpochMillis(i64),
    }

    match WsTimestamp::deserialize(deserializer) {
        Ok(WsTimestamp::Rfc3339(value)) => DateTime::parse_from_rfc3339(&value)
            .map(|parsed| parsed.with_timezone(&Utc))
            .map_err(D::Error::custom),
        Ok(WsTimestamp::EpochMillis(ms)) => DateTime::from_timestamp_millis(ms)
            .ok_or_else(|| D::Error::custom("invalid epoch millisecond timestamp")),
        Err(error) => Err(error),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Collaborator {
    pub id: String,
    pub name: String,
    pub color: String,
    pub cursor_position: Option<usize>,
    pub selection_length: Option<usize>,
    pub connected_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Document {
    pub id: String,
    pub title: String,
    pub content: String,
    pub owner_id: String,
    pub storage_path: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    #[serde(default)]
    pub collaborators: Vec<String>,
    #[serde(default)]
    pub version: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub track_changes: Option<Vec<TrackChange>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comments: Option<Vec<DocumentComment>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub footnotes: Option<Vec<Footnote>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub endnotes: Option<Vec<Endnote>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub styles: Option<Vec<DocumentStyle>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub toc: Option<TableOfContents>,
    #[serde(default)]
    pub track_changes_enabled: bool,
    /// #3718 — source classification carried with the document sidecar. The
    /// shape is the shared classifier object (`level`, `label`, `watermark`,
    /// `exportAuthorized`, `shareable`, `audience`, `expiresAt`, ...). Absent
    /// means the document has not been classified; derived artifacts then fail
    /// closed instead of assuming public.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub classification: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentMetadata {
    pub id: String,
    pub title: String,
    pub owner_id: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub word_count: usize,
    pub storage_type: String,
    /// #4129 — true when the caller only holds a grant on a document that
    /// lives in somebody else's namespace. The Files sidebar renders a shared
    /// badge from this flag, never from the title or the storage type.
    #[serde(default)]
    pub shared: bool,
    /// #4129 — display name of the owner for a shared row, when the directory
    /// knows one. Never a raw account id; absent when no name is available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner_name: Option<String>,
    /// #4129 — the caller's effective role on a shared row (`viewer`,
    /// `commenter`, `editor`). Absent on owned rows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shared_role: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchQuery {
    pub q: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaveRequest {
    pub id: Option<String>,
    pub title: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaveResponse {
    pub id: String,
    pub success: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selected_text: Option<String>,
    pub prompt: String,
    pub action: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub translate_lang: Option<String>,
    pub document_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiResponse {
    pub result: String,
    pub content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpellcheckCorrection {
    pub from: String,
    pub to: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpellcheckResponse {
    pub corrections: Vec<SpellcheckCorrection>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportQuery {
    pub id: String,
    /// #3196 — `?strict=1` makes the PDF export refuse embedded objects it
    /// cannot flatten (415) instead of drawing a placeholder for them.
    #[serde(default)]
    pub strict: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct DocsAiRequest {
    // The editor UI sends `{id, action, prompt}` — `command` is the longer
    // natural-language variant, so it must be optional to accept both shapes.
    #[serde(default)]
    pub command: Option<String>,
    #[serde(default)]
    pub action: Option<String>,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub extra: Option<String>,
    #[serde(default)]
    pub selected_text: Option<String>,
    #[serde(default)]
    pub doc_id: Option<String>,
    #[serde(default)]
    pub prompt: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct DocsAiResponse {
    pub response: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocsSaveRequest {
    pub id: Option<String>,
    /// Optional: the editor's autosave sends only `{id, content}`. An empty
    /// title keeps the stored one instead of renaming the document.
    #[serde(default)]
    pub title: String,
    pub content: String,
    /// `append` adds `content` to the stored body instead of replacing it
    /// (used by the chat `docs.update` verb); anything else replaces.
    #[serde(default)]
    pub mode: Option<String>,
    /// #3710 — optional optimistic concurrency. The editor sends the sidecar
    /// `version` it loaded; the save is written only when the stored version
    /// still equals it. A stale value is refused with `409`
    /// `doc_save_version_conflict` carrying `current_version`,
    /// `current_content` and `current_title`, so the client can merge that
    /// body and retry. Absent (or `null`) keeps the historical unconditional
    /// write, which every non-editor caller relies on.
    #[serde(default)]
    pub expected_version: Option<u64>,
    /// #3267 — the Drive object this document came from, when the caller knows
    /// it. Request data only: the save-back path re-authorizes the destination
    /// against the caller's tenant before touching it. A binding recorded when
    /// the file was opened wins over this field.
    #[serde(default)]
    pub drive_source: Option<DriveSource>,
    /// #3267 — replace a source that changed since it was opened. Without it a
    /// save whose destination moved on is refused with `doc_save_conflict`
    /// carrying both versions, so the newer remote bytes are never lost.
    #[serde(default)]
    pub overwrite: bool,
    /// #3718 — optional source classification to persist with the save. Absent
    /// keeps the stored classification; the shared policy validates it before
    /// it is written.
    #[serde(default)]
    pub classification: Option<serde_json::Value>,
    /// #3264 — explicit opt-in to rebuild the DOCX package from the flattened
    /// text model when it cannot be patched. Default `false`: the save keeps the
    /// opened file and stores the edit in the Docs copy only, saying
    /// `fidelity:"model_only"` plus the typed reason. `true` writes a fresh
    /// package and says `fidelity:"regenerated"` — formatting the model cannot
    /// express is lost, and the response says so.
    #[serde(default)]
    pub allow_regenerate: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DriveSource {
    pub bucket: String,
    pub path: String,
}

/// #3267 — the save response types live in `types_save_response` so this file
/// stays inside the size limit; the import path is unchanged.
pub use crate::types_save_response::{DocsSaveResponse, SaveTargetInfo};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoadQuery {
    pub id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoadFromDriveRequest {
    pub bucket: String,
    pub path: String,
}

#[cfg(test)]
mod tests {
    use super::CollabMessage;

    /// #3012 — the exact frame `collab.js::send` emits (epoch-millis
    /// `timestamp`) must deserialize, or the server drops every
    /// cursor/selection/typing/edit message without a word.
    #[test]
    fn the_browser_collab_frame_deserializes() {
        let frame = r##"{"msg_type":"cursor","doc_id":"d9816ebc","user_id":"u-1",
            "user_name":"Eric","user_color":"#F7DC6F","timestamp":1796125408089,
            "position":12,"length":0}"##;
        let msg: CollabMessage = match serde_json::from_str(frame) {
            Ok(msg) => msg,
            Err(error) => panic!("the browser frame must deserialize: {error}"),
        };
        assert_eq!(msg.msg_type, "cursor");
        assert_eq!(msg.doc_id, "d9816ebc");
        assert_eq!(msg.position, Some(12));
        assert_eq!(msg.timestamp.timestamp_millis(), 1796125408089);
    }

    #[test]
    fn a_legacy_rfc3339_frame_still_deserializes() {
        let frame = r##"{"msg_type":"hello","doc_id":"d-1","user_id":"u",
            "user_name":"n","user_color":"#fff","timestamp":"2026-11-29T12:00:00Z"}"##;
        let msg: CollabMessage = match serde_json::from_str(frame) {
            Ok(msg) => msg,
            Err(error) => panic!("the legacy frame must deserialize: {error}"),
        };
        assert_eq!(msg.timestamp.to_rfc3339(), "2026-11-29T12:00:00+00:00");
    }
}
