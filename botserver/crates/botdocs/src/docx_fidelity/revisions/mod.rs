//! Tracked text revisions in a DOCX story part (#4830).
//!
//! Pure scanning, replacement tracking and single-revision decisions over one
//! `word/document.xml` string. The native writer and the browser worker both
//! call `botooxml::text_revision::resolve_text_revision` for the decision
//! rule; this module only binds that rule to the XML wrappers, metadata and
//! preservation checks.

use botooxml::text_revision::{
    resolve_text_revision, ResolveAction, ResolveRevisionRequest, ResolvedRun,
    RevisionDecision, RevisionError as ResolverError, RevisionKind, RevisionView,
};

mod decide;
mod scan;
mod track;

pub use botooxml::text_revision::RevisionView as TextView;
pub use scan::{
    scan_paragraph_revisions, scan_part_moves, ParagraphRevisionData, RevisionSpan,
};
pub use track::next_part_id;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RevisionError {
    UnsupportedMove,
    OverlappingRevision,
    DuplicateRevisionId,
    ProtectedField,
    RevisionNotFound,
    InvalidSelection,
    InvalidReplacement,
    InvalidParagraph,
    InvalidEncoding,
    UnsupportedMarkup,
    Resolver(ResolverError),
    InvalidPackage(String),
}

impl RevisionError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::UnsupportedMove => "unsupported-move",
            Self::OverlappingRevision => "overlapping-revision",
            Self::DuplicateRevisionId => "duplicate-revision-id",
            Self::ProtectedField => "protected-field",
            Self::RevisionNotFound => "revision-not-found",
            Self::InvalidSelection => "invalid-selection",
            Self::InvalidReplacement => "invalid-replacement",
            Self::InvalidParagraph => "invalid-paragraph",
            Self::InvalidEncoding => "invalid-encoding",
            Self::UnsupportedMarkup => "unsupported-markup",
            Self::Resolver(error) => error.code(),
            Self::InvalidPackage(_) => "invalid-package",
        }
    }
}

