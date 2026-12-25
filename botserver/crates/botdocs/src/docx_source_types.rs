//! #3264 — the typed vocabulary of a DOCX package write.
//!
//! Split from `storage_docx_source` to keep both files inside the project size
//! limit; `storage_docx_source` re-exports every name here, so call sites keep
//! their original paths.

use crate::docx_patch::DocxPatchReport;

/// How faithfully the bytes handed back to the caller represent the document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocxFidelity {
    /// The stored package was patched, so styles, numbering, headers/footers,
    /// tables and images came through untouched.
    Preserved,
    /// No usable stored package, so the DOCX was rebuilt from the flattened
    /// HTML model — anything the HTML model cannot express is lost.
    Regenerated,
    /// A stored package existed but could not be patched safely (#3263), so the
    /// DOCX was rebuilt from the flattened HTML model. The accompanying
    /// [`DocxPatchReport`] carries the typed warning that explains why.
    Degraded,
}

impl DocxFidelity {
    /// Value used in logs and in the `x-gb-docx-fidelity` export header.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Preserved => "preserved",
            Self::Regenerated => "regenerated",
            Self::Degraded => "degraded",
        }
    }
}

/// #3264 — whether a caller permits rebuilding a document from the flattened
/// HTML model when the stored package cannot be patched.
///
/// The default is [`Self::Refuse`]: per #2044 item 4 a merge that fails must
/// never quietly rebuild, because a rebuild drops styles, numbering,
/// headers/footers, tables, images and comments that the HTML model cannot
/// express. A caller asks for [`Self::Allow`] explicitly (`allow_regenerate`)
/// and then owns the loss; the fidelity says `degraded`, never `preserved`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DocxRegenerate {
    /// No bytes are produced when the stored package cannot be patched.
    #[default]
    Refuse,
    /// Rebuild from the flattened model and report the typed reason.
    Allow,
}

impl DocxRegenerate {
    pub fn allows(self) -> bool {
        matches!(self, Self::Allow)
    }
}

impl From<bool> for DocxRegenerate {
    fn from(allow: bool) -> Self {
        if allow {
            Self::Allow
        } else {
            Self::Refuse
        }
    }
}

/// Why [`bytes_with_fidelity_from`] produced no bytes.
///
/// Nothing is written when this is returned: the stored package stays
/// byte-for-byte as it was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocxSourceError {
    /// A stored package exists but the patch was refused; the report carries
    /// the typed warning (paragraph drift, an unpatchable paragraph, or a
    /// package that cannot be read at all).
    Refused(DocxPatchReport),
    /// Rebuilding from HTML failed.
    Rebuild(String),
    /// The produced package could not be written beside the document. Nothing
    /// was regenerated in its place.
    Store(String),
}

impl DocxSourceError {
    /// Stable machine code for the save response and logs.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Refused(_) => "docx_patch_refused",
            Self::Rebuild(_) => "docx_rebuild_failed",
            Self::Store(_) => "docx_package_store_failed",
        }
    }

    /// The patch report behind the refusal (empty for a rebuild failure).
    pub fn report(&self) -> DocxPatchReport {
        match self {
            Self::Refused(report) => report.clone(),
            Self::Rebuild(_) | Self::Store(_) => DocxPatchReport::default(),
        }
    }
}

impl std::fmt::Display for DocxSourceError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Refused(report) => {
                write!(formatter, "{} ({})", self.code(), report.warning_codes())
            }
            // Diagnostic text for logs only, never sent to a client.
            Self::Rebuild(detail) | Self::Store(detail) => {
                write!(formatter, "{}: {detail}", self.code())
            }
        }
    }
}

/// Existing callers thread a plain `String`; the code stays available through
/// [`DocxSourceError::code`] at the place that builds the response.
impl From<DocxSourceError> for String {
    fn from(error: DocxSourceError) -> Self {
        error.to_string()
    }
}

/// One produced package plus how faithful it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocxBytes {
    pub bytes: Vec<u8>,
    pub fidelity: DocxFidelity,
    pub patch: DocxPatchReport,
}

/// #3264 — what a save did with the package kept beside the document. Unlike
/// [`DocxFidelity`] this also names the "nothing written" case, because a save
/// that keeps the Docs copy may still leave the package untouched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocxPackage {
    /// The package was returned untouched or patched in place.
    Preserved(DocxPatchReport),
    /// A fresh package was built from the flattened model. `reason` names the
    /// typed refusal the caller overrode (None when no package existed). For a
    /// rebuild of an existing package `key` is the distinct `.regenerated.docx`
    /// copy and `source_key` names the untouched stored package.
    Regenerated {
        report: DocxPatchReport,
        reason: Option<String>,
        key: String,
        source_key: Option<String>,
    },
    /// The patch failed and no rebuild was allowed: the package at `key` is
    /// byte-for-byte untouched and the Docs HTML holds the edit.
    NotWritten {
        key: String,
        code: String,
        report: DocxPatchReport,
    },
}

impl DocxPackage {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Preserved(_) => "preserved",
            Self::Regenerated { .. } => "regenerated",
            Self::NotWritten { .. } => "not_written",
        }
    }
}
