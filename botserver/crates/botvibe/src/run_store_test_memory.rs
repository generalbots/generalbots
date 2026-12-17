//! Deterministic in-memory backing for `VibeRunStore` under `#[cfg(test)]`.
//!
//! Production runs keep PostgreSQL as the durable store; crate tests cannot
//! reach a live database, so this seam records the same save/get/list history
//! calls made by the run execution path (#4336).

use crate::types::VibeRun;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use uuid::Uuid;

#[derive(Clone, Default)]
pub(crate) struct RunStoreTestMemory {
    runs: Arc<Mutex<HashMap<Uuid, VibeRun>>>,
}

impl RunStoreTestMemory {
    pub(crate) fn save(&self, run: &VibeRun) -> Result<(), String> {
        let mut runs = self
            .runs
            .lock()
            .map_err(|_| "run store: test store lock poisoned".to_string())?;
        runs.insert(run.run_id, run.clone());
        Ok(())
    }

    pub(crate) fn get(&self, run_id: Uuid) -> Option<VibeRun> {
        self.runs
            .lock()
            .ok()
            .and_then(|runs| runs.get(&run_id).cloned())
    }

    pub(crate) fn list(&self, limit: i64) -> Vec<VibeRun> {
        let mut runs: Vec<VibeRun> = self
            .runs
            .lock()
            .map(|runs| runs.values().cloned().collect())
            .unwrap_or_default();
        runs.sort_by(|left, right| right.created_at.cmp(&left.created_at));
        runs.truncate(limit.max(0) as usize);
        runs
    }
}
