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
        if is_designer_manifest(&text) {
            log::debug!(
                "Plugin manifest {key} uses the designer schema; it is installable but not executable by PLUGIN_CALL"
            );
            continue;
        }
        let mut manifest: super::PluginManifest = match serde_json::from_str(&text) {
            Ok(manifest) => manifest,
            Err(error) => {
                log::warn!("Skipping plugin manifest {key}: {error}");
                continue;
            }
        };
        if manifest.source_path.is_none() {
            manifest.source_path = Some(key.clone());
        }
        match registry.register(manifest).await {
            Ok(()) => registered += 1,
            Err(error) => log::warn!("Plugin manifest {key} rejected: {error}"),
        }
    }
    Ok(registered)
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
