//! #3270 — the save response must name the file that was written and the
//! fidelity that was achieved. Slides used to record both in a server log, so
//! a client had no way to tell a preserved write-back from a regenerated one.
//!
//! The vocabulary matches the sibling office crates:
//! `target {bucket, path, in_place}`, `fidelity` (`preserved`, `regenerated`,
//! `regenerated+theme`, `model_only`, `not_written`) and an optional machine
//! `reason` when the result is degraded.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::patch_report::PptxPatchReport;
use super::Presentation;

/// The authoritative identity of one Drive source object version.
///
/// `digest` is the server-computed content digest; `etag` and `version` are
/// backend version markers when the storage adapter exposes them. All fields
/// carry backward-compatible serde defaults so older bindings still parse.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SourceVersion {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub etag: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub digest: Option<String>,
}

impl SourceVersion {
    pub fn is_known(&self) -> bool {
        self.version.is_some() || self.etag.is_some() || self.digest.is_some()
    }

    /// True when the recorded source content is a different revision than
    /// `incoming`. Content digest wins when both sides have one; version and
    /// ETag are fallbacks for adapters that expose only metadata.
    pub fn differs_from(&self, incoming: &Self) -> bool {
        if let (Some(stored), Some(current)) = (&self.digest, &incoming.digest) {
            return stored != current;
        }
        if let (Some(stored), Some(current)) = (&self.version, &incoming.version) {
            return stored != current;
        }
        if let (Some(stored), Some(current)) = (&self.etag, &incoming.etag) {
            return stored != current;
        }
        false
    }

    /// Precondition check for a conditional write: the expected version must
    /// match at least one authoritative field the current object advertises.
    pub fn matches(&self, current: &Self) -> bool {
        if let (Some(expected), Some(actual)) = (&self.digest, &current.digest) {
            return expected == actual;
        }
        if let (Some(expected), Some(actual)) = (&self.version, &current.version) {
            return expected == actual;
        }
        if let (Some(expected), Some(actual)) = (&self.etag, &current.etag) {
            return expected == actual;
        }
        false
    }
}

/// Durable metadata for a deck imported from Drive: the source identity plus
/// the version/digest it was opened from and a separate record of the edited
/// model revision and its baseline. Stored next to the deck JSON so every
/// model-only save handler preserves it.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SourceBinding {
    #[serde(default)]
    pub bucket: String,
    #[serde(default)]
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub etag: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub digest: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_revision: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub baseline_revision: Option<u64>,
    #[serde(default)]
    pub pending_edits: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sibling_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sibling_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sibling_etag: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sibling_digest: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub imported_at: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bytes_transferred: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub elapsed_ms: Option<u64>,
    #[serde(default)]
    pub resolved_server_side: bool,
}

impl SourceBinding {
    pub fn source_version(&self) -> SourceVersion {
        SourceVersion {
            version: self.version.clone(),
            etag: self.etag.clone(),
            digest: self.digest.clone(),
        }
    }

    pub fn sibling_version(&self) -> SourceVersion {
        SourceVersion {
            version: self.sibling_version.clone(),
            etag: self.sibling_etag.clone(),
            digest: self.sibling_digest.clone(),
        }
    }

    /// Replaces the recorded source markers with a newly written object's
    /// authoritative version. Markers the new version does not expose are
    /// cleared instead of keeping stale values from the previous revision.
    pub fn apply_source_version(&mut self, source: &SourceVersion) {
        self.version = source.version.clone();
        self.etag = source.etag.clone();
        self.digest = source.digest.clone();
    }

    pub fn apply_sibling_version(&mut self, version: &SourceVersion) {
        self.sibling_version = version.version.clone();
        self.sibling_etag = version.etag.clone();
        self.sibling_digest = version.digest.clone();
    }

    /// Pending work is either explicitly flagged or visible as a model
    /// revision that moved past the imported baseline.
    pub fn has_pending_edits(&self, current_revision: u64) -> bool {
        self.pending_edits
            || self
                .baseline_revision
                .is_some_and(|baseline| baseline != current_revision)
            || self
                .model_revision
                .is_some_and(|model| model != current_revision)
    }
}

/// The deck revision is its `updated_at` epoch millisecond (same token the
/// slide-insert API exposes as `revision`).
pub fn presentation_revision(presentation: &Presentation) -> u64 {
    presentation.updated_at.timestamp_millis().max(0) as u64
}

/// Typed source-version conflict returned on reopen or save-back. The client
/// offers Review changes / Reload from Drive / Save my copy without losing
/// either version.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SourceConflict {
    #[serde(default)]
    pub code: String,
    #[serde(default)]
    pub message: String,
    #[serde(default)]
    pub options: Vec<String>,
    #[serde(default)]
    pub presentation_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bucket: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stored_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stored_etag: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stored_digest: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub incoming_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub incoming_etag: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub incoming_digest: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_revision: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub baseline_revision: Option<u64>,
    #[serde(default)]
    pub pending_edits: bool,
}

