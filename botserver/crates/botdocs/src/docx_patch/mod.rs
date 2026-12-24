//! #3263 — patch only the DOCX paragraphs whose text actually changed.
//!
//! A save used to rebuild the text of every `<w:p>` in `word/document.xml` from
//! the editor's flattened paragraph list: the whole paragraph was written into
//! its first text run and every later run was emptied, so one edited sentence
//! flattened the run formatting of the entire document. This module diffs the
//! model paragraphs against the package and touches only the dirty ones:
//!
//! * an untouched paragraph is not spliced at all — its bytes (runs, `rPr`,
//!   `pPr`, numbering, bookmarks, comment anchors, fields, `w:ins`/`w:del`)
//!   come through verbatim;
//! * a changed paragraph is patched at run level: the common prefix and suffix
//!   of the old and new text stay in their own runs (with their `rPr`), only
//!   the runs covering the changed middle receive new text;
//! * paragraphs nested in a textbox (`w:txbxContent`) are indexed separately
//!   instead of being merged into their host paragraph, so body text can never
//!   land in a textbox;
//! * a paragraph list that does not line up with the package, or a dirty
//!   paragraph with no patchable run, is refused with a typed
//!   [`DocxPatchWarning`] — never regenerated positionally.
//!
//! [`DocxPatchReport`] counts what was preserved and what was re-emitted, so
//! the save response and the export headers can say it.

use serde::{Deserialize, Serialize};

mod finish;
mod package;
mod runs;
mod scan;
mod story_patch;
mod table_attrs;
mod table_cells;
mod table_edit;
mod table_scan;
mod table_xml;
mod tables;

pub(crate) use scan::{own_content, scan_paragraphs, ParagraphSpan};
pub(crate) use package::read_styles_xml;
pub use story_patch::{patch_story_paragraph, StoryPatchError};

use crate::docx_fidelity::{
    parse_source_paragraph, parse_source_paragraph_with_styles, StyleTable,
};
use finish::finish_patch;
use package::read_document_part;
use runs::{paragraph_splices, paragraph_text};
use scan::{normalise, paragraph_model_text};

/// The part a text patch rewrites; every other part is copied verbatim.
pub const DOCUMENT_PART: &str = "word/document.xml";

/// How many paragraphs were left untouched and how many were re-emitted.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocxPatchReport {
    /// Paragraphs whose bytes were not touched at all.
    pub preserved: usize,
    /// Paragraphs whose text changed and that were patched at run level.
    pub re_emitted: usize,
    /// Typed reasons a paragraph (or the whole patch) could not be applied.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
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
    SourceReadFailed { detail: String },
    /// #4255 — the source package for an imported document is missing from
    /// storage while its source history marker still exists.
    SourceMissing { detail: String },
    /// #4256/#4257 — applying the text edit would detach protected review,
    /// field, bookmark or note markup, so the package is refused untouched.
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

/// Patch `model_paragraphs` into the stored package.
///
/// The untouched package is returned byte for byte when no paragraph changed,
/// so an "all preserved" save is not even re-compressed.
pub fn patch_docx(
    original: &[u8],
    model_paragraphs: &[String],
) -> Result<DocxPatchOutcome, DocxPatchError> {
    let xml = read_document_part(original)?;
    let (patched, report) = patch_document_xml(&xml, model_paragraphs);
    finish_patch(original, xml, patched, report)
}

/// Patch the text of `model_paragraphs` into `original`, using `content_html`
/// to detect table edits that the paragraph patcher cannot apply (#4210).
///
/// An unsupported table style or empty-row/cell edit is refused with a typed
/// [`DocxPatchWarning`]; the stored package is then left byte-for-byte
/// untouched instead of silently losing the edit. Untouched tables keep their
/// `w:tblPr`/`w:tblStyle` and empty rows/cells when a paragraph edit is
/// applied.
pub fn patch_docx_with_content(
    original: &[u8],
    model_paragraphs: &[String],
    content_html: &str,
) -> Result<DocxPatchOutcome, DocxPatchError> {
    let xml = read_document_part(original)?;
    let (_, header_zone, footer_zone) =
        crate::storage_docx_hf::extract_header_footer_zones(content_html);
    if header_zone.is_some() || footer_zone.is_some() {
        // #4258 — a stored package may have per-section, first/even and linked
        // header/footer parts; a single global editor zone cannot replace them.
        return Ok(DocxPatchOutcome {
            report: crate::docx_fidelity::attach_unsupported_display(
                DocxPatchReport::refused(DocxPatchWarning::PreservationConflict {
                    detail: "header/footer zones cannot be applied to a stored package; original section headers/footers are preserved".to_string(),
                }),
                &xml,
                DOCUMENT_PART,
            ),
            bytes: None,
        });
    }
    // The editor HTML is generated from the package; compare its table
    // markup against the same package re-imported, so imported styles/empty
    // rows are accepted and real style/structure edits are refused.
    let baseline_html = if xml.contains("<w:tbl")
        || content_html.to_ascii_lowercase().contains("<table")
    {
        crate::storage_docx::convert_docx_to_html(original).ok()
    } else {
        None
    };
    let styles_xml = read_styles_xml(original);
    let style_table = styles_xml.as_deref().map(StyleTable::from_xml);
    let (patched, report) = patch_document_xml_core(
        &xml,
        model_paragraphs,
        Some(content_html),
        baseline_html.as_deref(),
        style_table.as_ref(),
    );
    let report = crate::docx_fidelity::attach_unsupported_display(report, &xml, DOCUMENT_PART);
    finish_patch(original, xml, patched, report)
}

