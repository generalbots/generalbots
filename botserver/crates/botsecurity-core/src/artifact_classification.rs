//! Document classification for derived Office artifacts (#3718).
//!
//! A preview, thumbnail, search excerpt, attachment, version or export is a
//! *derived* artifact: it is produced from an Office document but has its own
//! audience, expiry and cleanup rule. The source classification is the only
//! authority. This module is pure (no Drive, HTTP, clock or global state), so
//! the same rules run in the UI projection, the service handler and the
//! background job that emits the artifact.
//!
//! Fail-closed contract:
//!
//! * a source with no classification is [`ClassificationError::Missing`];
//! * an unrecognised level is [`ClassificationError::UnknownLevel`];
//! * an unauthored label on a confidential/restricted source is refused rather
//!   than replaced by a convenient default;
//! * a hosted preview past its expiry is refused, and a temporary export with
//!   no expiry is refused;
//! * an export requires *both* the caller's export permission and an explicit
//!   source policy that authorises export.
//!
//! The artifact metadata carries only classifier fields: no document content,
//! no recipient address, no token and no raw storage path. Downstream jobs can
//! copy it into audit details without leaking sensitive bytes.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[path = "artifact_classification_ooxml.rs"]
mod ooxml;
#[path = "artifact_classification_parse.rs"]
mod parse;
#[path = "artifact_classification_rules.rs"]
mod rules;

pub use ooxml::{read_ooxml_classification, stamp_ooxml_classification};
pub use rules::{evaluate, ArtifactDecision, ArtifactDenial, ArtifactGrant, ArtifactKind, ArtifactMetadata};


/// Stable refusal/marker codes. Clients branch on these, never on prose.
pub mod codes {
    pub const MISSING: &str = "classification_missing";
    pub const UNKNOWN: &str = "classification_unknown";
    pub const INVALID: &str = "classification_invalid";
    pub const LABEL_REQUIRED: &str = "classification_label_missing";
    pub const VIEW_DENIED: &str = "artifact_view_denied";
    pub const PREVIEW_EXPIRED: &str = "artifact_preview_expired";
    pub const EXPORT_DENIED: &str = "artifact_export_denied";
    pub const EXPORT_POLICY_DENIED: &str = "artifact_export_policy_denied";
    pub const PRINT_DENIED: &str = "artifact_print_denied";
    pub const RESHARE_DENIED: &str = "artifact_reshare_denied";
    pub const DOWNLOAD_DENIED: &str = "artifact_download_denied";
    pub const SEARCH_EXCERPT_DENIED: &str = "artifact_search_excerpt_denied";
    pub const EXPIRY_MISSING: &str = "artifact_expiry_missing";
    pub const WATERMARK_DROPPED: &str = "artifact_watermark_dropped";
}

/// Sensitivity of the source document.
///
/// The spelling mirrors the Sheets enterprise policy (`public`, `internal`,
/// `confidential`, `restricted`) so one wire shape serves every Office editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ClassificationLevel {
    Public,
    Internal,
    Confidential,
    Restricted,
}

