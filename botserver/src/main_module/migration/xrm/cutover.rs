//! The hard cutover gate.
//!
//! Readiness is derived, never asserted: the document lists seven gates and a
//! job is `ready` only when every one is `ready`. Two distinct administrators
//! must approve; the database primary key and the evaluator both count distinct
//! approver ids, so one admin cannot approve twice.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::dryrun::DryRunReport;
use super::inventory::InventoryReport;
use super::map::MigrationMap;
use super::store::{Approval, CutoverRow};

pub const APPROVALS_REQUIRED: usize = 2;
pub const GATE_IDS: [&str; 7] = [
    "inventory",
    "map",
    "dryrun",
    "freeze",
    "verification",
    "rollback",
    "approvers",
];

/// One readiness row. `state` is `ready` or `blocked`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gate {
    pub id: String,
    pub state: String,
    pub evidence: String,
    pub owner: String,
}

impl Gate {
    fn ready(id: &str, evidence: impl Into<String>) -> Self {
        Self {
            id: id.to_string(),
            state: "ready".to_string(),
            evidence: evidence.into(),
            owner: "engine".to_string(),
        }
    }

    fn blocked(id: &str, evidence: impl Into<String>) -> Self {
        Self {
            id: id.to_string(),
            state: "blocked".to_string(),
            evidence: evidence.into(),
            owner: "engine".to_string(),
        }
    }

    pub fn is_ready(&self) -> bool {
        self.state == "ready"
    }
}

/// The whole cutover document returned by `GET /cutover` and by each action.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CutoverDocument {
    #[serde(default)]
    pub rollback_impact: Option<RollbackImpact>,
    pub state: String,
    pub ready: bool,
    pub gates: Vec<Gate>,
    pub approvals_required: usize,
    pub approvals: Vec<Approval>,
    pub freeze: Value,
    pub delta: Value,
    pub switch: Value,
    pub verification: Value,
    pub rollback: Value,
    pub decommission: Value,
    pub cutoff_at: Option<String>,
}

/// Read-only scope assessment. A table checksum cannot establish which side
/// changed an individual record, so live XRM reports that coverage as unknown.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RollbackImpact {
    pub cutover_at: String,
    pub assessed_at: String,
    /// Optimistic version for the confirmation request.
    pub cutover_revision: String,
    /// Stable identity for publishers, including after verification or approval.
    pub ledger_revision: String,
    pub coverage: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub observation_id: Option<uuid::Uuid>,
    pub surfaces: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) counts: Option<super::rollback_ledger::Counts>,
}

pub(super) fn check_rollback_revision(
    row: &CutoverRow,
    revision: Option<&str>,
) -> Result<(), &'static str> {
    let current = row.updated_at.to_rfc3339();
    if revision != Some(current.as_str()) {
        return Err("xrm_cutover_revision_changed");
    }
    if let Some(value) = row.rollback.get("deadline") {
        let expiry = value
            .as_str()
            .and_then(|date| chrono::DateTime::parse_from_rfc3339(date).ok())
            .ok_or("xrm_cutover_invalid_deadline")?;
        if expiry.with_timezone(&chrono::Utc) <= chrono::Utc::now() {
            return Err("xrm_cutover_recovery_expired");
        }
    }
    Ok(())
}

pub(super) fn rollback_impact(row: &CutoverRow) -> Option<RollbackImpact> {
    let cutover_at = row.switch.get("switched_at")?.as_str()?;
    let mut surfaces: Vec<String> = row
        .switch
        .get("surfaces")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|surface| matches!(*surface,
            "mail" | "identity" | "calendar" | "contacts" | "files" | "bots" | "knowledge" | "settings"))
        .map(str::to_owned)
        .collect();
    surfaces.sort_unstable();
    surfaces.dedup();
    Some(RollbackImpact {
        cutover_at: cutover_at.to_owned(),
        assessed_at: chrono::Utc::now().to_rfc3339(),
        cutover_revision: row.updated_at.to_rfc3339(),
        ledger_revision: row.switch.get("ledger_revision").and_then(Value::as_str)
            .unwrap_or(cutover_at).to_owned(),
        coverage: "unknown".into(),
        observation_id: None,
        counts: None,
        surfaces,
    })
}