/// Patch the model paragraphs into a single `word/document.xml` string.
///
/// `None` means the document was refused; the report carries the reason. Pure
/// so the paragraph contract is testable without a ZIP package.
pub(crate) fn patch_document_xml(
    xml: &str,
    model_paragraphs: &[String],
) -> (Option<String>, DocxPatchReport) {
    patch_document_xml_with_content(xml, model_paragraphs, None)
}

/// Same as [`patch_document_xml`], with optional editor HTML whose table
/// structure/style edits are checked before any paragraph splice (#4210).
pub(crate) fn patch_document_xml_with_content(
    xml: &str,
    model_paragraphs: &[String],
    content_html: Option<&str>,
) -> (Option<String>, DocxPatchReport) {
    let (patched, report) =
        patch_document_xml_core(xml, model_paragraphs, content_html, None, None);
    (patched, crate::docx_fidelity::attach_unsupported_display(report, xml, DOCUMENT_PART))
}

fn patch_document_xml_core(
    xml: &str,
    model_paragraphs: &[String],
    content_html: Option<&str>,
    baseline_html: Option<&str>,
    styles: Option<&StyleTable>,
) -> (Option<String>, DocxPatchReport) {
    let table_plan = if let Some(html) = content_html {
        match tables::plan_table_edits(xml, html, baseline_html) {
            Ok(plan) => plan,
            Err(warning) => return (None, DocxPatchReport::refused(warning)),
        }
    } else {
        tables::TableEditPlan::default()
    };
    let tables::TableEditPlan {
        splices: table_splices,
        blank_paragraph_starts,
        skip_paragraph_starts,
        cleared_paragraphs,
    } = table_plan;
    let spans = scan_paragraphs(xml);
    let mut targets: Vec<usize> = Vec::new();
    let mut source_texts: Vec<String> = Vec::new();
    let mut visible_texts: Vec<String> = Vec::new();
    for index in 0..spans.len() {
        // Alignment uses the same text the editor model holds, so a paragraph
        // with no patchable run (an unusual namespace prefix, `m:t` text) is
        // still counted and can be reported instead of silently skipped.
        let span = &spans[index];
        if skip_paragraph_starts.contains(&span.start) {
            continue;
        }
        let visible = paragraph_model_text(xml, &spans, index);
        let blank_cell_target = blank_paragraph_starts.contains(&span.start);
        if visible.trim().is_empty() && !blank_cell_target {
            continue;
        }
        targets.push(index);
        source_texts.push(paragraph_text(xml, &spans, index));
        visible_texts.push(visible);
    }

    let mut report = DocxPatchReport::default();
    if targets.len() != model_paragraphs.len() {
        report
            .warnings
            .push(DocxPatchWarning::ParagraphCountDrift {
                source: targets.len(),
                model: model_paragraphs.len(),
            });
        return (None, report);
    }

    let rich_paragraphs = content_html.map(crate::docx_fidelity::parse_editor_paragraphs);
    let rich_paragraphs = rich_paragraphs
        .as_ref()
        .filter(|rich| rich.len() == model_paragraphs.len());
    report.re_emitted = cleared_paragraphs;
    let mut splices: Vec<runs::Splice> = table_splices;
    for (slot, index) in targets.iter().enumerate() {
        let span = &spans[*index];
        let new_text: &str = if let Some(rich) = rich_paragraphs
            .and_then(|items| items.get(slot))
            .filter(|rich| normalise(&rich.text) == normalise(model_paragraphs[slot].as_str()))
        {
            let source = match styles {
                Some(table) => parse_source_paragraph_with_styles(
                    xml, span.start, span.end, table,
                ),
                None => parse_source_paragraph(xml, span.start, span.end),
            };
            // Exact semantic comparison: text (including runs of spaces and
            // non-breaking spaces) plus the effective inline style. Normalised
            // text is only for locating the edit in the legacy plain path.
            if source.display_text == rich.text && source.styles == rich.styles {
                report.preserved += 1;
                continue;
            }
            if source.runs.is_empty()
                && source.display_text.is_empty()
                && blank_paragraph_starts.contains(&span.start)
            {
                let plain = rich
                    .styles
                    .iter()
                    .all(|style| *style == crate::docx_fidelity::CharStyle::default());
                if !plain || rich.text.is_empty() {
                    report
                        .warnings
                        .push(DocxPatchWarning::UnpatchableParagraph { paragraph: slot });
                    return (None, report);
                }
                if let Some(splice) =
                    table_cells::blank_paragraph_splice(xml, span.start, span.end, &rich.text)
                {
                    splices.push(runs::Splice {
                        start: splice.start,
                        end: splice.end,
                        replacement: splice.replacement,
                    });
                    report.re_emitted += 1;
                    continue;
                }
                report
                    .warnings
                    .push(DocxPatchWarning::UnpatchableParagraph { paragraph: slot });
                return (None, report);
            }
            if source.runs.is_empty() || source.has_special_tokens {
                // A formatting-only or spacing-only delta cannot be expressed
                // through plain `w:t` splices without guessing; refuse instead
                // of reporting the edit as preserved.
                report
                    .warnings
                    .push(DocxPatchWarning::UnpatchableParagraph { paragraph: slot });
                return (None, report);
            }
            match crate::docx_fidelity::patch_rich_paragraph(xml, &source, rich) {
                crate::docx_fidelity::RichPatchResult::Splices(found) if !found.is_empty() => {
                    for item in found {
                        splices.push(runs::Splice {
                            start: item.start,
                            end: item.end,
                            replacement: item.replacement,
                        });
                    }
                    report.re_emitted += 1;
                    continue;
                }
                crate::docx_fidelity::RichPatchResult::Splices(_)
                | crate::docx_fidelity::RichPatchResult::Refuse
                | crate::docx_fidelity::RichPatchResult::Fallback => {
                    report
                        .warnings
                        .push(DocxPatchWarning::UnpatchableParagraph { paragraph: slot });
                    return (None, report);
                }
            }
        } else {
            model_paragraphs[slot].as_str()
        };
        let source_text = &source_texts[slot];
        if source_text.is_empty() {
            // No `w:t` run to write: only a no-op is safe here.
            if normalise(&visible_texts[slot]) == normalise(new_text) {
                report.preserved += 1;
                continue;
            }
            report
                .warnings
                .push(DocxPatchWarning::UnpatchableParagraph { paragraph: slot });
            return (None, report);
        }
        if normalise(source_text) == normalise(new_text) {
            report.preserved += 1;
            continue;
        }
        // A manual line break (`w:br`) or a tab has no `w:t` text, so the raw run
        // text cannot match the editor model, which holds them as whitespace.
        // The visible text is the same key without them: an untouched paragraph
        // keeps its bytes instead of being re-emitted (#3811).
        if normalise(&visible_texts[slot]) == normalise(new_text) {
            if let Err(detail) =
                crate::docx_fidelity::validate_text_edit_allowed(
                    xml,
                    span.start,
                    span.end,
                    source_text,
                    new_text,
                )
            {
                report
                    .warnings
                    .push(DocxPatchWarning::PreservationConflict { detail });
                return (None, report);
            }
            if source_text == new_text && rich_paragraphs.is_some() {
                report.preserved += 1;
                continue;
            }
            report.preserved += 1;
            continue;
        }
        if let Err(detail) = crate::docx_fidelity::validate_text_edit_allowed(
            xml,
            span.start,
            span.end,
            source_text,
            new_text,
        ) {
            report
                .warnings
                .push(DocxPatchWarning::PreservationConflict { detail });
            return (None, report);
        }
        match paragraph_splices(xml, &spans, *index, new_text) {
            Some(found) => {
                splices.extend(found);
                report.re_emitted += 1;
            }
            None => {
                report
                    .warnings
                    .push(DocxPatchWarning::UnpatchableParagraph { paragraph: slot });
                return (None, report);
            }
        }
    }

    let mut result = xml.to_string();
    splices.sort_by(|a, b| b.start.cmp(&a.start));
    for splice in splices {
        result.replace_range(splice.start..splice.end, &splice.replacement);
    }
    if result != xml {
        if let Err(detail) = crate::docx_fidelity::validate_document_preservation(xml, &result) {
            report
                .warnings
                .push(DocxPatchWarning::PreservationConflict { detail });
            return (None, report);
        }
    }
    (Some(result), report)
}

#[cfg(test)]
#[path = "../docx_patch_tests.rs"]
mod tests;
#[cfg(test)]
#[path = "../docx_patch_table_tests.rs"]
mod table_tests;
#[cfg(test)]
#[path = "../docx_patch_rich_tests.rs"]
mod rich_tests;
#[cfg(test)]
#[path = "../docx_patch_package_tests.rs"]
mod package_tests;
#[cfg(test)]
#[path = "../docx_patch_bold_tests.rs"]
mod bold_tests;
#[cfg(test)]
#[path = "../docx_patch_table_blank_tests.rs"]
mod table_blank_tests;
#[cfg(test)]
#[path = "../docx_patch_warning_code_tests.rs"]
mod warning_code_tests;
#[cfg(test)]
#[path = "../docx_patch_story_tests.rs"]
mod story_tests;
