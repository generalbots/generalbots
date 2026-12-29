//! Shared, side-effect-free planning for saved scenario recalls (#4840).
//!
//! The planner is deliberately independent of the workbook storage layer and
//! of external crates so the same source compiles into the native server and
//! the browser Web Worker via `botsheet-core/scenario-wasm`. Callers must
//! validate the returned change set and persist it as one operation.

use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScenarioEdit {
    pub sheet_id: String,
    pub address: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScenarioSnapshot {
    pub revision: String,
    pub cells: HashMap<(String, String), String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScenarioChange {
    pub sheet_id: String,
    pub address: String,
    pub before: String,
    pub after: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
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

impl ScenarioPlanError {
    /// Stable machine code shared by the native API and the WASM protocol.
    pub fn code(&self) -> &'static str {
        match self {
            Self::StaleRevision => "stale-revision",
            Self::MissingCell { .. } => "missing-cell",
            Self::ProtectedCell { .. } => "protected-cell",
        }
    }

    /// Human-readable refusal detail shared by native and browser callers.
    pub fn detail(&self) -> String {
        match self {
            Self::StaleRevision => {
                "The workbook changed since this scenario was prepared.".to_string()
            }
            Self::MissingCell { sheet_id, address } => {
                format!("Cell {address} on sheet {sheet_id} is not in the snapshot.")
            }
            Self::ProtectedCell { sheet_id, address } => {
                format!("Cell {address} on sheet {sheet_id} is protected.")
            }
        }
    }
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
        assert_eq!(plan.changes[0].before, "2");
        assert_eq!(plan.changes[0].after, "4");
        assert_eq!(plan.changes[1].before, "5");
        assert_eq!(plan.changes[1].after, "6");
        assert_eq!(original.cells[&("sheet-1".into(), "B2".into())], "2");
    }

    #[test]
    fn inverse_plan_round_trips_expansion() {
        let expanded = ScenarioSnapshot {
            revision: "r2".into(),
            cells: [("sheet-1", "B2", "4"), ("sheet-1", "B3", "6")]
                .into_iter()
                .map(|(sheet, address, value)| ((sheet.into(), address.into()), value.into()))
                .collect(),
        };
        let inverse = stage_scenario(
            &expanded,
            "r2",
            &[
                ScenarioEdit { sheet_id: "sheet-1".into(), address: "B2".into(), value: "2".into() },
                ScenarioEdit { sheet_id: "sheet-1".into(), address: "B3".into(), value: "5".into() },
            ],
            &HashSet::new(),
        ).expect("inverse plan");
        assert_eq!(inverse.changes[0].before, "4");
        assert_eq!(inverse.changes[0].after, "2");
        assert_eq!(inverse.changes[1].before, "6");
        assert_eq!(inverse.changes[1].after, "5");
    }

    #[test]
    fn refuses_stale_missing_and_protected_targets_without_partial_plan() {
        let edits = [ScenarioEdit { sheet_id: "sheet-1".into(), address: "B2".into(), value: "4".into() }];
        let stale = stage_scenario(&snapshot(), "r0", &edits, &HashSet::new())
            .expect_err("stale revision is refused");
        assert_eq!(stale, ScenarioPlanError::StaleRevision);
        assert_eq!(stale.code(), "stale-revision");
        let missing = [ScenarioEdit { sheet_id: "sheet-1".into(), address: "B4".into(), value: "6".into() }];
        let missing_error = stage_scenario(&snapshot(), "r1", &missing, &HashSet::new())
            .expect_err("missing cell is refused");
        assert!(matches!(missing_error, ScenarioPlanError::MissingCell { .. }));
        assert_eq!(missing_error.code(), "missing-cell");
        let blocked = HashSet::from([("sheet-1".into(), "B3".into())]);
        let blocked_edits = [ScenarioEdit { sheet_id: "sheet-1".into(), address: "B3".into(), value: "6".into() }];
        let protected = stage_scenario(&snapshot(), "r1", &blocked_edits, &blocked)
            .expect_err("protected cell is refused");
        assert!(matches!(protected, ScenarioPlanError::ProtectedCell { .. }));
        assert_eq!(protected.code(), "protected-cell");
    }
}
