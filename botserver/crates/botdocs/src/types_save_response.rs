//! Save response payload types (#3267), split out of `types_core` to keep that
//! file inside the project size limit. Re-exported by [`crate::types_core`], so
//! every existing import path keeps working.

use serde::{Deserialize, Serialize};

use crate::docx_patch::DocxPatchReport;

/// #3267 — where a save actually landed.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SaveTargetInfo {
    pub bucket: String,
    /// Object key inside `bucket`.
    pub path: String,
    /// True when `path` is the file the user opened (written in place).
    pub in_place: bool,
}

/// Response of a Docs save. #3267 added the target/fidelity fields so a save
/// can never silently land in a hidden copy: every save names the object it
/// wrote, whether it overwrote it, and the sizes/versions around the write.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DocsSaveResponse {
    pub id: String,
    pub success: bool,
    /// The object this save wrote. Absent only for a response that reports no
    /// successful write (e.g. a delete).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<SaveTargetInfo>,
    /// True when the destination object already existed and was replaced.
    #[serde(default)]
    pub overwrote: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_size: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_size: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_version: Option<String>,
    /// `preserved` (the DOCX package was kept/patched in place), `regenerated`
    /// (rebuilt from the editor model), `in_place` (the opened file patched),
    /// or `model_only` (the opened file / stored package was left untouched,
    /// #3264).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fidelity: Option<String>,
    /// #3264 — typed machine code behind `regenerated`/`model_only`, e.g.
    /// `doc_save_fidelity_refused` or `docx_patch_refused`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fidelity_reason: Option<String>,
    /// #3264 — the object left byte-for-byte untouched when `fidelity` is
    /// `model_only`: the opened Drive file, or the DOCX package beside it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub untouched_source: Option<SaveTargetInfo>,
    /// #3263 — how many DOCX paragraphs the patch preserved vs re-emitted,
    /// plus any typed warning that stopped it. Absent for non-DOCX saves.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub docx_patch: Option<DocxPatchReport>,
    /// Machine-built sentence naming the target; the UI shows it verbatim.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}
