//! #3383 — runtime usage proof for installed plugins.
//!
//! Installing a manifest does not prove that the runtime uses it. This module
//! keeps a bounded, in-process record of what actually called each plugin:
//! which bot, which exposed function, when, and the last failure. The plugin
//! manager reads it to distinguish:
//!
//! * **unused** — the manifest is registered and signed, but nothing called it
//!   since this server started;
//! * **unknown** — the plugin is not registered in this process at all, so no
//!   usage claim can be made.
//!
//! The counters are deliberately in memory: they describe *this* process, and
//! a restart resets them. A persisted audit trail would be a different feature.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::sync::RwLock;

use super::PluginRegistry;

/// Maximum error text kept per plugin. Long provider bodies would bloat the
/// manager HTML and are useless in a status line.
const MAX_ERROR_CHARS: usize = 300;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PluginCallStats {
    pub calls: u64,
    pub failures: u64,
    pub last_call_at: Option<String>,
    pub last_success_at: Option<String>,
    pub last_error_at: Option<String>,
    pub last_error: Option<String>,
    pub last_bot_id: Option<String>,
    pub last_function: Option<String>,
    /// Calls per bot id, so the manager can say which bots consume the plugin.
    pub bots: BTreeMap<String, u64>,
    /// Calls per exposed function name.
    pub functions: BTreeMap<String, u64>,
}

#[derive(Debug, Default)]
pub struct PluginUsage {
    entries: RwLock<HashMap<String, PluginCallStats>>,
}

impl PluginUsage {
    pub fn new() -> Self {
        Self::default()
    }

    /// Records one completed `PLUGIN_CALL`, successful or denied. Recording is
    /// best effort: a poisoned lock drops the sample instead of panicking.
    pub fn record(&self, plugin: &str, bot_id: &str, function: &str, error: Option<&str>) {
        let now = chrono::Utc::now().to_rfc3339();
        let mut entries = match self.entries.write() {
            Ok(entries) => entries,
            Err(_) => {
                log::warn!("plugin usage lock poisoned; dropping sample for '{plugin}'");
                return;
            }
        };
        let stats = entries.entry(plugin.to_string()).or_default();
        stats.calls += 1;
        stats.last_call_at = Some(now.clone());
        stats.last_bot_id = Some(bot_id.to_string());
        stats.last_function = Some(function.to_string());
        *stats.bots.entry(bot_id.to_string()).or_insert(0) += 1;
        *stats.functions.entry(function.to_string()).or_insert(0) += 1;
        match error {
            Some(message) => {
                stats.failures += 1;
                stats.last_error_at = Some(now);
                stats.last_error = Some(truncate(message));
            }
            None => {
                stats.last_success_at = Some(now);
            }
        }
    }

    pub fn snapshot(&self) -> HashMap<String, PluginCallStats> {
        self.entries
            .read()
            .map(|entries| entries.clone())
            .unwrap_or_default()
    }

    pub fn get(&self, plugin: &str) -> Option<PluginCallStats> {
        self.entries
            .read()
            .ok()
            .and_then(|entries| entries.get(plugin).cloned())
    }
}

fn truncate(message: &str) -> String {
    let mut text: String = message.chars().take(MAX_ERROR_CHARS).collect();
    if message.chars().count() > MAX_ERROR_CHARS {
        text.push('…');
    }
    text
}

impl PluginRegistry {
    /// Records the outcome of one `PLUGIN_CALL`. Kept synchronous: the Rhai
    /// keyword already owns a temporary runtime for the request itself.
    pub fn record_call(&self, plugin: &str, bot_id: &str, function: &str, error: Option<&str>) {
        self.usage.record(plugin, bot_id, function, error);
    }

    /// Current usage for every plugin this process has seen. A plugin that is
    /// registered but absent here has not been called since boot.
    pub fn usage_snapshot(&self) -> HashMap<String, PluginCallStats> {
        self.usage.snapshot()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_calls_bots_and_functions() {
        let usage = PluginUsage::new();
        usage.record("sample", "bot-1", "lookup", None);
        usage.record("sample", "bot-2", "lookup", Some("plugin is not authorized"));
        usage.record("sample", "bot-1", "create", None);

        let stats = usage.get("sample").expect("sample recorded");
        assert_eq!(stats.calls, 3);
        assert_eq!(stats.failures, 1);
        assert_eq!(stats.bots.get("bot-1"), Some(&2));
        assert_eq!(stats.bots.get("bot-2"), Some(&1));
        assert_eq!(stats.functions.get("lookup"), Some(&2));
        assert_eq!(stats.functions.get("create"), Some(&1));
        assert_eq!(stats.last_bot_id.as_deref(), Some("bot-1"));
        assert_eq!(stats.last_function.as_deref(), Some("create"));
        assert_eq!(stats.last_error.as_deref(), Some("plugin is not authorized"));
        assert!(stats.last_call_at.is_some());
        assert!(stats.last_success_at.is_some());
        assert!(stats.last_error_at.is_some());
    }

    #[test]
    fn snapshot_is_empty_until_a_plugin_is_called() {
        let usage = PluginUsage::new();
        assert!(usage.snapshot().is_empty());
        assert!(usage.get("sample").is_none());
    }

    #[test]
    fn error_text_is_bounded() {
        let usage = PluginUsage::new();
        let long = "x".repeat(MAX_ERROR_CHARS + 50);
        usage.record("sample", "bot-1", "lookup", Some(&long));
        let stats = usage.get("sample").expect("sample recorded");
        let text = stats.last_error.unwrap_or_default();
        assert_eq!(text.chars().count(), MAX_ERROR_CHARS + 1);
        assert!(text.ends_with('…'));
    }
}