impl ClassificationLevel {
    /// Parse a stored/wire label, case-insensitively.
    ///
    /// `unclassified` maps to [`Self::Public`] only when it is an *explicit*
    /// authored value. An absent value never reaches this function: that is
    /// [`ClassificationError::Missing`], not an implicit public default.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        let normalised = value.trim().to_ascii_lowercase().replace(['_', '-'], " ");
        match normalised.as_str() {
            "public" | "unclassified" | "open" | "shareable" => Some(Self::Public),
            "internal" | "general" | "company" | "company internal" => Some(Self::Internal),
            "confidential" | "private" | "secret" | "company confidential" => {
                Some(Self::Confidential)
            }
            "restricted" | "highly confidential" | "top secret" | "top secret restricted" => {
                Some(Self::Restricted)
            }
            _ => None,
        }
    }

    /// Stable wire spelling.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Public => "public",
            Self::Internal => "internal",
            Self::Confidential => "confidential",
            Self::Restricted => "restricted",
        }
    }

    /// Human label used in previews and export metadata.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Public => "Public",
            Self::Internal => "Internal",
            Self::Confidential => "Confidential",
            Self::Restricted => "Restricted",
        }
    }

    /// A host must carry an authored label for these levels; substituting the
    /// generic level name would silently discard the source's own marking.
    #[must_use]
    pub const fn requires_authored_label(self) -> bool {
        matches!(self, Self::Confidential | Self::Restricted)
    }

    /// Search excerpts strip surrounding context. Only public/internal content
    /// may be reduced to an excerpt; higher levels keep the labeled preview.
    #[must_use]
    pub const fn allows_search_excerpt(self) -> bool {
        matches!(self, Self::Public | Self::Internal)
    }

    /// True when the level must be visible on every rendered derivative.
    #[must_use]
    pub const fn is_marked(self) -> bool {
        matches!(self, Self::Confidential | Self::Restricted)
    }
}

/// A source classification and its sharing policy.
///
/// The defaults are deliberately restrictive: an export or reshare needs an
/// explicit `true`, and no expiry means no temporary artifact.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Classification {
    pub level: ClassificationLevel,
    /// Authored display label (`Company Confidential`, a tenant label, an
    /// Microsoft Information Protection label name, ...). Required for
    /// confidential/restricted sources.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Text the source policy requires on durable artifacts. `None` means the
    /// policy does not require a watermark.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub watermark: Option<String>,
    /// Explicit source policy permission to produce a durable export.
    #[serde(default)]
    pub export_authorized: bool,
    /// Explicit source policy permission to share the derivative with a named
    /// audience. A hosted preview is not a reshare.
    #[serde(default)]
    pub shareable: bool,
    /// Named audience when `shareable` is true. Empty means "no audience
    /// recorded", which is not permission to disclose to everyone.
    #[serde(default)]
    pub audience: Vec<String>,
    /// Expiry of hosted/temporary artifacts. Required for a temporary export.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<DateTime<Utc>>,
    /// Source revision the classifier read. Part of the lineage record.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_revision: Option<String>,
    /// Storage owner responsible for cleaning the derivative up.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub storage_owner: Option<String>,
    /// Cleanup rule (retention window, bucket lifecycle, ...).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cleanup_rule: Option<String>,
}

impl Classification {
    /// A minimally classified source. No export/share permission, no expiry.
    #[must_use]
    pub fn new(level: ClassificationLevel) -> Self {
        Self {
            level,
            label: None,
            watermark: None,
            export_authorized: false,
            shareable: false,
            audience: Vec::new(),
            expires_at: None,
            source_revision: None,
            storage_owner: None,
            cleanup_rule: None,
        }
    }

    /// Label a renderer must show. The authored label wins; otherwise the level
    /// name is used for public/internal sources.
    #[must_use]
    pub fn visible_label(&self) -> &str {
        self.label
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| self.level.label())
    }

    /// Text a durable artifact must stamp when the source policy requires one.
    #[must_use]
    pub fn required_watermark(&self) -> Option<&str> {
        self.watermark
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClassificationError {
    Missing,
    UnknownLevel(String),
    Invalid(&'static str),
}

impl std::fmt::Display for ClassificationError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Missing => formatter.write_str("the source document has no classification"),
            Self::UnknownLevel(value) => {
                write!(formatter, "the source classification level {value:?} is not recognised")
            }
            Self::Invalid(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for ClassificationError {}

impl ClassificationError {
    /// Stable wire code for this error.
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::Missing => codes::MISSING,
            Self::UnknownLevel(_) => codes::UNKNOWN,
            Self::Invalid(_) => codes::INVALID,
        }
    }
}

#[cfg(test)]
#[path = "artifact_classification_tests.rs"]
mod tests;
