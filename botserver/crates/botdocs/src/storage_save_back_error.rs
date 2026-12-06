//! #3267 — typed refusals for a save-back into the Drive file that was opened.
//!
//! Every failure the editor has to react to is a machine code plus the two
//! object coordinates it concerns (bucket/key). No underlying store error text
//! is repeated to the client; it is logged at the call site instead.

use axum::{Json, http::StatusCode};
use serde_json::{Value, json};

/// Why a write-back to the opened Drive object was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveBackError {
    /// The caller may read the object but not write it (another member's
    /// `users/<other>/` path, or a bucket the tenant cannot address).
    ReadOnly {
        bucket: String,
        key: String,
    },
    /// The object is gone: deleted or renamed underneath the editor.
    Missing {
        bucket: String,
        key: String,
    },
    /// The remote object advanced since it was opened. `expected` is the
    /// version recorded at open (or at the last write-back), `current` the one
    /// found now.
    Conflict {
        bucket: String,
        key: String,
        expected: String,
        current: String,
    },
    /// The format cannot carry an in-place edit (only `docx`, `html`/`htm` can
    /// today). The Docs copy is kept; the response names both.
    NotRepresentable {
        bucket: String,
        key: String,
        extension: String,
    },
    /// #3263 — the DOCX package could not be patched without corrupting it
    /// (paragraph-count drift, an unpatchable paragraph). The edit is kept in
    /// the Docs copy and the opened file is left byte-for-byte untouched
    /// instead of being regenerated from HTML.
    FidelityRefused {
        bucket: String,
        key: String,
        report: crate::docx_patch::DocxPatchReport,
    },
    /// GHSA-7g4m-qrx4-c49j — the object's public links could not be revoked,
    /// so overwriting it would republish new bytes to the old audience.
    RevokeFailed {
        bucket: String,
        key: String,
    },
    /// #3264 — the caller explicitly allowed a rebuild (`allow_regenerate`),
    /// but rebuilding the package from the flattened model failed.
    RegenerateFailed {
        bucket: String,
        key: String,
    },
    /// #3269 — the object is not the format its key claims (ODT/RTF/legacy
    /// `.doc` under a `.docx` name, or a legacy key): the DOCX patcher must not
    /// touch it, so the write is refused and the file stays byte-for-byte
    /// intact. The refusal names the detected format.
    UnsupportedFormat {
        refusal: crate::doc_format_gate::FormatRefusal,
    },
    /// The store refused or failed the write itself.
    WriteFailed {
        bucket: String,
        key: String,
    },
}

impl SaveBackError {
    /// Stable machine code for the editor and for logs.
    pub fn code(&self) -> &'static str {
        match self {
            Self::ReadOnly { .. } => "doc_save_read_only",
            Self::Missing { .. } => "doc_save_target_missing",
            Self::Conflict { .. } => "doc_save_conflict",
            Self::NotRepresentable { .. } => "doc_save_not_representable",
            Self::FidelityRefused { .. } => "doc_save_fidelity_refused",
            Self::UnsupportedFormat { refusal } => refusal.code(),
            Self::RevokeFailed { .. } => "doc_save_revoke_failed",
            Self::RegenerateFailed { .. } => "doc_save_regenerate_failed",
            Self::WriteFailed { .. } => "doc_save_write_failed",
        }
    }

    pub fn status(&self) -> StatusCode {
        match self {
            Self::ReadOnly { .. } => StatusCode::FORBIDDEN,
            Self::Missing { .. } => StatusCode::GONE,
            Self::Conflict { .. } => StatusCode::CONFLICT,
            Self::NotRepresentable { .. } => StatusCode::UNPROCESSABLE_ENTITY,
            Self::FidelityRefused { .. } => StatusCode::UNPROCESSABLE_ENTITY,
            Self::UnsupportedFormat { refusal } => refusal.status(),
            Self::RevokeFailed { .. } => StatusCode::CONFLICT,
            Self::RegenerateFailed { .. } => StatusCode::BAD_GATEWAY,
            Self::WriteFailed { .. } => StatusCode::BAD_GATEWAY,
        }
    }

    /// The object the refused write named. Never a path the caller did not
    /// already send or open, so echoing it leaks nothing new.
    pub fn target(&self) -> (&str, &str) {
        match self {
            Self::ReadOnly { bucket, key }
            | Self::Missing { bucket, key }
            | Self::Conflict { bucket, key, .. }
            | Self::NotRepresentable { bucket, key, .. }
            | Self::FidelityRefused { bucket, key, .. }
            | Self::RevokeFailed { bucket, key }
            | Self::RegenerateFailed { bucket, key }
            | Self::WriteFailed { bucket, key } => (bucket, key),
            Self::UnsupportedFormat { refusal } => (refusal.bucket.as_str(), refusal.key.as_str()),
        }
    }

    /// JSON error body. Pure: the same value is asserted in tests.
    pub fn body(&self) -> Value {
        if let Self::UnsupportedFormat { refusal } = self {
            // The format gate builds its own typed body (#3269).
            return refusal.body();
        }
        let (bucket, key) = self.target();
        let mut body = json!({
            "error": self.message(),
            "code": self.code(),
            "target": { "bucket": bucket, "path": key },
        });
        if let Self::Conflict {
            expected, current, ..
        } = self
        {
            body["expected_version"] = json!(expected);
            body["current_version"] = json!(current);
            body["retry_with"] = json!({ "overwrite": true });
        }
        if let Self::NotRepresentable { extension, .. } = self {
            body["extension"] = json!(extension);
        }
        if let Self::FidelityRefused { report, .. } = self {
            body["docx_patch"] = json!(report);
        }
        body
    }

    /// Sentence shown in the editor status region. Machine-built, so it stays
    /// in English like the other office codes; the UI maps the code.
    pub fn message(&self) -> &'static str {
        match self {
            Self::ReadOnly { .. } => "This file is read-only for you in Drive",
            Self::Missing { .. } => "The Drive file no longer exists",
            Self::Conflict { .. } => "The Drive file changed since you opened it",
            Self::NotRepresentable { .. } => "Docs can only write back .docx and .html files",
            Self::FidelityRefused { .. } => {
                "The file's formatting could not be preserved, so it was not written back"
            }
            Self::UnsupportedFormat { .. } => {
                "The file is not a DOCX package, so it was not written back"
            }
            Self::RevokeFailed { .. } => "The file's public links could not be revoked",
            Self::RegenerateFailed { .. } => "The document could not be rebuilt from the text",
            Self::WriteFailed { .. } => "The Drive file could not be written",
        }
    }

    /// HTTP response for an axum handler.
    pub fn into_response(self) -> (StatusCode, Json<Value>) {
        let status = self.status();
        (status, Json(self.body()))
    }
}
