//! Sample-file writer for the Q04 harness contract (#4718).
//!
//! Writes the seven numeric fields plus the boolean `fallback_used` provenance
//! flag the harness merges into its sample; document text, metadata and raw
//! bytes are never written here.

use super::metrics::Metrics;
use serde_json::json;
use std::fs;
use std::path::Path;

pub(crate) fn write(path: &Path, metrics: &Metrics) -> Result<(), String> {
    metrics.validate()?;
    let document = json!({
        "decoded_bytes": metrics.decoded_bytes,
        "open_latency_ms": metrics.open_latency_ms,
        "first_viewport_ms": metrics.first_viewport_ms,
        "edit_latency_ms": metrics.edit_latency_ms,
        "save_latency_ms": metrics.save_latency_ms,
        "cancellation_time_ms": metrics.cancellation_time_ms,
        "bytes_rewritten": metrics.bytes_rewritten,
        "fallback_used": metrics.fallback_used,
    });
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|error| format!("{}: {error}", parent.display()))?;
        }
    }
    let mut text = serde_json::to_string_pretty(&document)
        .map_err(|error| format!("{}: {error}", path.display()))?;
    text.push('\n');
    fs::write(path, text).map_err(|error| format!("{}: {error}", path.display()))
}
