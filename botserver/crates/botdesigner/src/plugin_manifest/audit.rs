//! #3383 — bounded, in-process audit history for the Plugin Manager.
//!
//! Enable, disable, remove, install and denied operations are recorded so the
//! manager can show what happened instead of only what currently exists. The
//! ring resets when the process restarts; it is a control-surface audit, not a
//! compliance store.

use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::{Mutex, OnceLock};

const MAX_ENTRIES: usize = 50;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditEntry {
    pub at: String,
    pub action: String,
    pub plugin: String,
    pub detail: String,
}

#[derive(Debug, Default)]
struct AuditLog {
    entries: Mutex<VecDeque<AuditEntry>>,
}

impl AuditLog {
    fn record(&self, action: &str, plugin: &str, detail: &str) {
        let entry = AuditEntry {
            at: chrono::Utc::now().to_rfc3339(),
            action: action.to_string(),
            plugin: plugin.to_string(),
            detail: detail.to_string(),
        };
        match self.entries.lock() {
            Ok(mut entries) => {
                entries.push_front(entry);
                while entries.len() > MAX_ENTRIES {
                    entries.pop_back();
                }
            }
            Err(_) => log::warn!("plugin audit lock poisoned; dropping entry"),
        }
    }

    fn recent(&self, limit: usize) -> Vec<AuditEntry> {
        self.entries
            .lock()
            .map(|entries| entries.iter().take(limit).cloned().collect())
            .unwrap_or_default()
    }
}

fn log() -> &'static AuditLog {
    static LOG: OnceLock<AuditLog> = OnceLock::new();
    LOG.get_or_init(AuditLog::default)
}

pub fn record(action: &str, plugin: &str, detail: &str) {
    log().record(action, plugin, detail);
}

pub fn recent(limit: usize) -> Vec<AuditEntry> {
    log().recent(limit)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newest_entry_comes_first() {
        let log = AuditLog::default();
        log.record("install", "audit-sample", "v1.0.0");
        log.record("disable", "audit-sample", "signed");
        let entries = log.recent(2);
        assert_eq!(entries[0].action, "disable");
        assert_eq!(entries[1].action, "install");
        assert_eq!(entries[0].plugin, "audit-sample");
    }

    #[test]
    fn ring_is_bounded() {
        let log = AuditLog::default();
        for index in 0..(MAX_ENTRIES + 5) {
            log.record("call", "ring-sample", &index.to_string());
        }
        assert_eq!(log.recent(MAX_ENTRIES + 5).len(), MAX_ENTRIES);
    }
}
