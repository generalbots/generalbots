//! Debounced and on-demand persistence for a live sheet session (#3705).
//!
//! # Why the scheduler uses a flag instead of the handle
//! `save_handle` used to double as the "a save is already scheduled" guard.
//! The debounce task drained `dirty` and exited, but the handle stayed `Some`,
//! so `schedule_save` returned early for every later edit batch: the workbook
//! and its oplog mirror were never written again after the first quiet pause.
//! That is how a session that had accepted seq 1–6 reopened from a mirror at
//! seq 2, and how a persisted sort could be replaced by an older state after a
//! navigation. `SheetSession::save_running` is cleared by the task itself,
//! and a freshly dirty session re-arms the debounce window.
//!
//! # Why mirror writes are monotonic
//! The REST save path and the debounce task can persist concurrently. Both
//! read the current oplog, but the older read can finish its Drive PUT last.
//! `SheetSession::persist_oplog_snapshot` serialises the writes and refuses
//! a snapshot whose version is not newer than the last completed mirror, so a
//! lagging revision can never replace the highest accepted one.

use super::SheetSession;
use crate::collab_log::{load_oplog_mirror, oplog_path, OplogFile};
use crate::state::{
    save_sheet_to_drive_guarded, SheetState, SheetWriteError, SheetWritePrecondition,
};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

/// Consecutive edits within this window collapse into a single Drive write.
const DEBOUNCE: Duration = Duration::from_millis(600);

impl SheetSession {
    /// Writes a mirror snapshot only when it is newer than the durable one.
    ///
    /// The write lock makes completion order match version order; the version
    /// check then discards a snapshot captured before a newer write landed.
    pub(super) async fn persist_oplog_snapshot(
        &self,
        state: &SheetState,
        owner_id: &str,
        sheet_id: &str,
        snapshot: OplogFile,
    ) {
        let Some(drive) = state.drive.as_ref() else {
            return;
        };
        let mirror_lock = self.oplog_write.lock().await;
        if snapshot.version <= self.persisted_seq.load(Ordering::SeqCst) {
            log::debug!(
                "sheet {sheet_id} oplog mirror keeps a newer revision than {}",
                snapshot.version
            );
            drop(mirror_lock);
            return;
        }
        let body = match serde_json::to_vec(&snapshot) {
            Ok(body) => body,
            Err(e) => {
                log::warn!("sheet {sheet_id} oplog serialization failed: {e}");
                return;
            }
        };
        match drive
            .put_object(
                "gbo",
                &oplog_path(owner_id, sheet_id),
                body,
                "application/json",
            )
            .await
        {
            Ok(()) => {
                self.persisted_seq
                    .store(snapshot.version, Ordering::SeqCst);
            }
            Err(e) => log::warn!("sheet {sheet_id} oplog mirror failed: {e}"),
        }
        drop(mirror_lock);
    }

    /// Snapshots and mirrors the bounded op tail next to the workbook.
    async fn persist_oplog(&self, state: &SheetState, owner_id: &str, sheet_id: &str) {
        let snapshot = self.oplog_snapshot();
        self.persist_oplog_snapshot(state, owner_id, sheet_id, snapshot)
            .await;
    }

    /// Marks the session dirty and schedules a debounced persist. Consecutive
    /// edits within [`DEBOUNCE`] collapse into a single Drive write.
    pub fn schedule_save(self: &Arc<Self>, state: &SheetState) {
        self.dirty.store(true, Ordering::SeqCst);
        if self.save_running.swap(true, Ordering::SeqCst) {
            return;
        }
        let session = Arc::clone(self);
        let state = state.clone();
        let handle = tokio::spawn(async move {
            loop {
                tokio::time::sleep(DEBOUNCE).await;
                if !session.dirty.swap(false, Ordering::SeqCst) {
                    break;
                }
                if let Err(e) = session.persist_now(&state).await {
                    log::warn!("sheet session persist failed: {e}");
                    session.dirty.store(true, Ordering::SeqCst);
                }
            }
            session.save_running.store(false, Ordering::SeqCst);
            // An edit can land between the last `dirty` swap and this store.
            // Re-arm instead of waiting for an edit that will never come.
            if session.dirty.load(Ordering::SeqCst) && !session.deleted.load(Ordering::SeqCst) {
                SheetSession::schedule_save(&session, &state);
            }
        });
        match self.save_handle.lock() {
            Ok(mut slot) => *slot = Some(handle),
            Err(poisoned) => *poisoned.into_inner() = Some(handle),
        }
    }

