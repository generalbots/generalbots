//! Cold-load coalescing and persisted revision tracking for sessions (#3705).

use super::{key_targets_sheet, session_key, SheetSession, SessionStore};
use crate::collab_log::load_oplog_mirror;
use crate::state::{
    can_read_sheet, load_sheet_by_id_versioned, resolve_shared_sheet_access_async,
    SheetObjectVersion, SheetState,
};
use std::sync::Arc;

impl SessionStore {
    /// Returns the live session for a sheet, loading it from Drive on first
    /// access. Access is denied when the user cannot read the sheet (#789).
    ///
    /// One live session per saved workbook (#3051): collaborators share the
    /// same snapshot so live edits converge and a save writes the merged
    /// document. A cache hit still re-checks the caller's grant — the collab
    /// permission store resolves an email invite to the caller's user id —
    /// so sharing the cache never becomes an access grant (#2127).
    ///
    /// Simultaneous cold opens coalesce on one per-key lock: the first caller
    /// reads/materialises the workbook and every waiter reuses that session.
    pub async fn get_or_load(
        &self,
        state: &SheetState,
        user_id: &str,
        sheet_id: &str,
    ) -> Result<Arc<SheetSession>, String> {
        let key = session_key(user_id, sheet_id);
        if let Some(session) = self.cached(&key).await {
            return self.reuse_cached(session, user_id, sheet_id).await;
        }
        let load_lock = {
            let mut locks = self.load_locks.lock().await;
            Arc::clone(
                locks
                    .entry(key.clone())
                    .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(()))),
            )
        };
        let guard = load_lock.lock().await;
        if let Some(session) = self.cached(&key).await {
            drop(guard);
            self.release_load_lock(&key, &load_lock).await;
            return self.reuse_cached(session, user_id, sheet_id).await;
        }
        let result = self.load_and_insert(state, user_id, sheet_id, &key).await;
        drop(guard);
        self.release_load_lock(&key, &load_lock).await;
        result
    }

    async fn cached(&self, key: &str) -> Option<Arc<SheetSession>> {
        let map = self.sessions.read().await;
        map.get(key).map(Arc::clone)
    }

    async fn release_load_lock(&self, key: &str, lock: &Arc<tokio::sync::Mutex<()>>) {
        let mut locks = self.load_locks.lock().await;
        if Arc::strong_count(lock) <= 2 {
            if let Some(existing) = locks.get(key) {
                if Arc::ptr_eq(existing, lock) {
                    locks.remove(key);
                }
            }
        }
    }

    async fn load_and_insert(
        &self,
        state: &SheetState,
        user_id: &str,
        sheet_id: &str,
        key: &str,
    ) -> Result<Arc<SheetSession>, String> {
        let (sheet, version) = load_sheet_by_id_versioned(state, user_id, sheet_id).await?;
        if !can_read_sheet(user_id, &sheet) {
            return Err("Access denied".to_string());
        }
        let owner_id = sheet.owner_id.clone();
        let session = SheetSession::new(sheet, Some(version));
        // #3208 — a reloaded workbook resumes the version counter and the op
        // tail from Drive, so `seq` restarts at the last value handed out and a
        // reconnecting client can still replay what it missed.
        session.restore_ops(load_oplog_mirror(state, &owner_id, sheet_id).await);
        let mut map = self.sessions.write().await;
        if let Some(existing) = map.get(key) {
            existing.touch();
            return Ok(Arc::clone(existing));
        }
        map.insert(key.to_string(), Arc::clone(&session));
        Ok(session)
    }

    async fn reuse_cached(
        &self,
        session: Arc<SheetSession>,
        user_id: &str,
        sheet_id: &str,
    ) -> Result<Arc<SheetSession>, String> {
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
        // #4841 — cached collaborative sessions used to trust the ACL copied
        // into the workbook on first load, so a revoked share kept loading and
        // printing from the live session forever. Every non-owner cache hit
        // re-resolves the live grant and fails closed when it is gone.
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
                Ok(session)
            }
            None => Err("Access denied".to_string()),
        }
    }

    /// Storage revision of a cached live session, if one was loaded for this
    /// caller and workbook id. Does not trigger a Drive load.
    pub async fn persisted_version_for(
        &self,
        user_id: &str,
        sheet_id: &str,
    ) -> Option<SheetObjectVersion> {
        let key = session_key(user_id, sheet_id);
        let session = {
            let map = self.sessions.read().await;
            map.get(&key).map(Arc::clone)
        };
        match session {
            Some(session) => session.persisted_version().await,
            None => None,
        }
    }

    /// Advances the known storage revision of live sessions for a workbook
    /// saved by a legacy direct writer (policy/scenario/pivot/chart paths)
    /// whose snapshot came from that same session.
    pub async fn note_persisted_version(&self, sheet_id: &str, version: SheetObjectVersion) {
        let targets: Vec<Arc<SheetSession>> = {
            let map = self.sessions.read().await;
            map.iter()
                .filter(|(key, _)| key_targets_sheet(key.as_str(), sheet_id))
                .map(|(_, session)| Arc::clone(session))
                .collect()
        };
        for session in targets {
            session.set_persisted_version(version.clone()).await;
        }
    }

    /// Drops cached sessions after an authoritative full-snapshot save so the
    /// next open reloads the saved workbook and its new revision instead of
    /// keeping a stale snapshot that could overwrite it.
    pub async fn forget(&self, sheet_id: &str) {
        let removed: Vec<Arc<SheetSession>> = {
            let mut map = self.sessions.write().await;
            let keys: Vec<String> = map
                .keys()
                .filter(|key| key_targets_sheet(key.as_str(), sheet_id))
                .cloned()
                .collect();
            keys.into_iter().filter_map(|key| map.remove(&key)).collect()
        };
        for session in removed {
            session.abort_scheduled_save();
        }
    }
}
