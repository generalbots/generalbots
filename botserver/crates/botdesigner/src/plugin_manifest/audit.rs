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

fn short_time(value: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(value)
        .map(|parsed| {
            parsed
                .with_timezone(&chrono::Local)
                .format("%H:%M:%S")
                .to_string()
        })
        .unwrap_or_else(|_| value.to_string())
}

fn action_html(action: &str) -> String {
    let key = match action {
        "install" => Some("plugins-audit-action-install"),
        "enable" => Some("plugins-audit-action-enable"),
        "disable" => Some("plugins-audit-action-disable"),
        "remove" => Some("plugins-audit-action-remove"),
        "denied" => Some("plugins-audit-action-denied"),
        "call" => Some("plugins-audit-action-call"),
        _ => None,
    };
    match key {
        Some(key) => format!(
            r#"<span data-i18n="{key}">{}</span>"#,
            super::html_escape(action)
        ),
        None => super::html_escape(action),
    }
}

fn detail_html(detail: &str) -> String {
    let key = match detail {
        "signing not configured" => Some("plugins-audit-detail-signing"),
        "unsafe manifest name" => Some("plugins-audit-detail-unsafe-name"),
        "signing failed" => Some("plugins-audit-detail-signing-failed"),
        "re-sign failed" => Some("plugins-audit-detail-resign-failed"),
        "Drive write failed" => Some("plugins-audit-detail-drive-write"),
        "serialize failed" => Some("plugins-audit-detail-serialize"),
        "Drive delete failed" => Some("plugins-audit-detail-drive-delete"),
        _ => None,
    };
    match key {
        Some(key) => format!(
            r#"<span data-i18n="{key}">{}</span>"#,
            super::html_escape(detail)
        ),
        None => super::html_escape(detail),
    }
}

fn render_row(entry: &AuditEntry) -> String {
    format!(
        r##"<li><time datetime="{at}">{short}</time> <strong>{action}</strong> <span>{plugin}</span> <span class="audit-detail">{detail}</span></li>"##,
        at = super::html_escape(&entry.at),
        short = super::html_escape(&short_time(&entry.at)),
        action = action_html(&entry.action),
        plugin = super::html_escape(&entry.plugin),
        detail = detail_html(&entry.detail),
    )
}

/// Renders the bounded recent-operations list for the Plugin Manager page.
pub(super) fn render_recent(limit: usize) -> String {
    let entries = recent(limit);
    if entries.is_empty() {
        return String::new();
    }
    let rows = entries
        .iter()
        .map(render_row)
        .collect::<Vec<_>>()
        .join("");
    format!(
        concat!(
            r##"<details class="plugin-audit">"##,
            r##"<summary data-i18n="plugins-audit-title">Recent operations</summary>"##,
            r##"<ul class="audit-list">{rows}</ul>"##,
            r##"</details>"##,
        ),
        rows = rows
    )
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
    fn rendered_rows_carry_i18n_keys() {
        record("install", "i18n-sample", "v1.0.0");
        let html = render_recent(50);
        assert!(html.contains(r#"data-i18n="plugins-audit-action-install""#));
        assert!(html.contains(r#"data-i18n="plugins-audit-title""#));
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
