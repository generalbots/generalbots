use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use chrono::Utc;

use super::state::{can_read_sheet, resolve_shared_sheet_access_async, SheetState};
use crate::collab_log::{load_oplog_mirror, OpLog, OplogFile, SheetOp};
use crate::dependency_graph::{DepGraph, WorkbookDepGraph};
use crate::types::{Spreadsheet, Worksheet};

mod persist;

static NEXT_SESSION_CACHE_ID: AtomicU64 = AtomicU64::new(1);

/// A live, in-memory document session (#789). Multiple clients mutate the same
/// `Arc<SheetSession>`; the version counter and oplog give clients a cheap
/// change feed, and a debounced background task persists to Drive so every
/// keystroke does not hit object storage.
pub struct SheetSession {
    cache_id: u64,
    pub sheet: tokio::sync::RwLock<Spreadsheet>,
    /// Cached dependency graphs, one per worksheet, maintained incrementally
    /// on edit so recalculation never rebuilds the full topology (#784).
    pub dep_graphs: std::sync::Mutex<Vec<DepGraph>>,
    /// Cached workbook-wide topology (#3203), maintained incrementally so a
    /// multi-worksheet edit never rebuilds every formula's edges (#3704).
    /// `None` for a single-worksheet workbook, which uses `dep_graphs`.
    pub workbook_graph: std::sync::Mutex<Option<WorkbookDepGraph>>,
    pub version: AtomicU64,
    /// Bounded op tail + eviction watermark behind the version cursor (#3208).
    oplog: OpLog,
    pub last_access: AtomicI64,
    dirty: AtomicBool,
    /// Highest oplog version whose Drive mirror write completed (#3705).
    /// A lagging debounced snapshot must never replace a newer revision.
    persisted_seq: AtomicU64,
    /// Serialises mirror writes so an older snapshot cannot land after a
    /// newer one and roll the durable revision back (#3705).
    oplog_write: tokio::sync::Mutex<()>,
    /// True while the debounced save task is alive (#3705). The `JoinHandle`
    /// itself cannot be the guard: it stays `Some` after the task exits, so
    /// every later edit batch was silently dropped.
    save_running: AtomicBool,
    /// Set by `close` when the workbook is being deleted: a persist that was
    /// already scheduled must never write it back (#3052).
    deleted: AtomicBool,
    save_handle: Mutex<Option<tokio::task::JoinHandle<()>>>,
}

impl SheetSession {
    fn new(sheet: Spreadsheet) -> Arc<Self> {
        let graphs = sheet.worksheets.iter().map(DepGraph::build).collect();
        let workbook_graph = if sheet.worksheets.len() > 1 {
            Some(WorkbookDepGraph::build(&sheet.worksheets))
        } else {
            None
        };
        Arc::new(Self {
            cache_id: NEXT_SESSION_CACHE_ID.fetch_add(1, Ordering::Relaxed),
            sheet: tokio::sync::RwLock::new(sheet),
            dep_graphs: std::sync::Mutex::new(graphs),
            workbook_graph: std::sync::Mutex::new(workbook_graph),
            version: AtomicU64::new(0),
            oplog: OpLog::new(),
            last_access: AtomicI64::new(Utc::now().timestamp()),
            dirty: AtomicBool::new(false),
            persisted_seq: AtomicU64::new(0),
            oplog_write: tokio::sync::Mutex::new(()),
            save_running: AtomicBool::new(false),
            deleted: AtomicBool::new(false),
            save_handle: Mutex::new(None),
        })
    }

    /// Process-local identity for caches whose entries can outlive the session.
    pub fn cache_id(&self) -> u64 {
        self.cache_id
    }

    pub fn touch(&self) {
        self.last_access
            .store(Utc::now().timestamp(), Ordering::Relaxed);
    }

