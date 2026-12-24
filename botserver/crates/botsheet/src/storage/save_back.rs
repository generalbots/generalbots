//! Awaited, durable save-back to the opened Drive file (#3272).
//!
//! `save_sheet_to_drive` persists the JSON working copy and then asks this
//! writer to put the package back into the file the user opened. The upload is
//! awaited with a bounded attempt timeout, and a failure is not swallowed:
//!
//! * the typed outcome (`ok` / `pending_retry` / `failed`) travels in the save
//!   result, so the editor cannot claim "saved" while the file is stale;
//! * a transport failure keeps the model (already persisted), records a
//!   pending-write marker next to the workbook and schedules a bounded retry
//!   with exponential backoff;
//! * an attempt for an older save is dropped once a newer save for the same
//!   workbook exists, so two racing saves never leave the file with stale
//!   bytes written after the fresh ones;
//! * after a restart the marker is the only state left, so `status` (and the
//!   next save) regenerates the package from the persisted model and finishes
//!   the write.

use botsheet_core::state::{
    get_user_sheets_path,
    save_back::{PendingWriteRecord, SaveBackCode, SaveBackJournal, SaveBackPolicy, SaveBackState},
    DriveOps, SaveBackWriter, SheetSaveHook,
};
use botsheet_core::types::{PassthroughReport, SheetSaveOutcome, Spreadsheet};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use super::SaveBackTarget;

const XLSX_MIME: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";
/// Upper bound on remembered per-workbook entries; completed ones are dropped
/// first so a long-lived process cannot grow without limit.
const MAX_ENTRIES: usize = 512;

/// Revokes the public links of a key before it is overwritten
/// (GHSA-7g4m-qrx4-c49j). Injectable so the state machine can be exercised
/// without a database; production uses [`StorageLinks`].
pub(crate) trait PublicLinks: Send + Sync {
    fn revoke(&self, bucket: &str, key: &str) -> Result<(), String>;
}

struct StorageLinks;

impl PublicLinks for StorageLinks {
    fn revoke(&self, bucket: &str, key: &str) -> Result<(), String> {
        super::revoke_public_links(bucket, key)
    }
}

/// Locks a `std::sync::Mutex`, recovering the guard of a poisoned lock: the
/// maps here hold counters and clones, never a partially updated invariant.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    match mutex.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

fn sheet_key(owner_id: &str, sheet_id: &str) -> String {
    format!("{owner_id}\u{1f}{sheet_id}")
}

/// Per-workbook async locks so an attempt and its retries never upload the same
/// file at the same time.
#[derive(Default)]
struct KeyedLocks {
    inner: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
}

impl KeyedLocks {
    async fn lock(&self, key: &str) -> tokio::sync::OwnedMutexGuard<()> {
        let entry = {
            let mut map = lock(&self.inner);
            if map.len() > MAX_ENTRIES {
                map.retain(|_, lock| Arc::strong_count(lock) > 1);
            }
            Arc::clone(
                map.entry(key.to_string())
                    .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(()))),
            )
        };
        entry.lock_owned().await
    }
}

/// Last known write-back of one workbook plus the bytes source of its retry.
struct Pending {
    generation: u64,
    state: SaveBackState,
    sheet: Spreadsheet,
}

/// The package produced for one attempt.
struct Prepared {
    bucket: String,
    bytes: Vec<u8>,
    passthrough: Option<PassthroughReport>,
}

struct WriterInner {
    drive: Arc<dyn DriveOps>,
    journal: SaveBackJournal,
    links: Arc<dyn PublicLinks>,
    policy: SaveBackPolicy,
    pending: Mutex<HashMap<String, Pending>>,
    generations: Mutex<HashMap<String, u64>>,
    /// SHA-256 of the bytes this process most recently committed per workbook,
    /// so a later save can distinguish our own prior revision from a concurrent
    /// external edit (#4693).
    committed: Mutex<HashMap<String, String>>,
    locks: KeyedLocks,
}

/// The production save-back writer.
pub struct DurableSaveBack {
    inner: Arc<WriterInner>,
}

/// Creates the post-save hook used by the sheet routes.
pub fn create_save_back_hook(drive: Arc<dyn DriveOps>) -> SheetSaveHook {
    Arc::new(DurableSaveBack::new(drive))
}

impl DurableSaveBack {
    #[must_use]
    pub fn new(drive: Arc<dyn DriveOps>) -> Self {
        Self::with_parts(drive, SaveBackPolicy::default(), Arc::new(StorageLinks))
    }

    pub(super) fn with_parts(
        drive: Arc<dyn DriveOps>,
        policy: SaveBackPolicy,
        links: Arc<dyn PublicLinks>,
    ) -> Self {
        Self {
            inner: Arc::new(WriterInner {
                journal: SaveBackJournal::new(Arc::clone(&drive)),
                drive,
                links,
                policy,
                pending: Mutex::new(HashMap::new()),
                generations: Mutex::new(HashMap::new()),
                committed: Mutex::new(HashMap::new()),
                locks: KeyedLocks::default(),
            }),
        }
    }
}

