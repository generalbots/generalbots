//! #4766 — deterministic, idempotent plugin sample fixture seeding.
//!
//! The fixture is static JSON under `fixtures/plugins/`: one signed enabled
//! manifest, one signed disabled manifest and one invalid-signature manifest.
//! The committed signatures use the deterministic test-only key below; a
//! caller with another signing key gets the valid fixtures re-signed before
//! they are written, while the invalid fixture always stays invalid.
//!
//! Seeding is scoped to the supplied Drive bucket (the server-owned bot/tenant
//! bucket) and only writes objects missing from the `plugins/` prefix, so a
//! second run leaves an operator's toggled or removed state untouched.

use std::collections::HashSet;

use axum::extract::State;

use super::*;

/// Hex for the deterministic test-only key bytes `test-signing-key`.
/// Never use this key outside demo/test fixtures.
pub const TEST_PLUGIN_SIGNING_KEY_HEX: &str = "746573742d7369676e696e672d6b6579";
/// Host allowlisted by the sample fixture manifests for runtime tests.
pub const TEST_PLUGIN_ALLOWED_HOST: &str = "api.example.com";

pub const SAMPLE_ENABLED_FIXTURE: &str =
    include_str!("../../fixtures/plugins/sample_enabled_4766.json");
pub const SAMPLE_DISABLED_FIXTURE: &str =
    include_str!("../../fixtures/plugins/sample_disabled_4766.json");
pub const SAMPLE_INVALID_FIXTURE: &str =
    include_str!("../../fixtures/plugins/invalid_signature_4766.json");
pub const SAMPLE_PLUGIN_FIXTURE_METADATA: &str =
    include_str!("../../fixtures/plugins/seed_plugins_4766.json");

struct SampleFixture {
    object_name: &'static str,
    document: &'static str,
    valid: bool,
}