pub const CONFLICT_OPTION_REVIEW: &str = "review_changes";
pub const CONFLICT_OPTION_RELOAD: &str = "reload_from_drive";
pub const CONFLICT_OPTION_SAVE_COPY: &str = "save_my_copy";
pub const SOURCE_CHANGED_CONFLICT: &str = "source_changed_conflict";
pub const SOURCE_VERSION_CONFLICT: &str = "source_version_conflict";

impl SourceConflict {
    pub fn for_reopen(
        presentation_id: &str,
        bucket: &str,
        path: &str,
        stored: &SourceVersion,
        incoming: &SourceVersion,
        model_revision: u64,
        baseline_revision: Option<u64>,
    ) -> Self {
        Self {
            code: SOURCE_CHANGED_CONFLICT.to_string(),
            message: "The Drive file changed since it was opened and this deck has edits. Choose Review changes, Reload from Drive, or Save my copy.".to_string(),
            options: vec![
                CONFLICT_OPTION_REVIEW.to_string(),
                CONFLICT_OPTION_RELOAD.to_string(),
                CONFLICT_OPTION_SAVE_COPY.to_string(),
            ],
            presentation_id: presentation_id.to_string(),
            bucket: Some(bucket.to_string()),
            path: Some(path.to_string()),
            stored_version: stored.version.clone(),
            stored_etag: stored.etag.clone(),
            stored_digest: stored.digest.clone(),
            incoming_version: incoming.version.clone(),
            incoming_etag: incoming.etag.clone(),
            incoming_digest: incoming.digest.clone(),
            model_revision: Some(model_revision),
            baseline_revision,
            pending_edits: true,
        }
    }

    pub fn for_save_conflict(
        presentation_id: &str,
        bucket: &str,
        path: &str,
        expected: &SourceVersion,
        current: &SourceVersion,
        model_revision: Option<u64>,
    ) -> Self {
        Self {
            code: SOURCE_VERSION_CONFLICT.to_string(),
            message: "The Drive file changed after it was opened; this save was not written in place. Save a copy or reload the file.".to_string(),
            options: vec![
                CONFLICT_OPTION_SAVE_COPY.to_string(),
                CONFLICT_OPTION_RELOAD.to_string(),
                CONFLICT_OPTION_REVIEW.to_string(),
            ],
            presentation_id: presentation_id.to_string(),
            bucket: Some(bucket.to_string()),
            path: Some(path.to_string()),
            stored_version: expected.version.clone(),
            stored_etag: expected.etag.clone(),
            stored_digest: expected.digest.clone(),
            incoming_version: current.version.clone(),
            incoming_etag: current.etag.clone(),
            incoming_digest: current.digest.clone(),
            model_revision,
            baseline_revision: None,
            pending_edits: true,
        }
    }
}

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
    /// Machine code when the deck was saved but a follow-up step failed
    /// (source read failure, conditional version conflict, …).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    /// True when the failed follow-up step is a temporary storage failure.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retryable: Option<bool>,
    /// Typed mismatch when the source object was replaced while this session
    /// was open (#4201).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conflict: Option<SourceConflict>,
    /// Source version/digest the deck is now bound to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_version: Option<SourceVersion>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_revision: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_baseline_revision: Option<u64>,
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
            code: None,
            retryable: None,
            conflict: None,
            source_version: None,
            model_revision: None,
            source_baseline_revision: None,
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
            code: None,
            retryable: None,
            conflict: None,
            source_version: None,
            model_revision: None,
            source_baseline_revision: None,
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
            code: None,
            retryable: None,
            conflict: None,
            source_version: None,
            model_revision: None,
            source_baseline_revision: None,
        }
    }

    /// #3268 — attaches the patch report (counts + typed refusals) to a save.
    pub fn with_patch(mut self, patch: PptxPatchReport) -> Self {
        self.patch = Some(patch);
        self
    }

    /// #4201 — attaches a typed failure code and retry hint.
    pub fn with_failure_code(mut self, code: &str, retryable: bool) -> Self {
        self.code = Some(code.to_string());
        self.retryable = Some(retryable);
        self
    }

    /// #4201 — attaches the source replacement/version conflict details.
    pub fn with_conflict(mut self, conflict: SourceConflict) -> Self {
        self.code = Some(conflict.code.clone());
        self.retryable = Some(false);
        self.conflict = Some(conflict);
        self
    }

    /// #4201 — publishes the source version and revision baseline the deck is
    /// bound to after this save.
    pub fn with_source_binding(mut self, binding: &SourceBinding) -> Self {
        if binding.source_version().is_known() {
            self.source_version = Some(binding.source_version());
        }
        self.model_revision = binding.model_revision;
        self.source_baseline_revision = binding.baseline_revision;
        self
    }
}
