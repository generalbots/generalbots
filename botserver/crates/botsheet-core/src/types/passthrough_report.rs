//! Save-time passthrough report (#3265).
//!
//! The xlsx Preserve path patches the retained package instead of rebuilding it,
//! so a save only has to touch the cells the caller actually changed. This module
//! is the vocabulary that says what happened: how many modelled cells were left
//! verbatim (`cells_preserved`), how many were re-emitted (`cells_reemitted`) and
//! which parts could not be carried forward (`PassthroughWarning`).
//!
//! The report is deliberately typed: a part the patcher cannot keep is named by
//! code + part + cell reference, so a degraded save is visible in the response
//! and in the export headers instead of being silently normalized.

use serde::{Deserialize, Serialize};

/// Why a part of the source package could not be carried forward verbatim.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PassthroughWarningCode {
    /// The worksheet part a model sheet binds to is missing, so its cells could
    /// not be patched; the part list is left as-is and the save continues.
    WorksheetNotPatched,
    /// An edited cell was an inline rich-text cell: the runs are not modelled,
    /// so the replacement carries the flattened text only.
    RichTextFlattened,
    /// An edited formula replaced a shared/array/data-table formula, so its
    /// structure attributes (`t`, `si`, `ref`) could not be kept.
    FormulaStructureLost,
}

impl PassthroughWarningCode {
    /// Stable machine-readable label (response message, export headers, logs).
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::WorksheetNotPatched => "worksheet_not_patched",
            Self::RichTextFlattened => "rich_text_flattened",
            Self::FormulaStructureLost => "formula_structure_lost",
        }
    }
}

/// One typed degradation of the passthrough save.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PassthroughWarning {
    pub code: PassthroughWarningCode,
    /// Zip part the warning is about (`xl/worksheets/sheet1.xml`, …).
    pub part: String,
    /// Cell reference in A1 notation, when the warning is cell-scoped.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub reference: String,
    /// Human explanation for the log/response.
    pub detail: String,
}

/// What a passthrough save did with the modelled cells.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PassthroughReport {
    /// Worksheet parts that were patched from the model.
    pub sheets_patched: usize,
    /// Modelled cells whose `<c>` element was byte-identical to the source and
    /// was therefore left untouched.
    pub cells_preserved: usize,
    /// Modelled cells whose `<c>` element was rebuilt (changed or new).
    pub cells_reemitted: usize,
    /// Parts/characteristics that could not be preserved verbatim.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<PassthroughWarning>,
}

impl PassthroughReport {
    /// An empty report: nothing modelled, nothing patched.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Records one patched worksheet part.
    pub fn patched_sheet(&mut self) {
        self.sheets_patched = self.sheets_patched.saturating_add(1);
    }

    /// Records one cell kept byte-identical to the source.
    pub fn preserve_cell(&mut self) {
        self.cells_preserved = self.cells_preserved.saturating_add(1);
    }

    /// Records one cell rebuilt because the model changed it.
    pub fn reemit_cell(&mut self) {
        self.cells_reemitted = self.cells_reemitted.saturating_add(1);
    }

    /// Records a typed degradation. Repeats are kept: each one names a distinct
    /// cell or part, which is what the caller needs to see.
    pub fn warn(
        &mut self,
        code: PassthroughWarningCode,
        part: &str,
        reference: &str,
        detail: &str,
    ) {
        self.warnings.push(PassthroughWarning {
            code,
            part: part.to_string(),
            reference: reference.to_string(),
            detail: detail.to_string(),
        });
    }

    /// True when the save degraded a part instead of preserving it.
    #[must_use]
    pub fn is_degraded(&self) -> bool {
        !self.warnings.is_empty()
    }

    /// True when no cell was modelled at all (a metadata-only save).
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.cells_preserved == 0 && self.cells_reemitted == 0 && self.warnings.is_empty()
    }

    /// Compact machine-readable summary for the save message / export headers.
    ///
    /// ASCII only: the value travels in an HTTP header.
    #[must_use]
    pub fn summary(&self) -> String {
        format!(
            "cells preserved={} re-emitted={} warnings={}",
            self.cells_preserved,
            self.cells_reemitted,
            self.warnings.len()
        )
    }

    /// Warning codes, comma-separated (empty when nothing degraded).
    #[must_use]
    pub fn warning_codes(&self) -> String {
        let mut codes: Vec<&str> = Vec::new();
        for warning in &self.warnings {
            let code = warning.code.as_str();
            if !codes.contains(&code) {
                codes.push(code);
            }
        }
        codes.join(",")
    }

    /// The ` — cells preserved=N re-emitted=M warnings=W (codes)` suffix a save
    /// response appends to its message, so every save path names the same
    /// counters (#3265).
    #[must_use]
    pub fn message_suffix(&self) -> String {
        let mut suffix = format!(" — {}", self.summary());
        if self.is_degraded() {
            suffix.push_str(" (");
            suffix.push_str(&self.warning_codes());
            suffix.push(')');
        }
        suffix
    }
}

/// What `save_sheet_to_drive` did besides persisting the JSON working copy.
///
/// A plain struct (not `Result`/`Option`) so existing callers that only care
/// about success keep compiling while the save handler can read the report.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SheetSaveOutcome {
    /// Present when the Preserve path patched the retained package.
    pub passthrough: Option<PassthroughReport>,
    /// State of the write-back to the opened Drive file (#3272): `no_target`
    /// when there is no source, `ok` when the file holds the edits,
    /// `pending_retry` when the model is saved and a bounded retry is owed, and
    /// `failed` when the write gave up for this save.
    pub write_back: crate::state::SaveBackState,
}

impl SheetSaveOutcome {
    /// Wraps the report of a preserve save.
    #[must_use]
    pub fn preserved(report: PassthroughReport) -> Self {
        Self {
            passthrough: Some(report),
            write_back: crate::state::SaveBackState::NoTarget,
        }
    }

    /// Attaches the write-back outcome of this save.
    #[must_use]
    pub fn with_write_back(mut self, write_back: crate::state::SaveBackState) -> Self {
        self.write_back = write_back;
        self
    }

    /// The report summary, when the package was patched.
    #[must_use]
    pub fn summary(&self) -> Option<String> {
        self.passthrough.as_ref().map(PassthroughReport::summary)
    }
}
