//! The repeatable dry run. It reads the legacy source and the saved map, then
//! reports counts, duplicates, rejects, unsupported tables and one checksum per
//! table. It writes nothing to the target and nothing back to the source.

use std::collections::BTreeMap;

use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::inventory::InventoryReport;
use super::map::{Decision, MigrationMap};
use super::source::{ScanRequest, ScanResult, TableSnapshot, XrmConnector, XrmError};

/// One table line of the dry run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DryRunTable {
    pub table: String,
    pub area: String,
    pub decision: String,
    pub source_rows: u64,
    pub target_rows: u64,
    pub duplicate_rows: u64,
    pub checksum: String,
    pub archive_only: bool,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// Aggregate counters; only these reach the report header.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DryRunCounts {
    pub tables: u64,
    pub rows: u64,
    pub target_rows: u64,
    pub duplicates: u64,
    pub rejects: u64,
    pub unsupported: u64,
    pub archive_only: u64,
}

/// The persisted dry-run report.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DryRunReport {
    pub snapshot_id: String,
    pub map_version: i32,
    pub generated_at: String,
    pub source: String,
    pub go: bool,
    pub counts: DryRunCounts,
    pub tables: Vec<DryRunTable>,
    pub checksums: BTreeMap<String, String>,
}

/// Execute a dry run against the connector. The scan is one read-only
/// transaction; the summary is a pure function shared with the tests.
pub async fn build(
    connector: &XrmConnector,
    inventory: &InventoryReport,
    map: &MigrationMap,
) -> Result<DryRunReport, XrmError> {
    let requests: Vec<ScanRequest> = inventory
        .tables
        .iter()
        .map(|table| ScanRequest {
            table: table.table.clone(),
            natural_key: natural_key(map, table),
        })
        .collect();
    let scans = connector.scan(requests).await?;
    Ok(summarize(inventory, map, &scans))
}

fn natural_key(map: &MigrationMap, table: &TableSnapshot) -> Option<String> {
    map.entry(&table.table)
        .and_then(|entry| entry.natural_key.clone())
        .filter(|key| !key.is_empty())
}

/// Pure summary: no I/O, so the fixture test can assert exact numbers.
pub fn summarize(
    inventory: &InventoryReport,
    map: &MigrationMap,
    scans: &[ScanResult],
) -> DryRunReport {
    let by_table: BTreeMap<&str, &ScanResult> = scans
        .iter()
        .map(|scan| (scan.table.as_str(), scan))
        .collect();
    let mut tables = Vec::new();
    let mut counts = DryRunCounts {
        tables: 0,
        rows: 0,
        target_rows: 0,
        duplicates: 0,
        rejects: 0,
        unsupported: 0,
        archive_only: 0,
    };
    let mut checksums = BTreeMap::new();

    for source in &inventory.tables {
        let scan = by_table.get(source.table.as_str());
        let entry = map.entry(&source.table);
        let decision = entry
            .map(|entry| entry.decision)
            .unwrap_or(Decision::Unmatched);
        let checksum = scan
            .map(|scan| scan.checksum.clone())
            .unwrap_or_else(|| source.checksum.clone());
        let rows = scan.map(|scan| scan.rows).unwrap_or(source.source_rows);
        let duplicates = if decision == Decision::Map {
            scan.map(|scan| scan.duplicate_rows).unwrap_or(0)
        } else {
            0
        };
        let (status, target_rows, reason) = status_of(decision, rows, source);

        counts.tables += 1;
        counts.rows += rows;
        counts.target_rows += target_rows;
        counts.duplicates += duplicates;
        counts.rejects += if status == "rejected" { rows } else { 0 };
        if source.archive_only {
            counts.archive_only += 1;
            counts.unsupported += rows;
        }
        checksums.insert(source.table.clone(), checksum.clone());
        tables.push(DryRunTable {
            table: source.table.clone(),
            area: source.area.clone(),
            decision: decision.as_str().to_string(),
            source_rows: rows,
            target_rows,
            duplicate_rows: duplicates,
            checksum,
            archive_only: source.archive_only,
            status: status.to_string(),
            reason,
        });
    }
    tables.sort_by(|a, b| a.table.cmp(&b.table));

    DryRunReport {
        snapshot_id: inventory.snapshot_id.clone(),
        map_version: map.version,
        generated_at: Utc::now().to_rfc3339(),
        source: "legacy-xrm".to_string(),
        go: counts.rejects == 0 && counts.duplicates == 0,
        counts,
        tables,
        checksums,
    }
}

fn status_of(
    decision: Decision,
    rows: u64,
    source: &TableSnapshot,
) -> (&'static str, u64, Option<String>) {
    match decision {
        Decision::Map if !source.archive_only => ("ok", rows, None),
        Decision::Archive => ("archived", 0, source.reason.clone()),
        Decision::Skip => ("skipped", 0, source.reason.clone()),
        Decision::Reject => ("rejected", 0, Some("table rejected by the operator".into())),
        _ => ("rejected", 0, Some("no mapping decision".into())),
    }
}

pub fn to_json(report: &DryRunReport) -> Value {
    json!({
        "snapshot_id": report.snapshot_id,
        "map_version": report.map_version,
        "generated_at": report.generated_at,
        "source": report.source,
        "go": report.go,
        "counts": &report.counts,
        "tables": &report.tables,
        "checksums": &report.checksums,
    })
}

/// Counters in the column shape `migration_runs.counts` expects.
pub fn counts_json(report: &DryRunReport) -> Value {
    json!({
        "tables": report.counts.tables,
        "rows": report.counts.rows,
        "target_rows": report.counts.target_rows,
        "duplicates": report.counts.duplicates,
        "rejects": report.counts.rejects,
        "unsupported": report.counts.unsupported,
        "archive_only": report.counts.archive_only,
        "go": report.go,
    })
}
