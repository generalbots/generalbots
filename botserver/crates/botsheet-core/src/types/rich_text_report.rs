//! Typed rich-text fidelity report (#3193).
//!
//! [`RichTextRun`] owns the per-run text, formatting and stable span. The
//! workbook package still carries phonetic spellings (`<rPh>`), which the model
//! does not interpret; their bytes travel on the Preserve save path.
//!
//! [`RichTextReport`] names both sets explicitly. A run whose span falls outside
//! the cell's displayed text, or whose stored span no longer lines up, is
//! reported as `missing` with a warning; the sheet still opens.

use super::core::Worksheet;
use super::fidelity::ContentFidelity;
use super::rich_text::{utf16_len, RichTextRun};
use serde::{Deserialize, Serialize};

/// A rich-text feature the fidelity report can name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RichTextFeature {
    Runs,
    Formatting,
    Spans,
    Phonetic,
}

impl RichTextFeature {
    /// Stable machine token (also the JSON enum value).
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Runs => "runs",
            Self::Formatting => "formatting",
            Self::Spans => "spans",
            Self::Phonetic => "phonetic",
        }
    }
}

/// One line of the rich-text fidelity report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RichTextFeatureEntry {
    pub feature: RichTextFeature,
    pub fidelity: ContentFidelity,
    /// How many cells (or runs) carry this feature at that fidelity.
    pub count: usize,
}

/// Typed report of what the rich-text model covers and what it does not (#3193).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RichTextReport {
    /// Cells whose value is stored as runs.
    pub cells: usize,
    /// Runs across all those cells.
    pub runs: usize,
    pub features: Vec<RichTextFeatureEntry>,
    /// Human-readable degradations (a run outside the cell text).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

impl RichTextReport {
    /// Builds the report, or `None` when the workbook has no rich-text cells.
    #[must_use]
    pub fn from_worksheets(worksheets: &[Worksheet]) -> Option<Self> {
        let mut cells = 0usize;
        let mut runs = 0usize;
        let mut spans_ok = 0usize;
        let mut spans_missing = 0usize;
        let mut warnings = Vec::new();

        for worksheet in worksheets {
            let Some(rich_text) = worksheet.rich_text.as_ref() else {
                continue;
            };
            for (cell_ref, cell_runs) in rich_text {
                if cell_runs.is_empty() {
                    continue;
                }
                cells += 1;
                runs += cell_runs.len();
                let (ok, broken) = inspect_cell(worksheet, cell_ref, cell_runs, &mut warnings);
                spans_ok += ok;
                spans_missing += broken;
            }
        }
        if cells == 0 {
            return None;
        }

        let mut features = vec![RichTextFeatureEntry {
            feature: RichTextFeature::Runs,
            fidelity: ContentFidelity::Modelled,
            count: cells,
        }];
        push(
            &mut features,
            RichTextFeature::Formatting,
            ContentFidelity::Modelled,
            formatted_count(worksheets),
        );
        push(
            &mut features,
            RichTextFeature::Spans,
            ContentFidelity::Modelled,
            spans_ok,
        );
        push(
            &mut features,
            RichTextFeature::Spans,
            ContentFidelity::Missing,
            spans_missing,
        );

        Some(Self {
            cells,
            runs,
            features,
            warnings,
        })
    }

    /// Records that the package carries phonetic runs (`<rPh>`) the model does
    /// not parse. Their bytes are preserved by the Preserve save path.
    #[must_use]
    pub fn with_phonetic(mut self, present: bool) -> Self {
        if present {
            let cells = self.cells;
            push(
                &mut self.features,
                RichTextFeature::Phonetic,
                ContentFidelity::Passthrough,
                cells,
            );
        }
        self
    }

    /// Fidelity of `feature` (the first entry when listed more than once).
    #[must_use]
    pub fn fidelity(&self, feature: RichTextFeature) -> Option<ContentFidelity> {
        self.features
            .iter()
            .find(|entry| entry.feature == feature)
            .map(|entry| entry.fidelity)
    }

    /// True when at least one run no longer lines up with the cell text.
    #[must_use]
    pub fn is_degraded(&self) -> bool {
        self.features
            .iter()
            .any(|entry| entry.fidelity == ContentFidelity::Missing)
    }

    /// True when some rich-text feature survives only as passthrough bytes.
    #[must_use]
    pub fn has_passthrough(&self) -> bool {
        self.features
            .iter()
            .any(|entry| entry.fidelity == ContentFidelity::Passthrough)
    }

    /// One-word badge for the UI: `degraded` beats `partial` beats `modelled`.
    #[must_use]
    pub fn badge(&self) -> &'static str {
        if self.is_degraded() {
            "rich_text:degraded"
        } else if self.has_passthrough() {
            "rich_text:partial"
        } else {
            "rich_text:modelled"
        }
    }

    /// Compact, log-safe summary naming modelled and passthrough features.
    #[must_use]
    pub fn summary(&self) -> String {
        format!(
            "rich_text cells={} runs={} badge={} modelled=[{}] passthrough=[{}] missing=[{}]",
            self.cells,
            self.runs,
            self.badge(),
            list(&self.features, ContentFidelity::Modelled),
            list(&self.features, ContentFidelity::Passthrough),
            list(&self.features, ContentFidelity::Missing)
        )
    }
}

/// Checks the runs of one cell against its displayed value and span sequence.
/// Returns `(consistent runs, broken runs)`; never panics on a bad span.
fn inspect_cell(
    worksheet: &Worksheet,
    cell_ref: &str,
    runs: &[RichTextRun],
    warnings: &mut Vec<String>,
) -> (usize, usize) {
    let mut expected = 0usize;
    let mut ok = 0usize;
    let mut broken = 0usize;
    for run in runs {
        if run.span_matches(expected) {
            ok += 1;
        } else {
            broken += 1;
        }
        expected += utf16_len(&run.text);
    }

    let cell_length = worksheet
        .data
        .get(cell_ref)
        .and_then(|cell| cell.value.as_deref())
        .map(utf16_len);
    match cell_length {
        Some(length) if length != expected => {
            warnings.push(format!(
                "sheet '{}' cell {cell_ref}: rich-text runs cover {expected} of {length} characters",
                worksheet.name
            ));
            (ok, runs.len())
        }
        _ if broken > 0 => {
            warnings.push(format!(
                "sheet '{}' cell {cell_ref}: {broken} run(s) have a span outside the cell text",
                worksheet.name
            ));
            (ok, broken)
        }
        _ => (ok, broken),
    }
}

fn formatted_count(worksheets: &[Worksheet]) -> usize {
    worksheets
        .iter()
        .flat_map(|worksheet| worksheet.rich_text.iter().flatten())
        .flat_map(|(_, runs)| runs.iter())
        .filter(|run| run.has_formatting())
        .count()
}

fn push(
    features: &mut Vec<RichTextFeatureEntry>,
    feature: RichTextFeature,
    fidelity: ContentFidelity,
    count: usize,
) {
    if count > 0 {
        features.push(RichTextFeatureEntry {
            feature,
            fidelity,
            count,
        });
    }
}

fn list(features: &[RichTextFeatureEntry], fidelity: ContentFidelity) -> String {
    features
        .iter()
        .filter(|entry| entry.fidelity == fidelity)
        .map(|entry| format!("{}={}", entry.feature.as_str(), entry.count))
        .collect::<Vec<_>>()
        .join(",")
}

#[cfg(test)]
#[path = "rich_text_report_tests.rs"]
mod rich_text_report_tests;
