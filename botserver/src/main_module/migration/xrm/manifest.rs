//! The decommission manifest: the only export that says, per legacy table,
//! what was migrated, what was archived and what the checksum was. It contains
//! counts, checksums, table names and short reasons — never a row value, an
//! e-mail or a phone number. Free text is additionally passed through DLP.

use serde_json::{json, Value};
use uuid::Uuid;

use botsecurity_core::dlp::ScanDirection;

use super::dryrun::DryRunReport;
use super::inventory::InventoryReport;
use super::map::{Decision, MigrationMap};
use super::store::{sha256_json, CutoverRow};

/// Build the manifest document (JSON) and its SHA-256.
pub async fn build(
    job_id: Uuid,
    inventory: &InventoryReport,
    map: &MigrationMap,
    dryrun: Option<&DryRunReport>,
    cutover: &CutoverRow,
) -> Value {
    let mut rows = Vec::new();
    let mut totals = json!({
        "tables": 0,
        "source_rows": 0,
        "target_rows": 0,
        "archived_tables": 0,
        "rejected_tables": 0,
    });
    let mut source_rows_total = 0u64;
    let mut target_rows_total = 0u64;
    let mut archived = 0u64;
    let mut rejected = 0u64;

    for table in &inventory.tables {
        let entry = map.entry(&table.table);
        let decision = entry
            .map(|entry| entry.decision)
            .unwrap_or(Decision::Unmatched);
        let target_rows = if decision == Decision::Map && !table.archive_only {
            table.source_rows
        } else {
            0
        };
        let dry = dryrun.and_then(|run| run.tables.iter().find(|row| row.table == table.table));
        let reason = dry
            .and_then(|row| row.reason.clone())
            .or_else(|| table.reason.clone());
        let reason = match reason {
            Some(reason) => Some(redact(&reason).await),
            None => None,
        };
        let checksum = dry
            .map(|row| row.checksum.clone())
            .unwrap_or_else(|| table.checksum.clone());
        rows.push(json!({
            "table": &table.table,
            "area": &table.area,
            "source_rows": table.source_rows,
            "target_rows": target_rows,
            "checksum": checksum,
            "archive_only": table.archive_only,
            "decision": decision.as_str(),
            "reason": reason,
        }));
        source_rows_total += table.source_rows;
        target_rows_total += target_rows;
        if decision == Decision::Archive || table.archive_only {
            archived += 1;
        }
        if decision == Decision::Reject || decision == Decision::Unmatched {
            rejected += 1;
        }
    }
    rows.sort_by(|a, b| {
        a.get("table")
            .and_then(Value::as_str)
            .cmp(&b.get("table").and_then(Value::as_str))
    });

    totals["tables"] = json!(rows.len());
    totals["source_rows"] = json!(source_rows_total);
    totals["target_rows"] = json!(target_rows_total);
    totals["archived_tables"] = json!(archived);
    totals["rejected_tables"] = json!(rejected);

    let mut manifest = json!({
        "job_id": job_id,
        "snapshot_id": inventory.snapshot_id,
        "generated_at": chrono::Utc::now().to_rfc3339(),
        "source": "legacy-xrm",
        "map_version": map.version,
        "cutover_state": cutover.state,
        "tables": rows,
        "totals": totals,
    });
    let sha = sha256_json(&manifest);
    if let Value::Object(ref mut object) = manifest {
        object.insert("manifest_sha256".into(), Value::String(sha));
    }
    manifest
}

/// CSV rendering of the same manifest. Cells are quoted; free text is already
/// redacted by [`build`].
pub fn to_csv(manifest: &Value) -> String {
    let mut out =
        String::from("table,area,source_rows,target_rows,checksum,archive_only,decision,reason\n");
    let empty = Vec::new();
    let rows = manifest
        .get("tables")
        .and_then(Value::as_array)
        .unwrap_or(&empty);
    for row in rows {
        let cells = [
            text(row, "table"),
            text(row, "area"),
            number(row, "source_rows"),
            number(row, "target_rows"),
            text(row, "checksum"),
            row.get("archive_only")
                .and_then(Value::as_bool)
                .unwrap_or(false)
                .to_string(),
            text(row, "decision"),
            text(row, "reason"),
        ];
        out.push_str(&cells.map(csv_cell).join(","));
        out.push('\n');
    }
    out
}

fn text(row: &Value, key: &str) -> String {
    row.get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

fn number(row: &Value, key: &str) -> String {
    row.get(key)
        .and_then(Value::as_u64)
        .unwrap_or(0)
        .to_string()
}

fn csv_cell(value: String) -> String {
    format!("\"{}\"", value.replace('"', "\"\""))
}

/// DLP is advisory here (a scanner that cannot start returns the input), so the
/// manifest additionally never serializes a source row value.
async fn redact(value: &str) -> String {
    let redacted = botsecurity_core::dlp::redact_text(value, ScanDirection::Outbound, None).await;
    mask_contacts(&redacted)
}

/// Belt-and-braces mask for the deterministic unit fixture: whatever the DLP
/// scanner is configured to do, an e-mail token or a long digit run never
/// reaches the manifest.
fn mask_contacts(value: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    for token in value.split_whitespace() {
        let digits = token.chars().filter(char::is_ascii_digit).count();
        if token.contains('@') || digits >= 7 {
            out.push("[redacted]".to_string());
        } else {
            out.push(token.to_string());
        }
    }
    out.join(" ")
}
