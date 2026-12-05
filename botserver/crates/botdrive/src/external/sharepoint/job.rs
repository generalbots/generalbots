//! Pieces both SharePoint transfer runners share (#3144).
//!
//! The import runner (list → CSV) and the export runner (CSV → list) answer the
//! same questions: which columns travel, what the ledger key of this list is,
//! and how a per-row status is reported without copying cell content into the
//! job row. Keeping those answers here is what makes the two directions one
//! contract instead of two dialects.

use super::columns::auto_mapping;
use super::csv_io::cell_from_json;
use super::types::{ColumnInfo, ColumnMapping, ListRow, MappingError, MappingReason};
use serde_json::{json, Value};

/// Per-item report entries kept for the poll response.
pub const MAX_REPORT_ENTRIES: usize = 200;
/// Pages one row job may read.
pub const MAX_ROW_PAGES: u32 = 60;
/// Rows per Graph page while walking a list.
pub const ROW_PAGE_SIZE: u32 = 200;

/// Ledger destination for one list. The row ledger is keyed by it so two lists
/// of the same site never share an idempotency record.
pub fn destination_tag(site_id: &str, list_id: &str) -> String {
    format!("{site_id}/{list_id}")
}

/// A per-row report entry: id, status and a short code. Never a value.
pub fn entry(id: &str, status: &str, detail: &str) -> Value {
    json!({ "remote_id": id, "status": status, "detail": detail })
}

/// Append an entry while the report stays bounded.
pub fn push_entry(report: &mut Vec<Value>, entry: Value) {
    if report.len() < MAX_REPORT_ENTRIES {
        report.push(entry);
    }
}

/// Resolve the mapping: the caller's own when supplied, otherwise one derived
/// from headers that name an internal or display name. The result is always
/// validated against the live columns.
pub fn resolve_mappings(
    columns: &[ColumnInfo],
    requested: &[ColumnMapping],
    headers: &[String],
) -> Result<Vec<ColumnMapping>, Vec<MappingError>> {
    let mappings = if requested.is_empty() {
        auto_mapping(headers, columns)
    } else {
        requested.to_vec()
    };
    if mappings.is_empty() {
        return Err(vec![MappingError::new(
            "mapping",
            MappingReason::RequiredMissing,
        )]);
    }
    super::columns::validate_mapping(columns, &mappings)
}

/// Columns a list exports to CSV: everything Graph does not hide. Read-only
/// columns are included because they are data the operator wants to see.
pub fn export_columns(columns: &[ColumnInfo]) -> Vec<ColumnInfo> {
    columns
        .iter()
        .filter(|column| !column.hidden)
        .cloned()
        .collect()
}

/// Header row for a list export: the internal name is the stable identity a
/// later import maps back.
pub fn export_headers(columns: &[ColumnInfo]) -> Vec<String> {
    columns
        .iter()
        .map(|column| column.internal_name.clone())
        .collect()
}

/// One row as CSV cells, in the same order as [`export_headers`].
pub fn export_cells(columns: &[ColumnInfo], row: &ListRow) -> Vec<String> {
    columns
        .iter()
        .map(|column| {
            row.fields
                .get(&column.internal_name)
                .map(cell_from_json)
                .unwrap_or_default()
        })
        .collect()
}
