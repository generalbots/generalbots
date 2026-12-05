//! CSV reading and writing for SharePoint list rows (#3144).
//!
//! A list import/export is a CSV on the General Bots side, so the caps and the
//! quoting rules live here rather than in the runner: a 200 MB upload must be
//! refused before it is parsed, and an export must quote a value containing a
//! comma exactly the way a spreadsheet expects.
//!
//! Deterministic output is a requirement, not a nicety: the same rows must
//! produce byte-identical CSV so the export can be diffed, re-read and mapped
//! again without a spurious change.

use crate::external::transfer_rules::MAX_IMPORT_ITEMS;
use serde_json::Value;

/// Largest CSV accepted for one row job.
pub const MAX_CSV_BYTES: usize = 10 * 1024 * 1024;
/// Rows one CSV may carry (also the row cap of a job).
pub const MAX_CSV_ROWS: usize = MAX_IMPORT_ITEMS;
/// Columns one CSV may carry.
pub const MAX_CSV_COLUMNS: usize = 200;
/// Longest single cell written to a list column.
pub const MAX_CELL_CHARS: usize = 32 * 1024;

/// Why a CSV could not be read or written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CsvError {
    /// The payload is above [`MAX_CSV_BYTES`].
    TooLarge,
    /// More rows than [`MAX_CSV_ROWS`].
    TooManyRows,
    /// More columns than [`MAX_CSV_COLUMNS`].
    TooManyColumns,
    /// No header row, or an empty header.
    MissingHeader,
    /// Two headers name the same column.
    DuplicateHeader,
    /// A cell carries a NUL or exceeds [`MAX_CELL_CHARS`].
    InvalidCell,
    /// The bytes are not valid CSV.
    Unreadable,
}

impl CsvError {
    /// Stable code for the API and the job report.
    pub const fn code(self) -> &'static str {
        match self {
            Self::TooLarge => "csv_too_large",
            Self::TooManyRows => "too_many_rows",
            Self::TooManyColumns => "too_many_columns",
            Self::MissingHeader => "missing_header",
            Self::DuplicateHeader => "duplicate_header",
            Self::InvalidCell => "invalid_cell",
            Self::Unreadable => "csv_unreadable",
        }
    }
}

/// A parsed CSV: one header row plus data rows of equal length.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CsvTable {
    /// Header names, in file order.
    pub headers: Vec<String>,
    /// Data rows; every row has `headers.len()` cells.
    pub rows: Vec<Vec<String>>,
}

impl CsvTable {
    /// Number of data rows.
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    /// True when the file has only a header.
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }
}

/// Parse a CSV payload, enforcing the caps before allocating a table.
pub fn parse(bytes: &[u8]) -> Result<CsvTable, CsvError> {
    if bytes.len() > MAX_CSV_BYTES {
        return Err(CsvError::TooLarge);
    }
    if bytes.is_empty() {
        return Err(CsvError::MissingHeader);
    }
    let mut reader = csv::ReaderBuilder::new()
        .flexible(true)
        .from_reader(bytes);
    let raw_headers = reader.headers().map_err(|_| CsvError::Unreadable)?;
    let mut headers: Vec<String> = Vec::new();
    for header in raw_headers {
        let header = header.trim_start_matches('\u{feff}').trim().to_string();
        if header.is_empty() {
            return Err(CsvError::MissingHeader);
        }
        if headers.iter().any(|seen| seen.eq_ignore_ascii_case(&header)) {
            return Err(CsvError::DuplicateHeader);
        }
        headers.push(header);
    }
    if headers.is_empty() {
        return Err(CsvError::MissingHeader);
    }
    if headers.len() > MAX_CSV_COLUMNS {
        return Err(CsvError::TooManyColumns);
    }
    let mut rows = Vec::new();
    for record in reader.records() {
        let record = record.map_err(|_| CsvError::Unreadable)?;
        if rows.len() >= MAX_CSV_ROWS {
            return Err(CsvError::TooManyRows);
        }
        let mut row = Vec::with_capacity(headers.len());
        for cell in record.iter() {
            if cell.contains('\u{0}') || cell.chars().count() > MAX_CELL_CHARS {
                return Err(CsvError::InvalidCell);
            }
            row.push(cell.to_string());
        }
        // A short record is padded rather than dropped: a trailing empty cell
        // is the common spreadsheet export, not a malformed row.
        row.resize(headers.len(), String::new());
        rows.push(row);
    }
    Ok(CsvTable { headers, rows })
}

/// Render a table deterministically: `\n` line endings, minimal quoting.
pub fn render(headers: &[String], rows: &[Vec<String>]) -> Result<Vec<u8>, CsvError> {
    if headers.is_empty() {
        return Err(CsvError::MissingHeader);
    }
    if headers.len() > MAX_CSV_COLUMNS {
        return Err(CsvError::TooManyColumns);
    }
    if rows.len() > MAX_CSV_ROWS {
        return Err(CsvError::TooManyRows);
    }
    let mut writer = csv::WriterBuilder::new()
        .terminator(csv::Terminator::Any(b'\n'))
        .from_writer(Vec::new());
    writer
        .write_record(headers)
        .map_err(|_| CsvError::Unreadable)?;
    for row in rows {
        let mut cells: Vec<&str> = row.iter().map(String::as_str).collect();
        cells.resize(headers.len(), "");
        writer
            .write_record(&cells)
            .map_err(|_| CsvError::Unreadable)?;
    }
    writer.flush().map_err(|_| CsvError::Unreadable)?;
    writer
        .into_inner()
        .map_err(|_| CsvError::Unreadable)
}

/// Render one list field as a CSV cell. Complex Graph values (person, lookup,
/// hyperlink) collapse to their human label so the row stays readable.
pub fn cell_from_json(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        Value::Bool(flag) => flag.to_string(),
        Value::Number(number) => number.to_string(),
        Value::Array(items) => items
            .iter()
            .map(cell_from_json)
            .filter(|cell| !cell.is_empty())
            .collect::<Vec<String>>()
            .join("; "),
        Value::Object(object) => {
            for key in ["LookupValue", "Title", "DisplayName", "Email", "Url"] {
                if let Some(text) = object.get(key).and_then(Value::as_str) {
                    return text.to_string();
                }
            }
            serde_json::to_string(value).unwrap_or_default()
        }
    }
}

/// True when a cell would exceed the column cap.
pub fn cell_too_long(value: &str) -> bool {
    value.chars().count() > MAX_CELL_CHARS
}
