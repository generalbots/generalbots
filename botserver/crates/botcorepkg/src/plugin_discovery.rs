//! #3383 — one discovery step for executable plugin manifests.
//!
//! The Plugin Manager lists what is installed in the bot bucket. Installing a
//! manifest on its own does not make it callable: `PLUGIN_CALL` only sees the
//! global [`PluginRegistry`], which starts empty and accepts a manifest only
//! after the signature, host, permission, bot-scope and work-dir gates pass.
//!
//! This module is the missing link: it reads `plugins/*.json` from the bot
//! bucket, parses the **runtime** manifest schema (`authentication`,
//! `functions[].method/path`), and registers each valid entry. Legacy
//! designer-authored manifests (`auth_type` and `params` instead of
//! `authentication` and `method/path`) are skipped with a debug line — they
//! describe a plugin but cannot execute one.

use std::sync::Arc;

use botlib::traits::DriveRepository;

use super::PluginRegistry;

pub const DISCOVERY_PREFIX: &str = "plugins/";

/// Registers every executable, signed manifest found under `plugins/`.
/// Returns how many entries entered the registry. Individual rejections are
/// logged and never abort the scan: one bad manifest must not hide the rest.
pub async fn discover_from_drive(
    registry: &PluginRegistry,
    repository: Arc<dyn DriveRepository>,
    bucket: &str,
) -> Result<usize, String> {
    let keys = repository
        .list_objects(bucket, Some(DISCOVERY_PREFIX))
        .await
        .map_err(|error| format!("list plugin manifests: {error}"))?;

    let mut registered = 0usize;
    for key in keys {
        if !key.ends_with(".json") {
            continue;
        }
        let text = match repository.get_object(bucket, &key).await {
            Ok(bytes) => match String::from_utf8(bytes) {
                Ok(text) => text,
                Err(_) => {
                    log::warn!("Skipping plugin manifest {key}: not UTF-8");
                    continue;
                }
            },
            Err(error) => {
                log::warn!("Skipping plugin manifest {key}: {error}");
                continue;
            }
        };
        if register_text(registry, &key, &text).await {
            registered += 1;
        }
    }
    Ok(registered)
}

/// #3383 — re-discovery through a synchronous loader.
///
/// The designer state already exposes Drive as a `Fn(bucket, key) ->
/// Result<String, String>` closure, so the Plugin Manager can re-run the same
/// gates without a second `DriveRepository`. `discover_from_drive` and this
/// function share [`register_text`], so a reload can never be more permissive
/// than the boot scan: signature, host, bot scope and work-dir gates apply.
///
/// An empty (or absent) `plugins/` prefix is an empty listing, so a reload
/// reports "0 registered" rather than an error. A listing that really fails
/// (Drive unavailable) stays an error: the caller must not claim success when
/// nothing was read.
pub async fn discover_from_loader<F>(
    registry: &PluginRegistry,
    bucket: &str,
    load: F,
) -> Result<usize, String>
where
    F: Fn(&str, &str) -> Result<String, String>,
{
    let listing = load(bucket, DISCOVERY_PREFIX)
        .map_err(|error| format!("list plugin manifests: {error}"))?;

    let mut registered = 0usize;
    for line in listing.lines() {
        // The repository lists full keys; the designer closure strips the
        // prefix. Accept both shapes so one loader contract covers them.
        let name = line.trim().trim_start_matches(DISCOVERY_PREFIX);
        if name.is_empty() || !name.ends_with(".json") {
            continue;
        }
        let key = format!("{DISCOVERY_PREFIX}{name}");
        let text = match load(bucket, &key) {
            Ok(text) => text,
            Err(error) => {
                log::warn!("Skipping plugin manifest {key}: {error}");
                continue;
            }
        };
        if register_text(registry, &key, &text).await {
            registered += 1;
        }
    }
    Ok(registered)
}

/// Parses one manifest document and registers it behind the fail-closed gates.
/// Designer-schema entries are installable but not executable, so they are
/// skipped with a debug line instead of aborting the scan.
async fn register_text(registry: &PluginRegistry, key: &str, text: &str) -> bool {
    if is_designer_manifest(text) {
        log::debug!(
            "Plugin manifest {key} uses the designer schema; it is installable but not executable by PLUGIN_CALL"
        );
        return false;
    }
    let mut manifest: super::PluginManifest = match serde_json::from_str(text) {
        Ok(manifest) => manifest,
        Err(error) => {
            log::warn!("Skipping plugin manifest {key}: {error}");
            return false;
        }
    };
    if manifest.source_path.is_none() {
        manifest.source_path = Some(key.to_string());
    }
    match registry.register(manifest).await {
        Ok(()) => true,
        Err(error) => {
            log::warn!("Plugin manifest {key} rejected: {error}");
            false
        }
    }
}

/// The designer schema is recognisable by its `auth_type` field; the runtime
/// schema uses `authentication`. Both can live under `plugins/` safely.
fn is_designer_manifest(text: &str) -> bool {
    match serde_json::from_str::<serde_json::Value>(text) {
        Ok(value) => value.get("auth_type").is_some() && value.get("authentication").is_none(),
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn designer_manifests_are_recognised_and_skipped() {
        let designer = r#"{"auth_type":"None","functions":[]}"#;
        assert!(is_designer_manifest(designer));
        let runtime = r#"{"authentication":"BearerToken","functions":[]}"#;
        assert!(!is_designer_manifest(runtime));
        assert!(!is_designer_manifest("not json"));
    }
}
