//! Typed DOCX patch report and warning contract (#3263/#4210/#4255/#4256).

use serde::{Deserialize, Serialize};

/// How many paragraphs were left untouched and how many were re-emitted.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocxPatchReport {
    /// Paragraphs whose bytes were not touched at all.
    pub preserved: usize,
    /// Paragraphs whose text changed and that were patched at run level.
    pub re_emitted: usize,
    /// Typed reasons a paragraph (or the whole patch) could not be applied.
    #[serde(default)]
    pub warnings: Vec<DocxPatchWarning>,
    /// #4257 — cached field displays kept opaquely by the editor. Informational
    /// only: this never marks a save as refused (`warnings` carries refusals).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unsupported_display: Vec<crate::docx_fidelity::UnsupportedDisplayRecord>,
}

impl DocxPatchReport {
    /// One report for a refused patch, carrying the reason.
    pub fn refused(warning: DocxPatchWarning) -> Self {
        Self {
            preserved: 0,
            re_emitted: 0,
            warnings: vec![warning],
            unsupported_display: Vec::new(),
        }
    }

    /// Whether the patch was refused and the package left untouched.
    pub fn is_refused(&self) -> bool {
        !self.warnings.is_empty()
    }

    /// Comma-separated machine codes, for logs and the export headers.
    pub fn warning_codes(&self) -> String {
        self.warnings
            .iter()
            .map(DocxPatchWarning::code)
            .collect::<Vec<_>>()
            .join(",")
    }

    /// Machine-built sentence naming the counts; the UI shows it verbatim.
    pub fn summary(&self) -> String {
        format!(
            "{} paragraph(s) preserved, {} re-emitted",
            self.preserved, self.re_emitted
        )
    }
}

/// A typed reason a paragraph — or the whole patch — could not be applied.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "code", rename_all = "snake_case")]
pub enum DocxPatchWarning {
    /// The editor's paragraph list and the package disagree on how many
    /// paragraphs the document has. Patching by position would corrupt it.
    ParagraphCountDrift { source: usize, model: usize },
    /// The paragraph changed, but it has no `w:t` run this patch can write
    /// into without destroying something else.
    UnpatchableParagraph { paragraph: usize },
    /// #3264 — the stored package cannot be read at all, so no paragraph was
    /// patched. `detail` is the [`DocxPatchError`] code.
    PackageUnreadable { detail: String },
    /// #4210 — the editor changed a table style (classes such as
    /// `docs-tbl-style-*`, inline table/cell formatting, row or cell style).
    /// Writing only paragraph text would silently drop that edit, so the
    /// package is left untouched instead.
    TableStyleChange { table: usize },
    /// #4210 — the editor added, removed or reshaped table rows/cells,
    /// including empty ones. The paragraph patcher cannot write a structural
    /// table edit safely, so the package is left untouched instead.
    TableStructureChange { table: usize },
    /// #4255 — an imported package existed but reading it failed. The source
    /// bytes are not replaced with regenerated text.
    #[serde(rename = "docx_source_read_failed")]
    SourceReadFailed { detail: String },
    /// #4255 — the source package for an imported document is missing from
    /// storage while its source history marker still exists.
    #[serde(rename = "docx_source_missing")]
    SourceMissing { detail: String },
    /// #4256/#4257 — applying the text edit would detach protected review,
    /// field, bookmark or note markup, so the package is refused untouched.
    #[serde(rename = "docx_preservation_conflict")]
    PreservationConflict { detail: String },
}

impl DocxPatchWarning {
    pub fn code(&self) -> &'static str {
        match self {
            Self::ParagraphCountDrift { .. } => "paragraph_count_drift",
            Self::UnpatchableParagraph { .. } => "unpatchable_paragraph",
            Self::PackageUnreadable { .. } => "package_unreadable",
            Self::TableStyleChange { .. } => "table_style_change",
            Self::TableStructureChange { .. } => "table_structure_change",
            Self::SourceReadFailed { .. } => "docx_source_read_failed",
            Self::SourceMissing { .. } => "docx_source_missing",
            Self::PreservationConflict { .. } => "docx_preservation_conflict",
        }
    }
}

/// The package itself could not be read: no patch was attempted at all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocxPatchError {
    /// `original` is not a readable OPC/ZIP package.
    UnreadableArchive(String),
    /// The package has no `word/document.xml` part.
    MissingDocumentPart(String),
}

impl DocxPatchError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::UnreadableArchive(_) => "docx_archive_unreadable",
            Self::MissingDocumentPart(_) => "docx_document_part_missing",
        }
    }

    /// Diagnostic text for logs only — never sent to a client.
    pub fn detail(&self) -> &str {
        match self {
            Self::UnreadableArchive(detail) | Self::MissingDocumentPart(detail) => detail,
        }
    }
}

/// Result of one patch attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocxPatchOutcome {
    pub report: DocxPatchReport,
    /// The patched package. `None` means the patch was refused; the caller
    /// keeps the original bytes and reports [`Self::report`]'s warnings.
    pub bytes: Option<Vec<u8>>,
}

impl DocxPatchOutcome {
    /// Whether the package was patched (even if no paragraph changed).
    pub fn patched(&self) -> bool {
        self.bytes.is_some()
    }
}