impl WriterInner {
    /// Starts a new save generation for a workbook: anything owed by an older
    /// save is superseded, because the newest model is the truth.
    fn next_generation(&self, key: &str) -> u64 {
        let live: Vec<String> = lock(&self.pending).keys().cloned().collect();
        let mut map = lock(&self.generations);
        if map.len() > MAX_ENTRIES {
            map.retain(|existing, _| live.iter().any(|live| live == existing));
        }
        let next = map.get(key).copied().unwrap_or(0).saturating_add(1);
        map.insert(key.to_string(), next);
        next
    }

    fn is_current(&self, key: &str, generation: u64) -> bool {
        lock(&self.generations).get(key).copied() == Some(generation)
    }

    fn forget(&self, key: &str) {
        lock(&self.pending).remove(key);
    }

    fn remember(&self, key: &str, entry: Pending) {
        let mut map = lock(&self.pending);
        if map.len() > MAX_ENTRIES && !map.contains_key(key) {
            map.retain(|_, existing| existing.state.is_pending());
        }
        map.insert(key.to_string(), entry);
    }

    fn memory_state(&self, key: &str) -> Option<SaveBackState> {
        lock(&self.pending)
            .get(key)
            .map(|entry| entry.state.clone())
    }

    /// The snapshot a scheduled retry must write, when it is still current.
    fn current_retry(&self, key: &str, generation: u64) -> Option<Spreadsheet> {
        let map = lock(&self.pending);
        match map.get(key) {
            Some(entry) if entry.generation == generation && entry.state.is_pending() => {
                Some(entry.sheet.clone())
            }
            _ => None,
        }
    }

    fn set_state(&self, key: &str, generation: u64, state: SaveBackState) {
        let mut map = lock(&self.pending);
        if let Some(entry) = map.get_mut(key) {
            if entry.generation == generation {
                entry.state = state;
            }
        }
    }

    /// Re-authorises the source, produces the package and revokes its public
    /// links — the synchronous part of one attempt.
    fn prepare(
        &self,
        sheet: &Spreadsheet,
        target: &SaveBackTarget,
    ) -> Result<Prepared, SaveBackCode> {
        // #3173 — the working copy carries the source coordinates, which are
        // request data and carry no authority. Re-authorise them on every
        // attempt so a stale or foreign source can never be overwritten.
        let bucket = crate::tenant_access::ensure_source_writable(
            &sheet.owner_id,
            &target.bucket,
            &target.path,
        )
        .map_err(|_| {
            log::warn!(
                "sheet save-back: refused write to {}/{} for owner {}",
                target.bucket,
                target.path,
                sheet.owner_id
            );
            SaveBackCode::WriteDenied
        })?;

        let produced = super::produce_xlsx(sheet).map_err(|error| {
            log::warn!(
                "sheet save-back: cannot produce {} from the model: {error}",
                target.path
            );
            SaveBackCode::ProduceFailed
        })?;
        if let Some(reason) = produced.plan.regenerate_reason() {
            log::warn!(
                "sheet save-back regenerated {} from the model: {}",
                target.path,
                reason.description()
            );
            // #3192 — a rebuilt package carries no pivot parts.
            if let Some(report) =
                botsheet_core::types::PivotReport::from_worksheets(&sheet.worksheets)
            {
                log::warn!(
                    "sheet save-back lost {} pivot table(s) on regenerate: {}",
                    report.pivots,
                    report.summary()
                );
            }
        }
        // #3265 — a degraded passthrough names the parts it could not keep.
        if produced.report.is_degraded() {
            log::warn!(
                "sheet save-back of {} degraded: {} ({})",
                target.path,
                produced.report.summary(),
                produced.report.warning_codes()
            );
        }

        self.links.revoke(&bucket, &target.path).map_err(|error| {
            log::warn!(
                "sheet save-back: cannot revoke the public links of {}: {error}",
                target.path
            );
            SaveBackCode::LinkRevokeFailed
        })?;

        let passthrough = if produced.plan == super::XlsxPlan::Preserve {
            Some(produced.report)
        } else {
            None
        };
        Ok(Prepared {
            bucket,
            bytes: produced.bytes,
            passthrough,
        })
    }

    /// One bounded upload attempt.
    async fn put(&self, bucket: &str, path: &str, bytes: Vec<u8>) -> Result<(), SaveBackCode> {
        let upload = self.drive.put_object(bucket, path, bytes, XLSX_MIME);
        match tokio::time::timeout(self.policy.attempt_timeout, upload).await {
            Ok(Ok(())) => Ok(()),
            Ok(Err(error)) => {
                let denied = super::save_copy::is_read_only_error(&error);
                log::warn!("sheet save-back: upload of {path} failed: {error}");
                Err(if denied {
                    SaveBackCode::WriteDenied
                } else {
                    SaveBackCode::StorageFailed
                })
            }
            Err(_) => {
                log::warn!(
                    "sheet save-back: upload of {path} timed out after {:?}",
                    self.policy.attempt_timeout
                );
                Err(SaveBackCode::TimedOut)
            }
        }
    }

