//! The inventory document: every public legacy table, its row count, checksum
//! and archive-only decision. The report is counts/checksums/table names only.

use std::collections::BTreeMap;

use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

use super::source::{TableSnapshot, XrmConnector, XrmError};

/// Totals shown on the inventory panel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InventoryTotals {
    pub tables: u64,
    pub rows: u64,
    pub archive_only_tables: u64,
    pub archive_only_rows: u64,
    pub unreviewed_tables: u64,
}

/// The persisted inventory report.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InventoryReport {
    pub snapshot_id: String,
    pub generated_at: String,
    pub source: String,
    pub tables: Vec<TableSnapshot>,
    pub totals: InventoryTotals,
}

/// Scan the source and build one immutable snapshot document.
pub async fn build(connector: &XrmConnector) -> Result<InventoryReport, XrmError> {
    let mut tables = connector.inventory().await?;
    tables.sort_by(|a, b| a.table.cmp(&b.table));
    Ok(report_for(tables))
}

/// Build the report from an already-scanned table list (used by fixtures and
/// by the dry run, which reuses the snapshot).
pub fn report_for(tables: Vec<TableSnapshot>) -> InventoryReport {
    let totals = totals(&tables);
    InventoryReport {
        snapshot_id: Uuid::new_v4().to_string(),
        generated_at: Utc::now().to_rfc3339(),
        source: "legacy-xrm".to_string(),
        tables,
        totals,
    }
}

pub fn totals(tables: &[TableSnapshot]) -> InventoryTotals {
    let mut totals = InventoryTotals {
        tables: tables.len() as u64,
        rows: 0,
        archive_only_tables: 0,
        archive_only_rows: 0,
        unreviewed_tables: 0,
    };
    for table in tables {
        totals.rows += table.source_rows;
        if table.archive_only {
            totals.archive_only_tables += 1;
            totals.archive_only_rows += table.source_rows;
        }
        if table.area == "unreviewed" {
            totals.unreviewed_tables += 1;
        }
    }
    totals
}

/// Checksums keyed by table, exactly the shape persisted in `migration_runs`.
pub fn checksums(tables: &[TableSnapshot]) -> BTreeMap<String, String> {
    tables
        .iter()
        .map(|table| (table.table.clone(), table.checksum.clone()))
        .collect()
}

pub fn to_json(report: &InventoryReport) -> Value {
    json!({
        "snapshot_id": report.snapshot_id,
        "generated_at": report.generated_at,
        "source": report.source,
        "tables": &report.tables,
        "totals": &report.totals,
        "checksums": checksums(&report.tables),
    })
}