    /// Writes the current state to Drive; runs the xlsx save-back hook too.
    /// Returns what the passthrough did with the modelled cells (#3265) so the
    /// plain save response can name the counters.
    ///
    /// A storage revision conflict is reported as a skip for legacy callers
    /// (the same outcome as the #3705 durable-mirror refusal) so an older
    /// snapshot never replaces a newer workbook; HTTP save paths that need the
    /// typed refusal call [`Self::persist_now_typed`] directly.
    pub async fn persist_now(
        &self,
        state: &SheetState,
    ) -> Result<crate::types::SheetSaveOutcome, String> {
        match self.persist_now_typed(state).await {
            Ok(outcome) => Ok(outcome),
            Err(SheetWriteError::Conflict { .. }) => {
                log::warn!("sheet session revision is stale; refusing a conflicting persist");
                Ok(crate::types::SheetSaveOutcome::default())
            }
            Err(error) => Err(error.to_string()),
        }
    }

    /// Version-guarded persist for HTTP save paths: a stale session snapshot
    /// reaches the caller as [`SheetWriteError::Conflict`] before any write.
    pub async fn persist_now_typed(
        &self,
        state: &SheetState,
    ) -> Result<crate::types::SheetSaveOutcome, SheetWriteError> {
        // A deleted workbook must stay deleted: a debounced save scheduled
        // before the delete used to recreate `.json` + sidecar seconds later,
        // which is why `delete` reported success while the sheet still loaded
        // (#3052).
        if self.deleted.load(Ordering::SeqCst) {
            log::debug!("sheet session persist skipped: workbook deleted");
            return Ok(crate::types::SheetSaveOutcome::default());
        }
        let _save_guard = self.save_lock.lock().await;
        if self.deleted.load(Ordering::SeqCst) {
            log::debug!("sheet session persist skipped: workbook deleted while waiting");
            return Ok(crate::types::SheetSaveOutcome::default());
        }
        let (owner, snapshot) = {
            let sheet = self.sheet.read().await;
            (sheet.owner_id.clone(), sheet.clone())
        };
        // #3705 — another worker (or a restarted process) may already hold a
        // higher accepted revision. This session then has a lagging snapshot
        // and must not write it over the newer workbook; that is the sort/
        // version regression seen on reopen. The mirror is the durable
        // revision, so consult it before every write.
        let durable = load_oplog_mirror(state, &owner, &snapshot.id)
            .await
            .version;
        if durable > self.latest_seq() {
            log::warn!(
                "sheet {} session revision {} is behind durable revision {durable}; refusing a stale persist",
                snapshot.id,
                self.latest_seq()
            );
            return Ok(crate::types::SheetSaveOutcome::default());
        }
        // A close can land while the durable revision read is in flight.
        if self.deleted.load(Ordering::SeqCst) {
            log::debug!("sheet session persist skipped: workbook deleted before write");
            return Ok(crate::types::SheetSaveOutcome::default());
        }
        let precondition = match self.persisted_version().await {
            Some(version) => SheetWritePrecondition::Match(version),
            None => SheetWritePrecondition::CreateOnly,
        };
        let (outcome, version) =
            save_sheet_to_drive_guarded(state, &owner, &snapshot, precondition).await?;
        self.set_persisted_version(version).await;
        if self.deleted.load(Ordering::SeqCst) {
            log::debug!("sheet session persist completed while the workbook was closing");
            return Ok(outcome);
        }
        // The durable oplog ships with the workbook so a restart resumes the
        // same version counter and a reconnecting client still finds its ops
        // (#3208).
        self.persist_oplog(state, &owner, &snapshot.id).await;
        Ok(outcome)
    }

    /// Stops a pending debounced save so a deleted workbook cannot be rewritten.
    pub(super) fn abort_scheduled_save(&self) {
        let mut handle = match self.save_handle.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        if let Some(handle) = handle.take() {
            handle.abort();
        }
        self.save_running.store(false, Ordering::SeqCst);
    }
}
