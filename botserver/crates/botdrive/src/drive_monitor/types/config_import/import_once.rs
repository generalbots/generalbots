//! The Drive side of the shim: read one bot's `config.csv` and import it once.
//!
//! Replaces `sync_bot_config`, which re-read the file on every scan and kept
//! the CSV a live source. This entry point runs at most once per bot, logs every
//! row it imports and every row it reports, then records the marker so the file
//! is never read again (#3240).
//!
//! Two records keep the monitor quiet: the marker row in the settings store
//! survives restarts and says the file was imported; the in-process set below
//! says this process already reported the bot. So the second boot prints one
//! `already imported` line per bot and does no further work, and every later
//! scan returns before it touches the database.

use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};

use botcore::config::ConfigManager;

use super::apply::{apply_plan, ApplyOutcome, SettingsStore, IMPORTED_AT_KEY};
use super::mapping::{mapping_problems, KEY_ROWS};
use super::plan::plan_from_content;
use crate::drive_monitor::DriveMonitor;

/// Bots this process has already decided about, keyed by `bucket/bot`.
fn logged_bots() -> &'static Mutex<HashSet<String>> {
    static LOGGED: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    LOGGED.get_or_init(|| Mutex::new(HashSet::new()))
}

/// True the first time `key` is seen in this process, false afterwards.
///
/// A poisoned lock must not silence the log, so a poisoned mutex is reported and
/// treated as "seen": re-running the import is worse than repeating a line.
pub(super) fn first_time(key: &str) -> bool {
    match logged_bots().lock() {
        Ok(mut logged) => logged.insert(key.to_string()),
        Err(err) => {
            log::warn!("config.csv import log state is unusable, treating {key} as seen: {err}");
            false
        }
    }
}

/// True once [`first_time`] recorded `key`.
fn already_logged(key: &str) -> bool {
    match logged_bots().lock() {
        Ok(logged) => logged.contains(key),
        Err(err) => {
            log::warn!("config.csv import log state is unusable, retrying {key}: {err}");
            false
        }
    }
}

/// `ConfigManager` behind [`SettingsStore`]: plain keys land in
/// `bot_configuration`, sensitive ones in the bot's Vault path.
struct ConfigStore<'a> {
    manager: &'a ConfigManager,
    bot_id: uuid::Uuid,
    branch_id: Option<uuid::Uuid>,
}

impl SettingsStore for ConfigStore<'_> {
    fn read(&self, key: &str) -> Option<String> {
        self.manager.get_bot_config_value(&self.bot_id, key).ok()
    }

    fn write(&self, key: &str, value: &str) -> anyhow::Result<()> {
        self.manager
            .set_config_with_branch(&self.bot_id, key, value, self.branch_id)
            .map_err(|e| anyhow::anyhow!("settings store rejected '{key}': {e}"))
    }
}

impl DriveMonitor {
    /// Import the bot's `config.csv` into its new owners, once.
    ///
    /// Safe to call on every scan: the marker turns the second call into a
    /// no-op, the in-process set turns the third into a return, and the file row
    /// is marked indexed either way, so the monitor does not re-resolve a
    /// retired file forever.
    pub(crate) async fn import_config_csv_once(
        &self,
        bot_name: &str,
        s3_key: &str,
        etag: Option<String>,
    ) {
        let key = format!("{}/{bot_name}", self.bucket_name);
        if already_logged(&key) {
            return;
        }
        let full_key = format!("{}.gbai/{}", bot_name, self.strip_prefix(s3_key));
        let manager = ConfigManager::new(self.state.conn.clone());
        let store = ConfigStore {
            manager: &manager,
            bot_id: self.bot_id,
            branch_id: self.resolve_branch_id(),
        };

        if let Some(at) = store.read(IMPORTED_AT_KEY) {
            log::info!(
                "config.csv import for bot {bot_name}: already imported at {at}, \
                 nothing changed — set the value in its new owner (#3240)"
            );
            first_time(&key);
            self.mark_config_indexed(&full_key, etag);
            return;
        }

        let Some(s3) = &self.state.drive else {
            log::error!("S3 client not available for the config.csv import of {bot_name}");
            return;
        };
        let data = match s3.get_object_direct(&self.bucket_name, s3_key).await {
            Ok(data) => data,
            Err(err) => {
                log::error!(
                    "Failed to download config.csv from {}/{s3_key}: {err}",
                    self.bucket_name
                );
                return;
            }
        };
        let content = match String::from_utf8(data) {
            Ok(content) => content,
            Err(err) => {
                log::error!("config.csv of {bot_name} is not UTF-8, nothing imported: {err}");
                first_time(&key);
                self.mark_config_indexed(&full_key, etag);
                return;
            }
        };

        // A broken table would drop keys without an owner, so it is checked
        // here rather than trusted: the log line is the only warning an
        // operator gets.
        if let Err(problem) = mapping_problems(&KEY_ROWS) {
            log::error!(
                "config.csv key table is inconsistent, keys may be reported wrongly: {problem:?}"
            );
        }
        let plan = plan_from_content(&content);
        log::info!(
            "config.csv import for bot {bot_name} (#3240): {}",
            plan.summary()
        );
        for setting in &plan.imported {
            log::info!(
                "config.csv '{}' -> {} — {}",
                setting.entry.key,
                setting.target.owner_label(),
                setting.note
            );
        }
        for dropped in &plan.dropped {
            log::warn!(
                "config.csv '{}' not imported: {} — set it in {}",
                dropped.key,
                dropped.reason.label(),
                dropped.owner
            );
        }

        let now = chrono::Utc::now().to_rfc3339();
        match apply_plan(&store, &plan, &now) {
            Ok(ApplyOutcome::Applied(report)) => {
                log::info!(
                    "config.csv import for bot {bot_name} done: {} written, {} already equal, {} failed",
                    report.written,
                    report.unchanged,
                    report.failed.len()
                );
                // A partial import stays retryable: only a complete one is
                // reported as done, so the next scan tries the failed keys.
                if report.failed.is_empty() {
                    first_time(&key);
                }
            }
            Ok(ApplyOutcome::AlreadyImported { at }) => {
                log::info!(
                    "config.csv import for bot {bot_name} skipped: already imported at {at}"
                );
                first_time(&key);
            }
            Err(err) => log::error!("config.csv import for bot {bot_name} failed: {err:#}"),
        }
        self.mark_config_indexed(&full_key, etag);
    }

    fn mark_config_indexed(&self, full_key: &str, etag: Option<String>) {
        if let Err(err) = self.file_repo.mark_indexed(full_key, etag) {
            log::warn!("Failed to mark {full_key} indexed: {err}");
        }
    }
}
