//! Rich-text runs for a cell (E6, #3193).
//!
//! A shared string can hold multiple `<r>` runs, each with its own
//! bold/italic/underline/colour/font/size. umya-spreadsheet flattens these to
//! a single string, so the runs are recovered from the raw `sharedStrings.xml`
//! part (see `botsheet::storage::xlsx_rich_text`) and stored here.
//!
//! Every run also carries a stable span into the cell's displayed text, so a
//! consumer can slice the plain value by run without re-parsing the package.
//! Spans are measured in UTF-16 code units — the unit Excel and the web UI use
//! for string offsets — and are relative to the concatenated run text.

use serde::{Deserialize, Serialize};

/// Half-open `[start, end)` offset of a run in the cell's displayed text,
/// measured in UTF-16 code units.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RichTextSpan {
    pub start: usize,
    pub end: usize,
}

impl RichTextSpan {
    /// Number of UTF-16 code units the run covers.
    #[must_use]
    pub fn len(self) -> usize {
        self.end.saturating_sub(self.start)
    }

    /// True when the span is empty or inverted.
    #[must_use]
    pub fn is_empty(self) -> bool {
        self.end <= self.start
    }
}

/// UTF-16 length of `text`, the unit rich-text spans are measured in.
#[must_use]
pub fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

/// Assigns the spans of `runs` in order: each run starts where the previous one
/// ended, so the concatenation of the runs equals the cell text and every span
/// is reconstructible from the model alone. Idempotent.
pub fn assign_stable_spans(runs: &mut [RichTextRun]) {
    let mut offset = 0;
    for run in runs.iter_mut() {
        let length = utf16_len(&run.text);
        run.span = Some(RichTextSpan {
            start: offset,
            end: offset + length,
        });
        offset += length;
    }
}

/// A single formatted run within a rich-text cell. Runs are ordered; their
/// concatenated `text` equals the cell's displayed value. All formatting
/// fields are optional so an unformatted run stays a bare `text`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RichTextRun {
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bold: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub italic: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub underline: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub strike: Option<bool>,
    /// Font colour as `#RRGGBB` (the OOXML `rgb` alpha byte is dropped).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<f64>,
    /// Stable `[start, end)` offset of this run in the cell's displayed text.
    /// Absent on legacy payloads imported before spans existed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<RichTextSpan>,
}

impl RichTextRun {
    /// True when the run carries any explicit font formatting.
    #[must_use]
    pub fn has_formatting(&self) -> bool {
        self.bold == Some(true)
            || self.italic == Some(true)
            || self.underline == Some(true)
            || self.strike == Some(true)
            || self.color.is_some()
            || self.font.is_some()
            || self.size.is_some()
    }

    /// True when the stored span starts at `expected_start` and matches the
    /// run's own text length. Used by the fidelity report to detect a run whose
    /// span no longer lines up with the cell text.
    #[must_use]
    pub fn span_matches(&self, expected_start: usize) -> bool {
        match self.span {
            Some(span) => span.start == expected_start && span.len() == utf16_len(&self.text),
            None => false,
        }
    }
}
