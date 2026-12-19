use super::*;
use std::sync::Mutex as StdMutex;

/// Deterministic isolated store used by the #4273 durability tests. It mirrors
/// the production `project_snapshots` contract: one JSON payload per
/// organization, conditional revision upsert, atomic multi-row commit and
/// serialized payload bytes. Failures can be injected before or during commit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InjectedFailure {
    BeforeCommit,
    DuringCommit,
    TransientBeforeCommit,
}

#[derive(Debug, Clone)]
pub(crate) struct WriteRecord {
    pub org_ids: Vec<Uuid>,
    pub revision: u64,
    pub bytes: usize,
}

#[derive(Debug, Clone)]
struct StoredOrg {
    revision: u64,
    payload: serde_json::Value,
}

struct StoreState {
    rows: HashMap<Uuid, StoredOrg>,
    failures: Vec<InjectedFailure>,
    writes: Vec<WriteRecord>,
    write_attempts: usize,
    last_written_bytes: usize,
}

pub(crate) struct TestSnapshotStore {
    state: StdMutex<StoreState>,
}

impl Default for TestSnapshotStore {
    fn default() -> Self {
        Self::new()
    }
}

impl TestSnapshotStore {
    pub(crate) fn new() -> Self {
        Self {
            state: StdMutex::new(StoreState {
                rows: HashMap::new(),
                failures: Vec::new(),
                writes: Vec::new(),
                write_attempts: 0,
                last_written_bytes: 0,
            }),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, StoreState> {
        match self.state.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    pub(crate) fn fail_next(&self, failure: InjectedFailure) {
        self.lock().failures.push(failure);
    }

    pub(crate) fn writes(&self) -> Vec<WriteRecord> {
        self.lock().writes.clone()
    }

    pub(crate) fn write_attempts(&self) -> usize {
        self.lock().write_attempts
    }

    pub(crate) fn last_written_bytes(&self) -> usize {
        self.lock().last_written_bytes
    }

    pub(crate) fn snapshot_revision(&self, org_id: Uuid) -> Option<u64> {
        self.lock().rows.get(&org_id).map(|row| row.revision)
    }

    pub(crate) fn load_rows(&self) -> Vec<(Uuid, serde_json::Value)> {
        let state = self.lock();
        let mut rows: Vec<(Uuid, serde_json::Value)> = state
            .rows
            .iter()
            .map(|(org_id, row)| (*org_id, row.payload.clone()))
            .collect();
        rows.sort_by_key(|(org_id, _)| org_id.to_string());
        rows
    }

    /// Same conditional upsert + single transaction semantics as
    /// `ProjectService::write_org_rows`: serialization and minor validation
    /// happen before commit, every row is staged, and an older revision can
    /// never replace a newer stored snapshot.
    pub(crate) fn write_org_rows(
        &self,
        grouped: HashMap<Uuid, (u64, OrgSnapshot)>,
    ) -> Result<(), ProjectStoreError> {
        let mut prepared = Vec::with_capacity(grouped.len());
        let mut total_bytes = 0usize;
        let mut org_ids: Vec<Uuid> = grouped.keys().copied().collect();
        org_ids.sort_by_key(|org_id| org_id.to_string());
        for (org_id, (revision, snap)) in grouped {
            let payload = serde_json::to_value(&snap).map_err(|error| {
                ProjectStoreError::Storage(format!("snapshot serialization failed: {error}"))
            })?;
            let bytes = serde_json::to_vec(&payload)
                .map_err(|error| {
                    ProjectStoreError::Storage(format!("snapshot serialization failed: {error}"))
                })?
                .len();
            total_bytes = total_bytes.saturating_add(bytes);
            prepared.push((org_id, revision, payload));
        }
        let mut state = self.lock();
        state.write_attempts += 1;
        let failure = state.failures.first().copied();
        if let Some(failure) = failure {
            state.failures.remove(0);
        }
        match failure {
            Some(InjectedFailure::BeforeCommit) => {
                return Err(ProjectStoreError::Storage(
                    "injected failure before commit".to_string(),
                ));
            }
            Some(InjectedFailure::TransientBeforeCommit) => {
                return Err(ProjectStoreError::TransientStorage(
                    "injected connection failure before commit".to_string(),
                ));
            }
            Some(InjectedFailure::DuringCommit) | None => {}
        }
        let mut staged = state.rows.clone();
        let mut max_revision = 0u64;
        for (org_id, revision, payload) in prepared {
            if let Some(existing) = staged.get(&org_id) {
                if existing.revision >= revision {
                    return Err(ProjectStoreError::StaleSnapshot {
                        org_id,
                        attempted: revision,
                        actual: existing.revision,
                    });
                }
            }
            max_revision = max_revision.max(revision);
            staged.insert(
                org_id,
                StoredOrg {
                    revision,
                    payload,
                },
            );
        }
        if failure == Some(InjectedFailure::DuringCommit) {
            return Err(ProjectStoreError::Storage(
                "injected SQL failure during commit; transaction rolled back".to_string(),
            ));
        }
        state.rows = staged;
        state.last_written_bytes = total_bytes;
        state.writes.push(WriteRecord {
            org_ids,
            revision: max_revision,
            bytes: total_bytes,
        });
        Ok(())
    }
}
