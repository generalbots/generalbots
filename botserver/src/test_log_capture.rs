//! Test-only capture logger for the INFO-line regression tests (#3623).
//!
//! The sensitive-value tests need to observe what a real `info!` call hands to
//! the logger, not just the payload a helper returns. Rust installs one global
//! logger per test binary, so this module provides the single capture logger
//! both `tool_call` and `handle_get_organization` tests share.

use log::{Level, LevelFilter, Log, Metadata, Record};
use std::sync::{Mutex, OnceLock};

static CAPTURED: Mutex<Vec<(Level, String)>> = Mutex::new(Vec::new());

struct CaptureLogger;

impl Log for CaptureLogger {
    fn enabled(&self, _metadata: &Metadata<'_>) -> bool {
        true
    }

    fn log(&self, record: &Record<'_>) {
        if let Ok(mut captured) = CAPTURED.lock() {
            captured.push((record.level(), record.args().to_string()));
        }
    }

    fn flush(&self) {}
}

static LOGGER: CaptureLogger = CaptureLogger;
static INSTALLED: OnceLock<bool> = OnceLock::new();

/// Install the capture logger once and enable every level.
///
/// Returns `true` when this test owns the process-wide logger. When another
/// test already installed one, callers fall back to asserting the exact payload
/// that was handed to `info!`, which is still observable.
pub fn install() -> bool {
    let installed = *INSTALLED.get_or_init(|| log::set_logger(&LOGGER).is_ok());
    log::set_max_level(LevelFilter::Trace);
    installed
}

/// Snapshot of the records captured so far, as `(level, rendered message)`.
pub fn snapshot() -> Vec<(Level, String)> {
    match CAPTURED.lock() {
        Ok(captured) => captured.clone(),
        Err(_) => Vec::new(),
    }
}