    async fn record(
        &self,
        sheet: &Spreadsheet,
        bucket: &str,
        path: &str,
        code: SaveBackCode,
        attempts: u32,
        terminal: bool,
    ) {
        let record = PendingWriteRecord {
            sheet_id: sheet.id.clone(),
            owner_id: sheet.owner_id.clone(),
            bucket: bucket.to_string(),
            path: path.to_string(),
            code,
            attempts,
            terminal,
            source_revision: sheet.source_bytes.as_deref().map(hash_bytes),
            operation_id: Some(format!(
                "{}:{}:{}",
                sheet.id,
                sheet.updated_at.timestamp_millis(),
                path
            )),
            target_in_place: sheet.source_path.as_deref() == Some(path),
            updated_at: chrono::Utc::now(),
        };
        if let Err(error) = self.journal.record(&record).await {
            log::warn!("sheet save-back: cannot record the pending write of {path}: {error}");
        }
    }

    async fn clear_record(&self, sheet: &Spreadsheet) {
        if let Err(error) = self.journal.clear(&sheet.owner_id, &sheet.id).await {
            log::warn!(
                "sheet save-back: cannot clear the pending write of {}: {error}",
                sheet.id
            );
        }
    }

    /// Regenerates the package from the persisted model after a restart.
    async fn load_workbook(&self, owner_id: &str, sheet_id: &str) -> Result<Spreadsheet, String> {
        let path = format!("{}/{sheet_id}.json", get_user_sheets_path(owner_id));
        let bytes = self.drive.get_object("gbo", &path).await?;
        serde_json::from_slice(&bytes).map_err(|error| format!("workbook {path}: {error}"))
    }
}

/// Builds the save outcome for a typed write-back state.
fn outcome(passthrough: Option<PassthroughReport>, state: SaveBackState) -> SheetSaveOutcome {
    match passthrough {
        Some(report) => SheetSaveOutcome::preserved(report).with_write_back(state),
        None => SheetSaveOutcome::default().with_write_back(state),
    }
}

mod remote;
mod retry;

use self::remote::hash_bytes;

#[cfg(test)]
#[path = "save_back_tests.rs"]
mod tests;

#[async_trait::async_trait]
impl SaveBackWriter for DurableSaveBack {
    async fn write_back(&self, sheet: &Spreadsheet) -> SheetSaveOutcome {
        let Some(target) = super::save_back_target(sheet) else {
            // Never opened from Drive: there is no file to write. A retained
            // package still names what a preserve save would do (#3265).
            return SheetSaveOutcome {
                passthrough: super::passthrough_report(sheet),
                write_back: SaveBackState::NoTarget,
            };
        };

        let inner = Arc::clone(&self.inner);
        let key = sheet_key(&sheet.owner_id, &sheet.id);
        // A newer save supersedes anything still owed for this workbook: its
        // bytes are the truth, so an older retry must never land afterwards.
        let generation = inner.next_generation(&key);
        inner.forget(&key);
        let _guard = inner.locks.lock(&key).await;

        let prepared = match inner.prepare(sheet, &target) {
            Ok(prepared) => prepared,
            Err(code) => {
                return retry::terminal(&inner, sheet, &target, code, 1, None).await;
            }
        };
        let passthrough = prepared.passthrough.clone();
        let candidate_hash = hash_bytes(&prepared.bytes);
        let attempt = match inner
            .precheck_upload(&key, &prepared.bucket, &target, sheet, &candidate_hash)
            .await
        {
            Ok(true) => Ok(()),
            Ok(false) => {
                inner
                    .put(&prepared.bucket, &target.path, prepared.bytes)
                    .await
            }
            Err(code) => Err(code),
        };
        match attempt {
            Ok(()) => {
                inner.remember_committed(&key, &candidate_hash);
                inner.clear_record(sheet).await;
                let state = SaveBackState::ok(1, &target.path, target.in_place);
                inner.remember(
                    &key,
                    Pending {
                        generation,
                        state: state.clone(),
                        sheet: sheet.clone(),
                    },
                );
                outcome(passthrough, state)
            }
            Err(code) => {
                retry::schedule(&inner, sheet, &target, &key, generation, code, passthrough).await
            }
        }
    }

    async fn status(&self, owner_id: &str, sheet_id: &str) -> SaveBackState {
        let key = sheet_key(owner_id, sheet_id);
        if let Some(state) = self.inner.memory_state(&key) {
            return state;
        }
        retry::recover(Arc::clone(&self.inner), owner_id, sheet_id, &key).await
    }
}