    /// Locks the cached workbook topology and rebuilds it only when the
    /// worksheet set changed (rename, insert, delete or reorder) or the
    /// session was created before the workbook grew past one sheet. Callers
    /// update it with `WorkbookDepGraph::on_edit` after a write (#3704).
    pub fn lock_workbook_graph(
        &self,
        worksheets: &[Worksheet],
    ) -> std::sync::MutexGuard<'_, Option<WorkbookDepGraph>> {
        let mut guard = match self.workbook_graph.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        if worksheets.len() <= 1 {
            *guard = None;
        } else if guard
            .as_ref()
            .map_or(true, |graph| !graph.covers(worksheets))
        {
            *guard = Some(WorkbookDepGraph::build(worksheets));
        }
        guard
    }

    /// Reserves the next sheet-wide version number. A write that is later
    /// rejected as stale still consumes its number: `seq` only ever moves
    /// forward, so a cursor is never handed the same number twice.
    pub fn reserve_seq(&self) -> u64 {
        self.version.fetch_add(1, Ordering::SeqCst) + 1
    }

    /// Raises the counter above a clock claimed by a reconnecting client
    /// (#3210). An offline replay carries its own Lamport rank, which can be
    /// higher than the next reserved number; folding it in keeps every later
    /// write strictly above the replayed one.
    pub fn observe_seq(&self, seq: u64) {
        self.version.fetch_max(seq, Ordering::SeqCst);
    }

    /// Appends an operation under an already-reserved `seq` (#3208). Keeping
    /// reservation and logging apart is what lets the REST and WebSocket write
    /// paths share one authoritative counter.
    pub fn log_op(&self, seq: u64, user_id: &str, kind: &str, payload: serde_json::Value) {
        self.oplog.append(seq, user_id, kind, payload);
    }

    /// Records an operation and bumps the version.
    pub fn record_op(&self, user_id: &str, kind: &str, payload: serde_json::Value) -> u64 {
        let seq = self.reserve_seq();
        self.log_op(seq, user_id, kind, payload);
        seq
    }

    /// Seeds a freshly loaded session from its durable mirror (#3208).
    pub fn restore_ops(&self, file: OplogFile) {
        let version = self.oplog.restore(file);
        // Never lower a version the live session already handed out (#3705):
        // a lagging mirror must not roll an in-memory revision back.
        self.version.fetch_max(version, Ordering::SeqCst);
        self.persisted_seq.fetch_max(version, Ordering::SeqCst);
    }

    /// Highest version this session has handed out.
    pub fn latest_seq(&self) -> u64 {
        self.version.load(Ordering::SeqCst)
    }

    /// Oldest seq still retained in the log (0 when empty).
    pub fn oldest_seq(&self) -> u64 {
        self.oplog.oldest_seq()
    }

    /// True when `since` is older than the tail we kept, meaning the client
    /// would miss operations and must reload the workbook instead.
    pub fn is_truncated(&self, since: u64) -> bool {
        self.oplog.is_truncated(since)
    }

    /// The bounded tail plus the watermark, for the Drive mirror.
    pub fn oplog_snapshot(&self) -> OplogFile {
        self.oplog.snapshot(self.latest_seq())
    }

    /// Returns the ops recorded since `since_seq` (exclusive). A client that
    /// reconnects asks for every op after the last one it applied, making the
    /// oplog the recovery mechanism for collab sessions (#789, #791).
    pub fn ops_since(&self, since_seq: u64) -> Vec<SheetOp> {
        self.oplog.ops_since(since_seq)
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty.load(Ordering::SeqCst)
    }
}

/// Registry of live document sessions, keyed by owner + sheet id (#2127).
///
/// The key is composite on purpose: a session holds the workbook snapshot and
/// the oplog, so handing the same `Arc` to a second user would leak both. With
/// `owner:sheet` a live document is only ever reachable by the user whose
/// namespace loaded it.
pub struct SessionStore {
    sessions: Arc<tokio::sync::RwLock<HashMap<String, Arc<SheetSession>>>>,
    /// Handle set at mount time so the eviction loop can persist dirty sheets.
    state_handle: Arc<tokio::sync::Mutex<Option<Arc<SheetState>>>>,
}

/// Key of a live session: owner id plus sheet id.
fn session_key(user_id: &str, sheet_id: &str) -> String {
    // #3051 — a saved workbook has one live session for everyone who can read
    // it. Keying by owner gave each collaborator a private snapshot, so live
    // edits never met and the last debounced save overwrote the other's cells.
    // The unsaved scratch workbook stays private because it has no owner yet.
    if sheet_id.is_empty() || sheet_id == "current" {
        format!("{user_id}:{sheet_id}")
    } else {
        sheet_id.to_string()
    }
}

/// True when `key` belongs to `sheet_id`, whatever owner it was loaded for.
fn key_targets_sheet(key: &str, sheet_id: &str) -> bool {
    match key.split_once(':') {
        Some((_, id)) => id == sheet_id,
        None => key == sheet_id,
    }
}

impl Default for SessionStore {
    fn default() -> Self {
        Self {
            sessions: Arc::new(tokio::sync::RwLock::new(HashMap::new())),
            state_handle: Arc::new(tokio::sync::Mutex::new(None)),
        }
    }
}

impl Clone for SessionStore {
    fn clone(&self) -> Self {
        Self {
            sessions: Arc::clone(&self.sessions),
            state_handle: Arc::clone(&self.state_handle),
        }
    }
}

impl SessionStore {
    pub fn new() -> Self {
        let store = Self::default();
        store.spawn_eviction_loop();
        store
    }

    pub fn set_state_handle(&self, state: Arc<SheetState>) {
        if let Ok(mut handle) = self.state_handle.try_lock() {
            *handle = Some(state);
        }
    }

