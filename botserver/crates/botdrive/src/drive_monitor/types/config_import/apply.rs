//! Write an import plan into the settings store, exactly once (#3240).
//!
//! Two layers keep the shim idempotent:
//!
//! 1. the marker [`IMPORTED_AT_KEY`] — once it exists the file is never read
//!    again, whatever it contains;
//! 2. the write itself — a value that already matches is counted as unchanged
//!    and not written, so a re-run during the same boot cannot duplicate a row.
//!
//! Everything goes through [`SettingsStore`], a two-method trait, so the tests
//! exercise the real logic without a database.

use anyhow::{Context, Result};

use super::plan::ImportPlan;

/// Present once the bot's `config.csv` has been imported.
pub const IMPORTED_AT_KEY: &str = "config-csv-imported-at";
/// SHA-256 of the document that was imported, for the audit trail.
pub const IMPORTED_DIGEST_KEY: &str = "config-csv-imported-digest";
/// Human summary printed in the same log line as the marker.
pub const IMPORTED_SUMMARY_KEY: &str = "config-csv-imported-summary";
/// Durable telemetry state. Only `complete` is evidence that the bot is safe.
pub const IMPORT_STATUS_KEY: &str = "config-csv-import-status";
pub const IMPORT_STATUS_COMPLETE: &str = "complete";
pub const IMPORT_STATUS_FAILED: &str = "failed";

/// The settings store the importer writes to (`bot_configuration` for plain
/// keys, Vault for sensitive ones — `ConfigManager` decides).
pub trait SettingsStore {
    fn read(&self, key: &str) -> Option<String>;
    fn write(&self, key: &str, value: &str) -> Result<()>;
}

/// What a run of [`apply_plan`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApplyReport {
    pub written: usize,
    pub unchanged: usize,
    /// Keys whose write failed; a non-empty list leaves the marker unset so the
    /// next scan retries.
    pub failed: Vec<String>,
}

/// Outcome of one import attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApplyOutcome {
    /// The marker was already present: nothing was read or written.
    AlreadyImported { at: String },
    /// The plan ran (fully or with failures).
    Applied(ApplyReport),
}

fn write_if_changed(store: &dyn SettingsStore, key: &str, value: &str) -> Result<()> {
    if store.read(key).as_deref() == Some(value) {
        return Ok(());
    }
    store.write(key, value)
}

/// Apply `plan` for a bot whose `config.csv` was never imported.
///
/// `now` is an RFC 3339 timestamp supplied by the caller so the tests can pin
/// the marker; the runtime passes the current time.
pub fn apply_plan(store: &dyn SettingsStore, plan: &ImportPlan, now: &str) -> Result<ApplyOutcome> {
    if let Some(at) = store.read(IMPORTED_AT_KEY) {
        // Backfill telemetry for bots migrated by an earlier shim revision.
        // Failure to write telemetry must not make a completed import unsafe
        // to read; the durable completion marker remains authoritative.
        let _ = write_if_changed(store, IMPORT_STATUS_KEY, IMPORT_STATUS_COMPLETE);
        return Ok(ApplyOutcome::AlreadyImported { at });
    }

    let mut report = ApplyReport {
        written: 0,
        unchanged: 0,
        failed: Vec::new(),
    };
    for setting in &plan.imported {
        let key = setting.entry.key.as_str();
        let value = setting.entry.value.as_str();
        if store.read(key).as_deref() == Some(value) {
            report.unchanged += 1;
            continue;
        }
        match store.write(key, value) {
            Ok(()) => report.written += 1,
            Err(err) => {
                log::error!("config.csv import: writing '{key}' failed: {err}");
                report.failed.push(key.to_string());
            }
        }
    }

    // A partially imported file must stay retryable: the marker is the promise
    // that the value reached its owner.
    if report.failed.is_empty() {
        store
            .write(IMPORTED_DIGEST_KEY, &plan.digest)
            .context("writing the config.csv import digest")?;
        store
            .write(IMPORTED_SUMMARY_KEY, &plan.summary())
            .context("writing the config.csv import summary")?;
        store
            .write(IMPORTED_AT_KEY, now)
            .context("writing the config.csv import marker")?;
        write_if_changed(store, IMPORT_STATUS_KEY, IMPORT_STATUS_COMPLETE)
            .context("writing the config.csv import status")?;
    } else {
        // Keep the import retryable while making the reason visible to fleet
        // telemetry without recording any values from the CSV.
        let _ = store.write(IMPORT_STATUS_KEY, IMPORT_STATUS_FAILED);
    }
    Ok(ApplyOutcome::Applied(report))
}
