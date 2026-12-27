//! Shared native/WASM rule for resolving one tracked text revision (#4830).
//!
//! The resolver is pure: it receives the marked runs of one paragraph, a byte
//! selection in the markup concatenation, and either a view request
//! (original/final/markup) or a single accept/reject decision for one revision
//! identity. It returns the ordered retained runs with their marks, dropped
//! revision IDs and the pending neighbours that remain untouched.

pub const MAX_TEXT_REVISION_BYTES: usize = 1 << 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RevisionKind {
    Insert,
    Delete,
}

impl RevisionKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Insert => "insert",
            Self::Delete => "delete",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "insert" => Some(Self::Insert),
            "delete" => Some(Self::Delete),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RevisionDecision {
    Accept,
    Reject,
}

impl RevisionDecision {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Accept => "accept",
            Self::Reject => "reject",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "accept" => Some(Self::Accept),
            "reject" => Some(Self::Reject),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RevisionView {
    Original,
    Final,
    Markup,
}

impl RevisionView {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Original => "original",
            Self::Final => "final",
            Self::Markup => "markup",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "original" => Some(Self::Original),
            "final" => Some(Self::Final),
            "markup" => Some(Self::Markup),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RevisionMark {
    pub kind: RevisionKind,
    pub id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkedRun {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub protected: bool,
    pub mark: Option<RevisionMark>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolveAction {
    View(RevisionView),
    Decide {
        kind: RevisionKind,
        revision_id: String,
        decision: RevisionDecision,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolveRevisionRequest {
    pub runs: Vec<MarkedRun>,
    pub selection_start: usize,
    pub selection_end: usize,
    pub action: ResolveAction,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedRun {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub protected: bool,
    pub mark: Option<RevisionMark>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolveRevisionResult {
    pub runs: Vec<ResolvedRun>,
    pub original_text: String,
    pub final_text: String,
    pub dropped_revisions: Vec<String>,
    pub pending_revisions: Vec<String>,
}

impl ResolveRevisionResult {
    pub fn text(&self) -> String {
        let mut out = String::new();
        for run in &self.runs {
            out.push_str(&run.text);
        }
        out
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RevisionError {
    InvalidEncoding,
    InvalidView,
    InvalidDecision,
    InvalidSelection,
    SelectionOutOfRange,
    SelectionProtectedField,
    RevisionNotFound,
    TooLarge,
}

impl RevisionError {
    pub fn code(self) -> &'static str {
        match self {
            Self::InvalidEncoding => "invalid-encoding",
            Self::InvalidView => "invalid-view",
            Self::InvalidDecision => "invalid-decision",
            Self::InvalidSelection => "invalid-selection",
            Self::SelectionOutOfRange => "selection-out-of-range",
            Self::SelectionProtectedField => "selection-protected-field",
            Self::RevisionNotFound => "revision-not-found",
            Self::TooLarge => "too-large",
        }
    }
}

fn keep_text(kind: RevisionKind, decision: RevisionDecision) -> bool {
    matches!(
        (kind, decision),
        (RevisionKind::Insert, RevisionDecision::Accept)
            | (RevisionKind::Delete, RevisionDecision::Reject)
    )
}

/// Single shared decision rule for one tracked text revision.
pub fn resolve_text_revision(
    request: &ResolveRevisionRequest,
) -> Result<ResolveRevisionResult, RevisionError> {
    let total: usize = request
        .runs
        .iter()
        .fold(0usize, |sum, run| sum.saturating_add(run.text.len()));
    if total > MAX_TEXT_REVISION_BYTES {
        return Err(RevisionError::TooLarge);
    }
    if request.selection_start > request.selection_end || request.selection_end > total {
        return Err(RevisionError::SelectionOutOfRange);
    }
    let all_text = request.runs.iter().map(|run| run.text.as_str()).collect::<String>();
    if !all_text.is_char_boundary(request.selection_start)
        || !all_text.is_char_boundary(request.selection_end)
    {
        return Err(RevisionError::InvalidSelection);
    }

    let mut original_text = String::new();
    let mut final_text = String::new();
    let mut pending_revisions: Vec<String> = Vec::new();
    let mut cursor = 0usize;
    for run in &request.runs {
        let start = cursor;
        cursor += run.text.len();
        if let Some(mark) = &run.mark {
            if !pending_revisions.contains(&mark.id) {
                pending_revisions.push(mark.id.clone());
            }
        }
        match run.mark.as_ref().map(|mark| mark.kind) {
            Some(RevisionKind::Delete) => {
                original_text.push_str(&run.text);
            }
            Some(RevisionKind::Insert) => {
                final_text.push_str(&run.text);
            }
            None => {
                original_text.push_str(&run.text);
                final_text.push_str(&run.text);
            }
        }
        if run.protected {
            let overlaps = if request.selection_start == request.selection_end {
                start < request.selection_start && request.selection_start < cursor
            } else {
                request.selection_start < cursor && request.selection_end > start
            };
            if overlaps {
                return Err(RevisionError::SelectionProtectedField);
            }
        }
    }

    let mut runs: Vec<ResolvedRun> = Vec::new();
    let mut dropped_revisions = Vec::new();
    match &request.action {
        ResolveAction::View(view) => {
            for run in &request.runs {
                let keep = match (view, run.mark.as_ref().map(|mark| mark.kind)) {
                    (RevisionView::Markup, _) | (_, None) => true,
                    (RevisionView::Original, Some(RevisionKind::Delete)) => true,
                    (RevisionView::Final, Some(RevisionKind::Insert)) => true,
                    _ => false,
                };
                if keep {
                    runs.push(ResolvedRun {
                        text: run.text.clone(),
                        bold: run.bold,
                        italic: run.italic,
                        underline: run.underline,
                        protected: run.protected,
                        mark: run.mark.clone(),
                    });
                }
            }
        }
        ResolveAction::Decide {
            kind,
            revision_id,
            decision,
        } => {
            let exists = request
                .runs
                .iter()
                .any(|run| run.mark.as_ref().is_some_and(|mark| {
                    mark.id.as_str() == revision_id.as_str() && mark.kind == *kind
                }));
            if !exists {
                return Err(RevisionError::RevisionNotFound);
            }
            let keep = keep_text(*kind, *decision);
            for run in &request.runs {
                let target = run
                    .mark
                    .as_ref()
                    .is_some_and(|mark| mark.id.as_str() == revision_id.as_str() && mark.kind == *kind);
                if target {
                    if keep {
                        runs.push(ResolvedRun {
                            text: run.text.clone(),
                            bold: run.bold,
                            italic: run.italic,
                            underline: run.underline,
                            protected: run.protected,
                            mark: None,
                        });
                    }
                    continue;
                }
                runs.push(ResolvedRun {
                    text: run.text.clone(),
                    bold: run.bold,
                    italic: run.italic,
                    underline: run.underline,
                    protected: run.protected,
                    mark: run.mark.clone(),
                });
            }
            dropped_revisions.push(revision_id.clone());
            pending_revisions.retain(|id| id != revision_id);
        }
    }

    Ok(ResolveRevisionResult {
        runs,
        original_text,
        final_text,
        dropped_revisions,
        pending_revisions,
    })
}

pub use crate::text_revision_codec::{
    decode_resolve_request, decode_resolve_result, encode_resolve_error, encode_resolve_request,
    encode_resolve_result,
};

#[cfg(test)]
#[path = "text_revision_tests.rs"]
mod tests;
