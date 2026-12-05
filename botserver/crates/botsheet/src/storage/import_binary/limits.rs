//! Import limits and typed refusals for legacy binary workbooks (#3194).
//!
//! A `.xls`/`.xlsb` import must refuse an over-size or over-cell workbook
//! *before* it materialises a model, exactly like the OOXML path (#2530). The
//! decision is a pure function of three numbers and produces a typed value, so
//! a refusal can be asserted in a test and rendered without leaking content.

use botcore::{ImportBudget, WorkClass};
use std::fmt;

/// Hard cap on the cells materialised per worksheet. Mirrors the OOXML path
/// (#2530) so both importers fail closed at the same density.
pub const MAX_IMPORT_CELLS_PER_SHEET: usize = 250_000;
/// Cap on retained merged ranges: a corrupt `MERGEDCELLS` record must not
/// allocate an unbounded vector.
pub const MAX_MERGES_PER_SHEET: usize = 20_000;

/// The import limits, already resolved (no environment access here).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BinaryLimits {
    pub max_bytes: u64,
    pub max_rows: u64,
    pub max_cells_per_sheet: usize,
    pub max_merges_per_sheet: usize,
    /// Bound on the OLE `Workbook` stream this import will read whole.
    pub max_stream_bytes: u64,
}

impl BinaryLimits {
    /// Derives the limits from the shared Office import budget.
    #[must_use]
    pub fn from_budget(budget: ImportBudget) -> Self {
        Self {
            max_bytes: budget.max_bytes,
            max_rows: budget.max_rows,
            max_cells_per_sheet: MAX_IMPORT_CELLS_PER_SHEET,
            max_merges_per_sheet: MAX_MERGES_PER_SHEET,
            // A `.xls` stream is stored uncompressed in its container, so it is
            // the file plus sector padding; the margin absorbs that.
            max_stream_bytes: budget.max_bytes.saturating_add(1024 * 1024),
        }
    }

    /// Limits from the runtime configuration of the Sheets import class.
    #[must_use]
    pub fn from_environment() -> Self {
        Self::from_budget(crate::handlers::admission::import_budget(
            WorkClass::SheetsImport,
        ))
    }

    /// Deliberately small limits, so a refusal is reachable in a unit test.
    #[cfg(test)]
    pub(crate) fn for_tests() -> Self {
        Self {
            max_bytes: 4 * 1024 * 1024,
            max_rows: 10_000,
            max_cells_per_sheet: 1_000,
            max_merges_per_sheet: 100,
            max_stream_bytes: 8 * 1024 * 1024,
        }
    }

    /// True when an upload of `bytes` bytes is within the byte cap.
    #[must_use]
    pub fn admits_bytes(&self, bytes: u64) -> bool {
        bytes <= self.max_bytes
    }
}

/// A typed refusal: carries only sizes and a worksheet name, never content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BinaryImportError {
    /// The container could not be read at all.
    Unreadable {
        format: &'static str,
        detail: String,
    },
    /// The upload is above the byte cap of the import budget.
    TooManyBytes { bytes: u64, limit: u64 },
    /// The OLE stream is larger than this import will materialise.
    StreamTooLarge { stream: u64, limit: u64 },
    /// The workbook has more rows than the import budget allows.
    TooManyRows { rows: u64, limit: u64 },
    /// One worksheet exceeds the per-sheet cell cap.
    TooManyCells {
        sheet: String,
        retained: usize,
        limit: usize,
    },
    /// One worksheet carries more merged ranges than the cap.
    TooManyMerges {
        sheet: String,
        count: usize,
        limit: usize,
    },
}

impl BinaryImportError {
    /// Stable machine code for the import response.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::TooManyBytes { .. } | Self::StreamTooLarge { .. } => "error-file-too-large",
            Self::TooManyRows { .. } | Self::TooManyCells { .. } | Self::TooManyMerges { .. } => {
                "error-file-import-limit"
            }
            Self::Unreadable { .. } => "error-file-unreadable",
        }
    }

    /// An actionable, content-free message for the API response.
    #[must_use]
    pub fn message(&self) -> String {
        match self {
            Self::Unreadable { format, detail } => {
                format!("Failed to read .{format} workbook: {detail}")
            }
            Self::TooManyBytes { bytes, limit } => {
                format!("workbook is {bytes} bytes; the import limit is {limit} bytes")
            }
            Self::StreamTooLarge { stream, limit } => {
                format!("workbook stream is {stream} bytes; the import limit is {limit} bytes")
            }
            Self::TooManyRows { rows, limit } => {
                format!("workbook has {rows} rows; the import limit is {limit} rows")
            }
            Self::TooManyCells {
                sheet,
                retained,
                limit,
            } => format!(
                "worksheet '{sheet}' exceeds the {limit} cell import limit ({retained} cells); \
                 split the workbook or export a smaller range"
            ),
            Self::TooManyMerges {
                sheet,
                count,
                limit,
            } => format!(
                "worksheet '{sheet}' exceeds the {limit} merged-range import limit ({count} ranges)"
            ),
        }
    }
}

impl fmt::Display for BinaryImportError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message())
    }
}

impl std::error::Error for BinaryImportError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_byte_cap_is_inclusive_at_the_boundary() {
        let limits = BinaryLimits::for_tests();
        assert!(limits.admits_bytes(limits.max_bytes));
        assert!(!limits.admits_bytes(limits.max_bytes + 1));
    }

    #[test]
    fn each_refusal_has_a_stable_code_and_an_actionable_message() {
        let cells = BinaryImportError::TooManyCells {
            sheet: "Data".to_string(),
            retained: 250_000,
            limit: 250_000,
        };
        assert_eq!(cells.code(), "error-file-import-limit");
        let message = cells.message();
        assert!(message.contains("Data"), "names the sheet: {message}");
        assert!(message.contains("250000"), "names the limit: {message}");
        assert!(message.contains("split the workbook"), "says what to do");

        let bytes = BinaryImportError::TooManyBytes {
            bytes: 90,
            limit: 80,
        };
        assert_eq!(bytes.code(), "error-file-too-large");

        let unreadable = BinaryImportError::Unreadable {
            format: "xls",
            detail: "no worksheets found".to_string(),
        };
        assert_eq!(unreadable.code(), "error-file-unreadable");
        assert!(unreadable.to_string().contains("no worksheets found"));
    }

    #[test]
    fn the_stream_bound_allows_a_little_sector_padding() {
        let budget = ImportBudget::new(1_000_000, 5_000, 10);
        let limits = BinaryLimits::from_budget(budget);
        assert_eq!(limits.max_bytes, 1_000_000);
        assert_eq!(limits.max_rows, 5_000);
        assert!(
            limits.max_stream_bytes > limits.max_bytes,
            "an OLE container pads its last sector"
        );
    }
}