const SAMPLE_FIXTURES: [SampleFixture; 3] = [
    SampleFixture {
        object_name: "sample-crm.json",
        document: SAMPLE_ENABLED_FIXTURE,
        valid: true,
    },
    SampleFixture {
        object_name: "sample-notes.json",
        document: SAMPLE_DISABLED_FIXTURE,
        valid: true,
    },
    SampleFixture {
        object_name: "invalid-signature.json",
        document: SAMPLE_INVALID_FIXTURE,
        valid: false,
    },
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginSeedReport {
    pub bucket: String,
    pub written: Vec<String>,
    pub skipped: Vec<String>,
}

/// Seeds the deterministic plugin fixtures into one server-owned bucket.
///
/// The full object key is always confined to `{DEFAULT_PLUGINS_PREFIX}/`.
/// Existing objects are skipped (never overwritten), so re-running is
/// idempotent and preserves enable/disable or removal decisions.
pub fn seed_sample_plugins(
    bucket: &str,
    load_from_drive: &dyn Fn(&str, &str) -> Result<String, String>,
    write_to_drive: &dyn Fn(&str, &str, &[u8], &str) -> Result<(), String>,
    signing_key_hex: &str,
) -> Result<PluginSeedReport, String> {
    let bucket = bucket.trim();
    if bucket.is_empty() {
        return Err("plugin seed bucket is required".to_string());
    }
    let key = signing_key_hex.trim();
    if key.is_empty() {
        return Err("plugin signing key is required".to_string());
    }
    botcorepkg::plugin::decode_signing_key(key).map_err(|error| error.to_string())?;

    let prefix = format!("{DEFAULT_PLUGINS_PREFIX}/");
    let existing = existing_plugin_names(load_from_drive, bucket, &prefix);
    let mut report = PluginSeedReport {
        bucket: bucket.to_string(),
        written: Vec::new(),
        skipped: Vec::new(),
    };

    for fixture in &SAMPLE_FIXTURES {
        let object_key = format!("{prefix}{}", fixture.object_name);
        if existing.contains(fixture.object_name) {
            report.skipped.push(object_key);
            continue;
        }
        let document = fixture_document(fixture, key)?;
        write_to_drive(bucket, &object_key, document.as_bytes(), "application/json")
            .map_err(|error| format!("write {object_key}: {error}"))?;
        report.written.push(object_key);
    }

    Ok(report)
}

/// Convenience entry point for the server state: uses the server-owned bucket
/// and the configured `GB_PLUGIN_SIGNING_KEY` (fail closed when unset).
pub fn seed_sample_plugins_for_state(
    state: &crate::DesignerState,
) -> Result<PluginSeedReport, String> {
    let key = super::handlers::signing_key()?;
    seed_sample_plugins(
        &state.bucket_name,
        &*state.load_from_drive,
        &*state.write_to_drive,
        &key,
    )
}

fn existing_plugin_names(
    load_from_drive: &dyn Fn(&str, &str) -> Result<String, String>,
    bucket: &str,
    prefix: &str,
) -> HashSet<String> {
    let listing = match load_from_drive(bucket, prefix) {
        Ok(listing) => listing,
        // A missing prefix is an empty plugin directory, matching the loader.
        Err(_) => return HashSet::new(),
    };
    listing
        .lines()
        .filter_map(|line| {
            let trimmed = line.trim().trim_start_matches(prefix);
            if trimmed.is_empty() || !trimmed.ends_with(".json") || trimmed.contains('/') {
                return None;
            }
            Some(trimmed.to_string())
        })
        .collect()
}

fn fixture_document(fixture: &SampleFixture, signing_key_hex: &str) -> Result<String, String> {
    if !fixture.valid || signing_key_hex == TEST_PLUGIN_SIGNING_KEY_HEX {
        return Ok(fixture.document.to_string());
    }
    let mut manifest = parse_manifest(fixture.document)?;
    sign_manifest(&mut manifest, signing_key_hex)?;
    serde_json::to_string_pretty(&manifest).map_err(|error| error.to_string())
}

/// Admin action: seed the sample fixtures into the current server bucket.
pub async fn handle_seed_sample_plugins(
    State(state): State<std::sync::Arc<crate::DesignerState>>,
) -> axum::response::Response {
    use super::handlers::{fragment, handle_list_plugins};
    use super::render;
    use axum::http::StatusCode;

    let key = match super::handlers::signing_key() {
        Ok(key) => key,
        Err(error) => {
            log::warn!("Sample plugin seed refused: {error}");
            let view = handle_list_plugins(State(state.clone())).await.0;
            return fragment(
                StatusCode::FORBIDDEN,
                format!(
                    "{}{view}",
                    render::oob_status(
                        "plugins-signing-required",
                        "warning",
                        "Plugin signing is not configured on the server",
                    )
                ),
            );
        }
    };
    match seed_sample_plugins(
        &state.bucket_name,
        &*state.load_from_drive,
        &*state.write_to_drive,
        &key,
    ) {
        Ok(report) => {
            log::info!(
                "Sample plugins seeded into {}: {} written, {} skipped",
                report.bucket,
                report.written.len(),
                report.skipped.len()
            );
            let view = handle_list_plugins(State(state.clone())).await.0;
            fragment(
                StatusCode::OK,
                format!(
                    "{}{view}",
                    render::oob_status(
                        "plugins-seed-done",
                        "success",
                        "Sample plugins available",
                    )
                ),
            )
        }
        Err(error) => {
            log::error!("Sample plugin seed failed: {error}");
            let view = handle_list_plugins(State(state.clone())).await.0;
            fragment(
                StatusCode::BAD_GATEWAY,
                format!(
                    "{}{view}",
                    render::oob_status(
                        "plugins-seed-failed",
                        "warning",
                        "Could not seed sample plugins",
                    )
                ),
            )
        }
    }
}

#[cfg(test)]
#[path = "seed_tests.rs"]
mod tests;