impl From<ResolverError> for RevisionError {
    fn from(error: ResolverError) -> Self {
        Self::Resolver(error)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingRevision {
    pub part: String,
    pub paragraph: usize,
    pub revision_id: String,
    pub kind: RevisionKind,
    pub author: String,
    pub date: String,
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub markup_start: usize,
    pub markup_end: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParagraphRevisionView {
    pub index: usize,
    pub original_text: String,
    pub final_text: String,
    pub markup_text: String,
    pub runs: Vec<ResolvedRun>,
    pub revisions: Vec<PendingRevision>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RevisionDocumentView {
    pub part: String,
    pub paragraphs: Vec<ParagraphRevisionView>,
    pub original_text: String,
    pub final_text: String,
    pub pending: Vec<PendingRevision>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackReplacementRequest<'a> {
    pub part: &'a str,
    pub paragraph: usize,
    pub start: usize,
    pub end: usize,
    pub replacement: &'a str,
    pub author: &'a str,
    pub date: &'a str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecideRevisionRequest<'a> {
    pub part: &'a str,
    pub revision_id: &'a str,
    pub kind: RevisionKind,
    pub decision: RevisionDecision,
    pub selection_start: Option<usize>,
    pub selection_end: Option<usize>,
}

/// Resolves a document view (original/final/markup) with the shared rule.
pub fn document_view(
    xml: &str,
    part: &str,
    view: RevisionView,
) -> Result<RevisionDocumentView, RevisionError> {
    scan_part_moves(xml)?;
    guard_duplicate_ids(xml)?;
    let spans = crate::docx_patch::scan_paragraphs(xml);
    let mut paragraphs = Vec::new();
    let mut pending = Vec::new();
    let mut original_texts = Vec::new();
    let mut final_texts = Vec::new();
    for (index, _) in spans.iter().enumerate() {
        let data = scan_paragraph_revisions(xml, &spans, index)?;
        let result = resolve_text_revision(&ResolveRevisionRequest {
            runs: data.runs.clone(),
            selection_start: 0,
            selection_end: 0,
            action: ResolveAction::View(view),
        })?;
        let revisions = data.pending(part);
        pending.extend(revisions.clone());
        if !data.markup_text.is_empty() {
            original_texts.push(result.original_text.clone());
            final_texts.push(result.final_text.clone());
        }
        paragraphs.push(ParagraphRevisionView {
            index,
            original_text: result.original_text,
            final_text: result.final_text,
            markup_text: data.markup_text,
            runs: result.runs,
            revisions,
        });
    }
    Ok(RevisionDocumentView {
        part: part.to_string(),
        paragraphs,
        original_text: original_texts.join("\n"),
        final_text: final_texts.join("\n"),
        pending,
    })
}

/// Lists pending text revisions with metadata and per-paragraph views.
pub fn list_pending_revisions(
    xml: &str,
    part: &str,
) -> Result<RevisionDocumentView, RevisionError> {
    document_view(xml, part, RevisionView::Markup)
}

/// Tracks one replacement in a single plain run. Returns `None` only when the
/// selected text and replacement are identical (no-op keeps source bytes).
pub fn track_replacement(
    xml: &str,
    request: &TrackReplacementRequest<'_>,
) -> Result<Option<String>, RevisionError> {
    scan_part_moves(xml)?;
    guard_duplicate_ids(xml)?;
    if request.replacement.contains(['\n', '\r', '\t']) {
        return Err(RevisionError::InvalidReplacement);
    }
    let result = track::track_replacement_xml(xml, request)?;
    if let Some(staged) = result.as_deref() {
        crate::docx_fidelity::validate_review_pairing(staged)
            .map_err(|_| RevisionError::UnsupportedMarkup)?;
        guard_duplicate_ids(staged)?;
        let _ = list_pending_revisions(staged, request.part)?;
    }
    Ok(result)
}

/// Applies one accept/reject decision to one tracked text revision.
pub fn decide_revision(
    xml: &str,
    request: &DecideRevisionRequest<'_>,
) -> Result<Option<String>, RevisionError> {
    scan_part_moves(xml)?;
    guard_duplicate_ids(xml)?;
    let spans = crate::docx_patch::scan_paragraphs(xml);
    let mut target: Option<RevisionSpan> = None;
    for index in 0..spans.len() {
        let data = scan_paragraph_revisions(xml, &spans, index)?;
        let found = data
            .revision_spans
            .iter()
            .find(|span| span.revision_id == request.revision_id)
            .cloned();
        let Some(span) = found else {
            continue;
        };
        if target.is_some() {
            return Err(RevisionError::DuplicateRevisionId);
        }
        if span.kind != request.kind {
            return Err(RevisionError::RevisionNotFound);
        }
        if span.contains_field || span.unsupported {
            return Err(if span.unsupported {
                RevisionError::UnsupportedMarkup
            } else {
                RevisionError::ProtectedField
            });
        }
        let selection = match (request.selection_start, request.selection_end) {
            (Some(start), Some(end)) => (start, end),
            (None, None) => span_selection(&data, &span),
            _ => return Err(RevisionError::InvalidSelection),
        };
        resolve_text_revision(&ResolveRevisionRequest {
            runs: data.runs,
            selection_start: selection.0,
            selection_end: selection.1,
            action: ResolveAction::Decide {
                kind: request.kind,
                revision_id: request.revision_id.to_string(),
                decision: request.decision,
            },
        })?;
        target = Some(span);
        break;
    }
    let Some(span) = target else {
        return Err(RevisionError::RevisionNotFound);
    };
    let staged = decide::rewrite_decision(xml, &span, request.decision)?;
    if staged == xml {
        return Ok(None);
    }
    crate::docx_fidelity::validate_review_pairing(&staged)
        .map_err(|_| RevisionError::UnsupportedMarkup)?;
    guard_duplicate_ids(&staged)?;
    let _ = list_pending_revisions(&staged, request.part)?;
    Ok(Some(staged))
}

fn span_selection(data: &ParagraphRevisionData, span: &RevisionSpan) -> (usize, usize) {
    (
        span.markup_start.min(data.markup_text.len()),
        span.markup_end.min(data.markup_text.len()),
    )
}

fn guard_duplicate_ids(xml: &str) -> Result<(), RevisionError> {
    let mut seen = Vec::new();
    let mut pos = 0usize;
    while let Some(tag) = crate::math_omml_scan::next_tag(xml, pos) {
        pos = tag.end;
        if tag.closing || !matches!(tag.local, "ins" | "del") {
            continue;
        }
        let id = crate::math_omml_scan::tag_attr(tag.body, "w:id").unwrap_or("");
        if id.is_empty() {
            return Err(RevisionError::UnsupportedMarkup);
        }
        if seen.contains(&id.to_string()) {
            return Err(RevisionError::DuplicateRevisionId);
        }
        seen.push(id.to_string());
    }
    Ok(())
}

#[cfg(test)]
#[path = "revisions_tests.rs"]
mod tests;
