//! Sheet parsing for the goals import (#3214).
//!
//! A planning artifact is often a spreadsheet rather than a CSV. This module
//! owns the sheet part of the import contract — the request-level gate, the
//! workbook-to-CSV step and the hand-off to the existing CSV column mapper — so
//! a sheet row and a CSV row can never drift.
//!
//! The actual workbook reader is the product's sheet parser, which lives in the
//! `botsheet` crate and is therefore not a dependency of `botanalytics`. The
//! host installs it once at boot with [`install_sheet_csv_parser`]: the parser
//! receives the uploaded bytes and an optional worksheet name and returns the
//! worksheet as CSV text. `csv-from-sheet` needs no parser: a text body takes
//! the normal CSV path.

use super::import_parse_csv::parse_csv;
use super::import_types::ImportFormat;
use super::*;
use std::sync::OnceLock;

/// Longest workbook accepted here. The sheet app applies its own upload budget;
/// this early gate keeps a mistyped upload out of the parser.
pub(crate) const MAX_SHEET_BYTES: usize = 32 * 1024 * 1024;

/// Workbook bytes + optional worksheet name → the worksheet as CSV text.
pub type SheetCsvParser = fn(&[u8], Option<&str>) -> Result<String, String>;

static SHEET_CSV_PARSER: OnceLock<SheetCsvParser> = OnceLock::new();

/// Install the host's workbook reader. Idempotent: the first installation
/// wins, so a test bootstrap cannot replace the real parser.
pub fn install_sheet_csv_parser(parser: SheetCsvParser) -> bool {
    SHEET_CSV_PARSER.set(parser).is_ok()
}

fn installed_parser() -> Option<SheetCsvParser> {
    SHEET_CSV_PARSER.get().copied()
}

/// Parse a spreadsheet export. `worksheet` selects a sheet by name; absent
/// means the first one.
pub(crate) fn parse_sheet(
    bytes: &[u8],
    worksheet: Option<&str>,
) -> Result<ParsedDocument, GoalsError> {
    parse_sheet_with(installed_parser(), bytes, worksheet)
}

/// The same parse against an explicit parser (testable without a process-wide
/// install).
pub(crate) fn parse_sheet_with(
    parser: Option<SheetCsvParser>,
    bytes: &[u8],
    worksheet: Option<&str>,
) -> Result<ParsedDocument, GoalsError> {
    if bytes.is_empty() {
        return Err(GoalsError::Validation(
            "the sheet document is empty".to_string(),
        ));
    }
    if bytes.len() > MAX_SHEET_BYTES {
        return Err(GoalsError::Validation(format!(
            "the sheet document is larger than {} MiB",
            MAX_SHEET_BYTES / (1024 * 1024)
        )));
    }
    // A CSV exported from a sheet carries no workbook signature.
    if ImportFormat::from_magic(bytes).is_none() {
        return match std::str::from_utf8(bytes) {
            Ok(text) => parse_csv(text),
            Err(_) => Err(GoalsError::Validation(
                "the sheet document is neither a spreadsheet nor UTF-8 CSV".to_string(),
            )),
        };
    }
    let parser = parser.ok_or_else(|| {
        GoalsError::Validation(
            "sheet documents require the spreadsheet feature on this server".to_string(),
        )
    })?;
    let worksheet = worksheet.map(str::trim).filter(|name| !name.is_empty());
    let csv = parser(bytes, worksheet).map_err(|error| {
        GoalsError::Validation(format!("the sheet document could not be read: {error}"))
    })?;
    parse_csv(&csv)
}