    fn spawn_eviction_loop(&self) {
        let sessions = Arc::clone(&self.sessions);
        let state_handle = Arc::clone(&self.state_handle);
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(60)).await;
                let cutoff = Utc::now().timestamp() - 30 * 60;
                let expired = {
                    let map = sessions.read().await;
                    map.iter()
                        .filter(|(_, s)| s.last_access.load(Ordering::Relaxed) < cutoff)
                        .map(|(id, s)| (id.clone(), Arc::clone(s)))
                        .collect::<Vec<_>>()
                };
                let state = state_handle.lock().await.clone();
                for (id, session) in expired {
                    if let Some(state) = state.as_ref() {
                        if !session.is_dirty() {
                            continue;
                        }
                        if let Err(e) = session.persist_now(state).await {
                            log::warn!("evict persist failed for {id}: {e}");
                        }
                    }
                    sessions.write().await.remove(&id);
                    log::debug!("evicted idle sheet session {id}");
                }
            }
        });
    }

    /// Returns the live session for a sheet, loading it from Drive on first
    /// access. Access is denied when the user cannot read the sheet (#789).
    ///
    /// One live session per saved workbook (#3051): collaborators share the
    /// same snapshot so live edits converge and a save writes the merged
    /// document. A cache hit still re-checks the caller's grant — the collab
    /// permission store resolves an email invite to the caller's user id —
    /// so sharing the cache never becomes an access grant (#2127).
    pub async fn get_or_load(
        &self,
        state: &SheetState,
        user_id: &str,
        sheet_id: &str,
    ) -> Result<Arc<SheetSession>, String> {
        let key = session_key(user_id, sheet_id);
        let cached = {
            let map = self.sessions.read().await;
            map.get(&key).map(Arc::clone)
        };
        if let Some(session) = cached {
            session.touch();
            let owner_id = {
                let sheet = session.sheet.read().await;
                sheet.owner_id.clone()
            };
            let is_owner_or_legacy = owner_id == user_id
                || owner_id.trim().is_empty()
                || owner_id == "default-user";
            if is_owner_or_legacy {
                return Ok(session);
            }
            // #4841 — cached collaborative sessions used to trust the ACL
            // copied into the workbook on first load, so a revoked share kept
            // loading/printing from the live session forever. Every non-owner
            // cache hit re-resolves the live collab grant and fails closed when
            // it is gone; a role change updates the caller's ACL in place.
            match resolve_shared_sheet_access_async(sheet_id, user_id).await {
                Some(access) => {
                    {
                        let mut sheet = session.sheet.write().await;
                        sheet.owner_id = access.owner_id.clone();
                        sheet.acl.remove(user_id);
                        for (key, role) in access.acl {
                            sheet.acl.insert(key, role);
                        }
                    }
                    return Ok(session);
                }
                None => return Err("Access denied".to_string()),
            }
        }
        let sheet = super::state::load_sheet_by_id(state, user_id, sheet_id).await?;
        if !super::state::can_read_sheet(user_id, &sheet) {
            return Err("Access denied".to_string());
        }
        let owner_id = sheet.owner_id.clone();
        let session = SheetSession::new(sheet);
        // #3208 — a reloaded workbook resumes the version counter and the op
        // tail from Drive, so `seq` restarts at the last value handed out and a
        // reconnecting client can still replay what it missed.
        session.restore_ops(load_oplog_mirror(state, &owner_id, sheet_id).await);
        let mut map = self.sessions.write().await;
        if let Some(existing) = map.get(&key) {
            existing.touch();
            return Ok(Arc::clone(existing));
        }
        map.insert(key, Arc::clone(&session));
        Ok(session)
    }

    /// Stores a brand-new in-memory workbook for a user and sheet id.
    ///
    /// Used by the Sheet app's unsaved "current" scratch workbook: it never
    /// touches Drive, so a fresh CI/suite account can open the grid without a
    /// 404 from `get_or_load`.
    pub async fn insert(
        &self,
        user_id: &str,
        sheet_id: &str,
        sheet: Spreadsheet,
    ) -> Arc<SheetSession> {
        let key = session_key(user_id, sheet_id);
        let session = SheetSession::new(sheet);
        let mut map = self.sessions.write().await;
        Arc::clone(map.entry(key).or_insert(session))
    }

    /// Records an operation on a session and schedules the debounced save.
    pub fn record(
        &self,
        session: &Arc<SheetSession>,
        state: &SheetState,
        user_id: &str,
        kind: &str,
        payload: serde_json::Value,
    ) -> u64 {
        let seq = session.record_op(user_id, kind, payload);
        session.touch();
        session.schedule_save(state);
        seq
    }

    /// Drops every live session of a sheet immediately (used on sheet delete).
    /// All owners are closed because deleting the workbook invalidates each
    /// user's snapshot of it (#2127).
    ///
    /// A closed session is never persisted: the caller is about to delete the
    /// workbook, and the previously scheduled debounced save would otherwise
    /// write `.json` + sidecar straight back into Drive (#3052).
    pub async fn close(&self, sheet_id: &str) {
        let removed: Vec<Arc<SheetSession>> = {
            let mut map = self.sessions.write().await;
            let keys: Vec<String> = map
                .keys()
                .filter(|key| key_targets_sheet(key.as_str(), sheet_id))
                .cloned()
                .collect();
            keys.into_iter()
                .filter_map(|key| map.remove(&key))
                .collect()
        };
        for session in removed {
            session.deleted.store(true, Ordering::SeqCst);
            session.abort_scheduled_save();
            if session.is_dirty() {
                log::debug!("close: dropping dirty session for deleted sheet {sheet_id}");
            }
        }
    }
}

#[cfg(test)]
#[path = "sessions_tests.rs"]
mod tests;
