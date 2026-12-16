//! #3270 — the save response must name the file that was written and the
//! fidelity that was achieved. Slides used to record both in a server log, so
//! a client had no way to tell a preserved write-back from a regenerated one.
//!
//! The vocabulary matches the sibling office crates:
//! `target {bucket, path, in_place}`, `fidelity` (`preserved`, `regenerated`,
//! `regenerated+theme`, `model_only`, `not_written`) and an optional machine
//! `reason` when the result is degraded.

use serde::{Deserialize, Serialize};

use super::patch_report::PptxPatchReport;

/// Where a save actually landed.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SaveTargetInfo {
    pub bucket: String,
    /// Object key inside `bucket`.
    pub path: String,
    /// True when `path` is the object the user opened (the preserved package
    /// patched in place, #3268). False for the `.gbslides.pptx` sibling a
    /// rebuilt deck is written to: a regeneration never replaces the original.
    pub in_place: bool,
}

/// Response of `POST /api/slides/save` (and the rename route that delegates to
/// it). `id`, `success` and `message` keep the shape every existing caller
/// expects; a deck saved only as its own JSON model carries that object in
/// `target`, so a client can never show success for a local-only deck (#4140).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PresentationSaveResponse {
    pub id: String,
    pub success: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// The Drive object written by the save-back, absent when no write
    /// happened (a deck with no imported source, or a failed write-back).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<SaveTargetInfo>,
    /// `preserved`, `regenerated`, `regenerated+theme`, `model_only` (deck JSON
    /// only) or `not_written` (the write-back failed).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fidelity: Option<String>,
    /// Machine-readable cause when `fidelity` is not `preserved`/`in_place`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// #3268 — counts and typed refusals of the PPTX patch: how many
    /// paragraphs were preserved, how many re-emitted, and every edit the
    /// patch could not write into the original package. Absent for a save that
    /// never touched a PowerPoint package.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub patch: Option<PptxPatchReport>,
}

impl PresentationSaveResponse {
    /// #4140 — a save that created/updated the deck's own Drive object
    /// (`gbo/users/{owner}/presentations/{id}.json`) and had no Office package
    /// to write back. The `target` is the deck's durable identity: a client can
    /// report success only when this is present, never for a local-only deck.
    pub fn model_saved(id: String, target: SaveTargetInfo, message: String) -> Self {
        Self {
            id,
            success: true,
            message: Some(message),
            target: Some(target),
            fidelity: Some("model_only".to_string()),
            reason: None,
            patch: None,
        }
    }

    /// A save whose deck JSON was persisted but whose Drive write-back failed.
    /// `success` stays true for the deck JSON (it is stored); `fidelity` and
    /// `reason` carry the failure so no UI can claim the file was written.
    pub fn write_failed(id: String, reason: &str, message: String) -> Self {
        Self {
            id,
            success: true,
            message: Some(message),
            target: None,
            fidelity: Some("not_written".to_string()),
            reason: Some(reason.to_string()),
            patch: None,
        }
    }

    /// A save that wrote the exported package next to the imported object.
    pub fn wrote_target(
        id: String,
        target: SaveTargetInfo,
        fidelity: &str,
        reason: Option<&str>,
        message: String,
    ) -> Self {
        Self {
            id,
            success: true,
            message: Some(message),
            target: Some(target),
            fidelity: Some(fidelity.to_string()),
            reason: reason.map(str::to_string),
            patch: None,
        }
    }

    /// #3268 — attaches the patch report (counts + typed refusals) to a save.
    pub fn with_patch(mut self, patch: PptxPatchReport) -> Self {
        self.patch = Some(patch);
        self
    }
}
