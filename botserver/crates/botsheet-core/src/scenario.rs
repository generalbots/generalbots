//! Shared, side-effect-free planning for saved scenario recalls.
//!
//! The planner is deliberately independent of the workbook storage layer so it
//! can be compiled into the native server and the browser worker.  Callers must
//! validate the returned change set and persist it as one operation.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScenarioEdit {
    pub sheet_id: String,
    pub address: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScenarioSnapshot {
    pub revision: String,
    pub cells: HashMap<(String, String), String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScenarioChange {
    pub sheet_id: String,
    pub address: String,
    pub before: String,
    pub after: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScenarioPlan {
    pub base_revision: String,
    pub changes: Vec<ScenarioChange>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScenarioPlanError {
    StaleRevision,
    MissingCell { sheet_id: String, address: String },
    ProtectedCell { sheet_id: String, address: String },
}

/// Build an all-or-nothing change set. No mutation occurs if any target is
/// stale, missing, or protected. Ordering is deterministic for native/WASM
/// parity and makes the resulting undo entry reproducible.
pub fn stage_scenario(
    snapshot: &ScenarioSnapshot,
    base_revision: &str,
    edits: &[ScenarioEdit],
    protected: &HashSet<(String, String)>,
) -> Result<ScenarioPlan, ScenarioPlanError> {
    if snapshot.revision != base_revision {
        return Err(ScenarioPlanError::StaleRevision);
    }

    let mut changes = Vec::with_capacity(edits.len());
    for edit in edits {
        let key = (edit.sheet_id.clone(), edit.address.clone());
        let Some(before) = snapshot.cells.get(&key) else {
            return Err(ScenarioPlanError::MissingCell {
                sheet_id: edit.sheet_id.clone(),
                address: edit.address.clone(),
            });
        };
        if protected.contains(&key) {
            return Err(ScenarioPlanError::ProtectedCell {
                sheet_id: edit.sheet_id.clone(),
                address: edit.address.clone(),
            });
        }
        if before != &edit.value {
            changes.push(ScenarioChange {
                sheet_id: edit.sheet_id.clone(),
                address: edit.address.clone(),
                before: before.clone(),
                after: edit.value.clone(),
            });
        }
    }
    changes.sort_by(|a, b| (&a.sheet_id, &a.address).cmp(&(&b.sheet_id, &b.address)));
    Ok(ScenarioPlan { base_revision: base_revision.to_string(), changes })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot() -> ScenarioSnapshot {
        ScenarioSnapshot {
            revision: "r1".into(),
            cells: [("sheet-1", "B2", "2"), ("sheet-1", "B3", "5")]
                .into_iter()
                .map(|(sheet, address, value)| ((sheet.into(), address.into()), value.into()))
                .collect(),
        }
    }

    #[test]
    fn stages_all_changes_without_mutating_snapshot() {
        let original = snapshot();
        let plan = stage_scenario(
            &original,
            "r1",
            &[
                ScenarioEdit { sheet_id: "sheet-1".into(), address: "B3".into(), value: "6".into() },
                ScenarioEdit { sheet_id: "sheet-1".into(), address: "B2".into(), value: "4".into() },
            ],
            &HashSet::new(),
        ).expect("valid scenario");
        assert_eq!(plan.changes[0].address, "B2");
        assert_eq!(plan.changes[1].before, "5");
        assert_eq!(original.cells[&("sheet-1".into(), "B2".into())], "2");
    }

    #[test]
    fn refuses_stale_missing_and_protected_targets_without_partial_plan() {
        let edits = [ScenarioEdit { sheet_id: "sheet-1".into(), address: "B2".into(), value: "4".into() }];
        assert_eq!(stage_scenario(&snapshot(), "r0", &edits, &HashSet::new()), Err(ScenarioPlanError::StaleRevision));
        let missing = [ScenarioEdit { sheet_id: "sheet-1".into(), address: "B4".into(), value: "6".into() }];
        assert!(matches!(stage_scenario(&snapshot(), "r1", &missing, &HashSet::new()), Err(ScenarioPlanError::MissingCell { .. })));
        let blocked = HashSet::from([("sheet-1".into(), "B2".into())]);
        assert!(matches!(stage_scenario(&snapshot(), "r1", &edits, &blocked), Err(ScenarioPlanError::ProtectedCell { .. })));
    }
}