/// Derive the document from the stored runs. Pure, so the test suite asserts
/// "ready only with two distinct approvals" without a database.
pub fn evaluate(
    inventory: Option<&InventoryReport>,
    map: Option<&MigrationMap>,
    dryrun: Option<&DryRunReport>,
    row: &CutoverRow,
    approvals: &[Approval],
) -> CutoverDocument {
    let mut gates = Vec::with_capacity(GATE_IDS.len());

    gates.push(match inventory {
        Some(report) if !report.tables.is_empty() => Gate::ready(
            "inventory",
            format!(
                "snapshot {} covers {} tables",
                report.snapshot_id,
                report.tables.len()
            ),
        ),
        _ => Gate::blocked("inventory", "no inventory snapshot exists for this job"),
    });

    gates.push(match map {
        Some(map) if inventory.is_some() && map.version > 0 => {
            let missing = missing_tables(inventory, map);
            let unmatched = map.unmatched();
            if missing.is_empty() && unmatched.is_empty() {
                Gate::ready(
                    "map",
                    format!("map version {} covers every table", map.version),
                )
            } else {
                Gate::blocked(
                    "map",
                    format!(
                        "{} table(s) without a decision; {} save(s) missing",
                        unmatched.len(),
                        missing.len()
                    ),
                )
            }
        }
        Some(_) => Gate::blocked("map", "the table map has never been saved"),
        None => Gate::blocked("map", "the table map has never been saved"),
    });

    gates.push(match (dryrun, inventory, map) {
        (Some(run), Some(inv), Some(map))
            if run.snapshot_id == inv.snapshot_id && run.map_version == map.version && run.go =>
        {
            Gate::ready(
                "dryrun",
                "the last dry run reported Go against this snapshot and map",
            )
        }
        (Some(_), _, _) => Gate::blocked(
            "dryrun",
            "the last dry run is stale, is not Go, or targets another snapshot/map",
        ),
        _ => Gate::blocked("dryrun", "no dry run has been executed"),
    });

    gates.push(if row.source_writable {
        Gate::blocked("freeze", "the legacy source is still writable")
    } else {
        Gate::ready(
            "freeze",
            "the legacy source is frozen (source_writable = false)",
        )
    });

    gates.push(verification_gate(row));
    gates.push(rollback_gate(row));
    gates.push(approvals_gate(approvals));

    let terminal = matches!(row.state.as_str(), "decommissioned" | "rolled_back");
    let ready = !terminal && gates.iter().all(Gate::is_ready);
    CutoverDocument {
        rollback_impact: rollback_impact(row),
        state: row.state.clone(),
        ready,
        gates,
        approvals_required: APPROVALS_REQUIRED,
        approvals: approvals.to_vec(),
        freeze: serde_json::json!({
            "state": &row.freeze_state,
            "source_writable": row.source_writable,
            "cutoff_at": row.cutoff_at.as_ref(),
        }),
        delta: row.delta.clone(),
        switch: row.switch.clone(),
        verification: row.verification.clone(),
        rollback: row.rollback.clone(),
        decommission: row.decommission.clone(),
        cutoff_at: row.cutoff_at.as_ref().map(|at| at.to_rfc3339()),
    }
}

fn missing_tables(inventory: Option<&InventoryReport>, map: &MigrationMap) -> Vec<String> {
    let Some(inventory) = inventory else {
        return Vec::new();
    };
    let mut missing: Vec<String> = inventory
        .tables
        .iter()
        .filter(|table| map.entry(&table.table).is_none())
        .map(|table| table.table.clone())
        .collect();
    missing.sort();
    missing
}

fn verification_gate(row: &CutoverRow) -> Gate {
    let status = row.verification.get("status").and_then(Value::as_str);
    let counts_match = row
        .verification
        .get("counts_match")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let checksums_match = row
        .verification
        .get("checksums_match")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if status == Some("verified") && counts_match && checksums_match {
        Gate::ready("verification", "counts and per-table checksums match")
    } else {
        Gate::blocked(
            "verification",
            "verification has not confirmed counts and checksums",
        )
    }
}

fn rollback_gate(row: &CutoverRow) -> Gate {
    let recorded = row
        .rollback
        .get("recorded_at")
        .and_then(Value::as_str)
        .is_some();
    let waived = row
        .rollback
        .get("waived")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if recorded || waived {
        Gate::ready(
            "rollback",
            "a rollback drill is recorded or explicitly waived",
        )
    } else {
        Gate::blocked(
            "rollback",
            "no rollback drill is recorded and none is waived",
        )
    }
}

fn approvals_gate(approvals: &[Approval]) -> Gate {
    let mut ids: Vec<_> = approvals
        .iter()
        .filter(|approval| approval.decision == "approved")
        .map(|approval| approval.approver_id)
        .collect();
    ids.sort();
    ids.dedup();
    if ids.len() >= APPROVALS_REQUIRED {
        Gate::ready(
            "approvers",
            format!("{} distinct administrators approved", ids.len()),
        )
    } else {
        Gate::blocked(
            "approvers",
            format!(
                "{} of {} distinct administrator approvals",
                ids.len(),
                APPROVALS_REQUIRED
            ),
        )
    }
}
