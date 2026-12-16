//! Durable, bounded operation log behind the sheet version cursor (#3208).
//!
//! Every accepted write gets a sheet-wide `seq`; a client sends the last `seq`
//! it applied as its cursor and asks for the operations after it. The log is
//! kept in memory bounded to [`OPLOG_LIMIT`] entries and mirrored to Drive as
//! `{sheet_id}.ops.json`, so a restart resumes the same counter instead of
//! handing a cursor the same number twice.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::state::{get_user_sheets_path, SheetState};

/// One oplog entry: a single user operation applied to the sheet.
///
/// `(seq, user_id, op_id)` is the authoritative order: `seq` is the sheet-wide
/// version counter, `user_id` breaks a tie deterministically and `op_id` names
/// the operation (`"{user_id}:{seq}"`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SheetOp {
    pub seq: u64,
    pub user_id: String,
    #[serde(default)]
    pub op_id: String,
    pub kind: String,
    pub payload: serde_json::Value,
    pub at: i64,
}

impl SheetOp {
    /// The canonical operation id of this entry.
    pub fn canonical_op_id(&self) -> String {
        if self.op_id.is_empty() {
            format!("{}:{}", self.user_id, self.seq)
        } else {
            self.op_id.clone()
        }
    }
}

/// Most recent entries kept in memory (and mirrored to Drive). A cursor older
/// than the oldest retained entry is answered with `truncated` so the client
/// reloads the workbook instead of replaying a gap.
pub const OPLOG_LIMIT: usize = 500;

/// Durable mirror of the bounded oplog. `dropped_seq` is the highest seq ever
/// evicted, which is what makes "your cursor fell off the log" detectable
/// after a restart.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct OplogFile {
    #[serde(default)]
    pub version: u64,
    #[serde(default)]
    pub dropped_seq: u64,
    #[serde(default)]
    pub ops: Vec<SheetOp>,
}

/// Drive key of a workbook's oplog mirror, next to its `.json` document.
pub fn oplog_path(user_id: &str, sheet_id: &str) -> String {
    format!("{}/{sheet_id}.ops.json", get_user_sheets_path(user_id))
}

/// Reads the durable oplog mirror of a workbook. A missing or unreadable
/// mirror is not an error: the session starts with an empty log, exactly the
/// behaviour workbooks saved before #3208 have.
pub async fn load_oplog_mirror(state: &SheetState, owner_id: &str, sheet_id: &str) -> OplogFile {
    let Some(drive) = state.drive.as_ref() else {
        return OplogFile::default();
    };
    match drive.get_object("gbo", &oplog_path(owner_id, sheet_id)).await {
        Ok(bytes) => match serde_json::from_slice::<OplogFile>(&bytes) {
            Ok(file) => file,
            Err(e) => {
                log::warn!("sheet {sheet_id} oplog mirror unreadable: {e}");
                OplogFile::default()
            }
        },
        Err(e) => {
            log::debug!("sheet {sheet_id} has no oplog mirror yet: {e}");
            OplogFile::default()
        }
    }
}

/// Bounded op tail plus the eviction watermark.
#[derive(Debug, Default)]
pub struct OpLog {
    entries: Mutex<Vec<SheetOp>>,
    dropped: AtomicU64,
}

impl OpLog {
    pub fn new() -> Self {
        Self::default()
    }

    /// Appends an operation under an already-reserved `seq`.
    pub fn append(&self, seq: u64, user_id: &str, kind: &str, payload: serde_json::Value) {
        let op = SheetOp {
            seq,
            user_id: user_id.to_string(),
            op_id: format!("{user_id}:{seq}"),
            kind: kind.to_string(),
            payload,
            at: Utc::now().timestamp_millis(),
        };
        let mut log = match self.entries.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        log.push(op);
        if log.len() > OPLOG_LIMIT {
            let excess = log.len() - OPLOG_LIMIT;
            let dropped = log.drain(..excess).last().map(|op| op.seq).unwrap_or(0);
            if dropped > self.dropped.load(Ordering::SeqCst) {
                self.dropped.store(dropped, Ordering::SeqCst);
            }
        }
    }

    /// Seeds a freshly loaded session from its durable mirror. A session that
    /// already logged operations is never overwritten. Returns the version the
    /// caller must continue from.
    pub fn restore(&self, file: OplogFile) -> u64 {
        let mut log = match self.entries.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        if !log.is_empty() {
            return file.version;
        }
        let mut sorted = file.ops;
        sorted.sort_by_key(|op| op.seq);
        sorted.dedup_by_key(|op| op.seq);
        if sorted.len() > OPLOG_LIMIT {
            let excess = sorted.len() - OPLOG_LIMIT;
            sorted.drain(..excess);
        }
        let max = sorted.last().map(|op| op.seq).unwrap_or(0).max(file.version);
        *log = sorted;
        drop(log);
        self.dropped.store(file.dropped_seq, Ordering::SeqCst);
        max
    }

    /// Operations strictly after `since_seq`, in version order.
    pub fn ops_since(&self, since_seq: u64) -> Vec<SheetOp> {
        let log = match self.entries.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        log.iter().filter(|op| op.seq > since_seq).cloned().collect()
    }

    /// Oldest seq still retained (0 when empty).
    pub fn oldest_seq(&self) -> u64 {
        let log = match self.entries.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        log.first().map(|op| op.seq).unwrap_or(0)
    }

    /// True when `since` fell off the tail, so the client must reload the
    /// workbook instead of replaying a gap.
    pub fn is_truncated(&self, since: u64) -> bool {
        since > 0 && since < self.dropped.load(Ordering::SeqCst)
    }

    pub fn len(&self) -> usize {
        let log = match self.entries.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        log.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The bounded tail plus the eviction watermark, for the Drive mirror.
    ///
    /// The version is the highest accepted seq, never a value read before the
    /// tail lock: an op appended in between would otherwise ship a mirror whose
    /// `version` is lower than the ops it contains (#3705).
    pub fn snapshot(&self, version: u64) -> OplogFile {
        let log = match self.entries.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let version = version.max(log.last().map(|op| op.seq).unwrap_or(0));
        OplogFile {
            version,
            dropped_seq: self.dropped.load(Ordering::SeqCst),
            ops: log.clone(),
        }
    }
}

#[cfg(test)]
#[path = "collab_log_tests.rs"]
mod tests;
