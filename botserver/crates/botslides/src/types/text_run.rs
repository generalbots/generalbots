//! Explicit run addressing carried by the editor model (#4694 S02, #4845).

use serde::{Deserialize, Serialize};

/// Selects plain `<a:r>` runs or an explicit UTF-16 range inside one modelled
/// paragraph. `paragraph` indexes the shape's non-empty model paragraphs and
/// `run` indexes the paragraph's ordinary `<a:r>` runs.
///
/// The original single-run form (`paragraph`, `run`) keeps diff inference.
/// When `end_run`, `start_utf16`, `end_utf16` and `replacement` are present the
/// planner resolves the selection across two adjacent runs by stable identity
/// instead of guessing from a minimal diff (#4845).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct TextRunSelection {
    pub paragraph: usize,
    pub run: usize,
    /// Trailing run of a cross-run selection; `None` keeps the single-run path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_run: Option<usize>,
    /// UTF-16 start offset in the paragraph text (inclusive).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_utf16: Option<usize>,
    /// UTF-16 end offset in the paragraph text (exclusive).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_utf16: Option<usize>,
    /// Replacement text inserted with the leading run style.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replacement: Option<String>,
    /// Deck revision the editor selected against; the server rejects stale
    /// selections instead of applying them to another model revision.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_revision: Option<u64>,
}

impl TextRunSelection {
    /// Legacy single-run selection used by #4694.
    pub fn single(paragraph: usize, run: usize) -> Self {
        Self {
            paragraph,
            run,
            ..Default::default()
        }
    }

    /// Explicit cross-run UTF-16 range selection (#4845).
    pub fn range(
        paragraph: usize,
        start_run: usize,
        end_run: usize,
        start_utf16: usize,
        end_utf16: usize,
        replacement: impl Into<String>,
        expected_revision: Option<u64>,
    ) -> Self {
        Self {
            paragraph,
            run: start_run,
            end_run: Some(end_run),
            start_utf16: Some(start_utf16),
            end_utf16: Some(end_utf16),
            replacement: Some(replacement.into()),
            expected_revision,
        }
    }

    /// True when the selection carries any explicit range field.
    pub fn has_range_fields(&self) -> bool {
        self.end_run.is_some()
            || self.start_utf16.is_some()
            || self.end_utf16.is_some()
            || self.replacement.is_some()
    }

    /// The complete range payload, or `None` when any field is missing.
    pub fn range_parts(&self) -> Option<(usize, usize, usize, String)> {
        Some((
            self.end_run?,
            self.start_utf16?,
            self.end_utf16?,
            self.replacement.clone()?,
        ))
    }
}
