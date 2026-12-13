use axum::{
    extract::{Multipart, Path, State},
    response::{Html, IntoResponse},
    routing::{delete, get, post},
    Router,
};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use uuid::Uuid;

use crate::DesignerState;
use super::render::{self, ListContext};
use super::{
    audit, html_escape, load_manifests_from_drive, parse_manifest, sign_manifest,
    DEFAULT_PLUGINS_PREFIX,
};

/// #2832 — `PluginStateEntry` deliberately does not carry the Drive source
/// object key, so the toggle/remove sinks must rebuild it. Rebuilding is only
/// safe if the manifest name is first reduced to a strict slug: without this
/// check a signed manifest named `"../start"` made the sink write/delete an
/// object outside the server-owned `plugins/` prefix.
///
/// Rejects `..`, `/`, `\` and NUL explicitly, then enforces an ASCII allowlist
/// so no other separator, control character or absolute-path marker survives.
fn manifest_slug(name: &str) -> Result<&str, String> {
    if name.is_empty() {
        return Err("Plugin manifest name is empty".to_string());
    }
    if name.len() > 128 {
        return Err("Plugin manifest name is too long".to_string());
    }
    for forbidden in ["..", "/", "\\", "\0"] {
        if name.contains(forbidden) {
            return Err(format!(
                "Plugin manifest name contains forbidden sequence {forbidden:?}"
            ));
        }
    }
    let bytes = name.as_bytes();
    if !bytes[0].is_ascii_alphanumeric() {
        return Err("Plugin manifest name must start with a letter or digit".to_string());
    }
    if !bytes
        .iter()
        .all(|&b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
    {
        return Err("Plugin manifest name contains invalid characters".to_string());
    }
    Ok(name)
}

/// Builds the Drive object key from the **server-owned** bucket and a strictly
/// validated manifest slug. The bucket argument must come from
/// `state.bucket_name` (server config, never the query string); the returned
/// key is always confined to `{DEFAULT_PLUGINS_PREFIX}/<slug>.json`.
fn plugin_object_key(bucket: &str, name: &str) -> Result<String, String> {
    if bucket.is_empty() {
        return Err("Drive bucket is empty".to_string());
    }
    let slug = manifest_slug(name)?;
    Ok(format!("{DEFAULT_PLUGINS_PREFIX}/{slug}.json"))
}

fn signing_key() -> Result<String, String> {
    std::env::var("GB_PLUGIN_SIGNING_KEY")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| "plugin signing key is not configured".to_string())
}

pub async fn handle_list_plugins(
    State(state): State<Arc<DesignerState>>,
) -> Html<String> {
    Html(render_listing(&state, None).await)
}

/// One renderer for GET and for the POST /upload response. `upload` carries
/// the installation marker so the client never treats an error panel as an
/// installed plugin (#3525).
async fn render_listing(state: &Arc<DesignerState>, upload: Option<&str>) -> String {
    let bucket = &state.bucket_name;
    let plugins = match load_manifests_from_drive(bucket, &state.load_from_drive) {
        Ok(plugins) => plugins,
        Err(error) => {
            log::error!("Failed to list plugins: {error}");
            Vec::new()
        }
    };

    // #3383 — installation is not usage. Read the runtime registry so each
    // card can say used / unused / unknown, with the bots and functions that
    // reached it and the last error.
    let (registered, usage) = match botcorepkg::plugin::global_registry() {
        Some(registry) => {
            let names: HashSet<String> = registry
                .list()
                .await
                .into_iter()
                .map(|manifest| manifest.name)
                .collect();
            (names, registry.usage_snapshot())
        }
        None => (HashSet::new(), HashMap::new()),
    };
    let context = ListContext {
        signing_configured: super::signing_configured(),
        usage: &usage,
        registered: &registered,
    };

    render::render_list(&plugins, &context, upload)
}

pub async fn handle_toggle_plugin(
    State(state): State<Arc<DesignerState>>,
    Path(plugin_id): Path<Uuid>,
) -> impl IntoResponse {
    let bucket = &state.bucket_name;
    let plugins = match load_manifests_from_drive(bucket, &state.load_from_drive) {
        Ok(plugins) => plugins,
        Err(error) => {
            log::error!("Failed to load plugins for toggle: {error}");
            return handle_list_plugins(State(state.clone())).await;
        }
    };

    let mut notice = String::new();
    let mut matched = None;
    for entry in &plugins {
        if entry.manifest.id == plugin_id {
            matched = Some(entry.manifest.clone());
            break;
        }
    }

    if let Some(mut updated) = matched {
        let key = match signing_key() {
            Ok(key) => key,
            Err(error) => {
                log::warn!("Toggle refused for '{}': {error}", updated.name);
                audit::record("denied", &updated.name, "signing not configured");
                notice = render::oob_status(
                    "plugins-signing-required",
                    "warning",
                    "Plugin signing is not configured on the server",
                );
                let view = handle_list_plugins(State(state.clone())).await.0;
                return Html(format!("{notice}{view}"));
            }
        };
        let manifest_path = match plugin_object_key(bucket, &updated.name) {
            Ok(path) => path,
            Err(error) => {
                log::error!("Refusing to save plugin manifest with unsafe name: {error}");
                audit::record("denied", &updated.name, "unsafe manifest name");
                let view = handle_list_plugins(State(state.clone())).await.0;
                return Html(view);
            }
        };
        updated.enabled = !updated.enabled;
        // #3383 regression: `enabled` is inside the signed payload. Writing it
        // without a new signature made the loader reject the manifest on the
        // next read, so "disable" silently uninstalled the plugin.
        if let Err(error) = sign_manifest(&mut updated, &key) {
            log::error!("Failed to re-sign plugin '{}': {error}", updated.name);
            audit::record("denied", &updated.name, "re-sign failed");
            notice = render::oob_status(
                "plugins-toggle-failed",
                "warning",
                "Could not change the plugin state",
            );
            let view = handle_list_plugins(State(state.clone())).await.0;
            return Html(format!("{notice}{view}"));
        }

        match serde_json::to_string_pretty(&updated) {
            Ok(json) => {
                match (state.write_to_drive)(
                    bucket,
                    &manifest_path,
                    json.as_bytes(),
                    "application/json",
                ) {
                    Ok(()) => {
                        let action = if updated.enabled { "enable" } else { "disable" };
                        audit::record(action, &updated.name, &updated.version);
                        notice = render::oob_status(
                            "plugins-toggle-done",
                            "success",
                            "Plugin state saved",
                        );
                    }
                    Err(error) => {
                        log::error!("Failed to save plugin toggle state: {error}");
                        audit::record("denied", &updated.name, "Drive write failed");
                        notice = render::oob_status(
                            "plugins-toggle-failed",
                            "warning",
                            "Could not change the plugin state",
                        );
                    }
                }
            }
            Err(error) => {
                log::error!("Failed to serialize plugin manifest: {error}");
                audit::record("denied", &updated.name, "serialize failed");
                notice = render::oob_status(
                    "plugins-toggle-failed",
                    "warning",
                    "Could not change the plugin state",
                );
            }
        }
    }

    let view = handle_list_plugins(State(state.clone())).await.0;
    Html(format!("{notice}{view}"))
}

pub async fn handle_remove_plugin(
    State(state): State<Arc<DesignerState>>,
    Path(plugin_id): Path<Uuid>,
) -> impl IntoResponse {
    let bucket = &state.bucket_name;
    let plugins = match load_manifests_from_drive(bucket, &state.load_from_drive) {
        Ok(plugins) => plugins,
        Err(error) => {
            log::error!("Failed to load plugins for removal: {error}");
            return handle_list_plugins(State(state.clone())).await;
        }
    };

    let mut notice = String::new();
    let mut matched = None;
    for entry in &plugins {
        if entry.manifest.id == plugin_id {
            matched = Some(entry.manifest.clone());
            break;
        }
    }

    if let Some(manifest) = matched {
        match plugin_object_key(bucket, &manifest.name) {
            Ok(manifest_path) => match (state.delete_from_drive)(bucket, &manifest_path) {
                Ok(()) => {
                    log::info!(
                        "Plugin removed: {} from bucket {}",
                        manifest.name,
                        bucket
                    );
                    audit::record("remove", &manifest.name, &manifest.version);
                    notice = render::oob_status(
                        "plugins-remove-done",
                        "success",
                        "Plugin removed",
                    );
                }
                Err(error) => {
                    log::error!("Failed to remove plugin manifest: {error}");
                    audit::record("denied", &manifest.name, "Drive delete failed");
                    notice = render::oob_status(
                        "plugins-remove-failed",
                        "warning",
                        "Could not remove the plugin",
                    );
                }
            },
            Err(error) => {
                log::error!("Refusing to remove plugin manifest with unsafe name: {error}");
                audit::record("denied", &manifest.name, "unsafe manifest name");
                notice = render::oob_status(
                    "plugins-remove-failed",
                    "warning",
                    "Could not remove the plugin",
                );
            }
        }
    }

    let view = handle_list_plugins(State(state.clone())).await.0;
    Html(format!("{notice}{view}"))
}

pub async fn handle_upload_manifest(
    State(state): State<Arc<DesignerState>>,
    mut multipart: Multipart,
) -> Html<String> {
    let bucket = state.bucket_name.clone();
    let mut uploaded: Option<Vec<u8>> = None;

    while let Ok(Some(field)) = multipart.next_field().await {
        if field.name() == Some("manifest") {
            match field.bytes().await {
                Ok(bytes) => uploaded = Some(bytes.to_vec()),
                Err(error) => {
                    return Html(upload_error(&format!(
                        "Could not read the uploaded file: {error}"
                    )))
                }
            }
            break;
        }
    }

    let Some(bytes) = uploaded else {
        return Html(upload_error("Choose a .json manifest to upload."));
    };
    let text = match String::from_utf8(bytes) {
        Ok(text) => text,
        Err(_) => return Html(upload_error("The manifest must be UTF-8 JSON.")),
    };
    let mut manifest = match parse_manifest(&text) {
        Ok(manifest) => manifest,
        Err(error) => return Html(upload_error(&format!("Invalid manifest: {error}"))),
    };
    let key = match signing_key() {
        Ok(key) => key,
        Err(error) => {
            audit::record("denied", &manifest.name, "signing not configured");
            return Html(render::signing_missing_panel(&format!(
                "Plugin signing is not configured on the server: {error}"
            )));
        }
    };

    // The name becomes the Drive object key; keep the path gate before any
    // write even though `plugin_object_key` checks again below.
    if manifest.name.contains('/')
        || manifest.name.contains('\\')
        || manifest.name.contains("..")
    {
        audit::record("denied", &manifest.name, "unsafe manifest name");
        return Html(upload_error("The plugin name must not contain path separators."));
    }
    if let Err(error) = sign_manifest(&mut manifest, &key) {
        audit::record("denied", &manifest.name, "signing failed");
        return Html(upload_error(&format!("Could not sign the manifest: {error}")));
    }

    let path = match plugin_object_key(&bucket, &manifest.name) {
        Ok(path) => path,
        Err(error) => return Html(upload_error(&format!("Unsafe manifest path: {error}"))),
    };
    let json = match serde_json::to_string_pretty(&manifest) {
        Ok(json) => json,
        Err(error) => return Html(upload_error(&format!("Could not serialize manifest: {error}"))),
    };
    if let Err(error) = (state.write_to_drive)(&bucket, &path, json.as_bytes(), "application/json")
    {
        log::error!("Failed to persist uploaded plugin manifest: {error}");
        audit::record("denied", &manifest.name, "Drive write failed");
        return Html(upload_error(&format!("Could not save the manifest: {error}")));
    }

    log::info!(
        "Uploaded signed plugin manifest: {} v{}",
        manifest.name,
        manifest.version
    );
    audit::record("install", &manifest.name, &manifest.version);
    let view = render_listing(&state, Some("installed")).await;
    Html(format!(
        "{}{}",
        render::oob_status("plugins-install-done", "success", "Plugin installed"),
        view
    ))
}

fn upload_error(message: &str) -> String {
    format!(
        r##"<div id="plugin-list" data-plugin-upload="denied"><div class="alert alert-error" role="alert">{}</div></div>"##,
        html_escape(message)
    )
}

pub use super::page::handle_plugins_page;

pub fn configure_plugin_routes() -> Router<Arc<DesignerState>> {
    Router::new()
        .route("/api/ui/plugins", get(handle_list_plugins))
        .route("/api/ui/plugins/:id/toggle", post(handle_toggle_plugin))
        .route("/api/ui/plugins/:id", delete(handle_remove_plugin))
        .route("/api/ui/plugins/upload", post(handle_upload_manifest))
        .route("/suite/plugins", get(handle_plugins_page))
}

#[cfg(test)]
mod tests {
    use super::super::DEFAULT_PLUGINS_PREFIX;
    use super::{manifest_slug, plugin_object_key};

    #[test]
    fn manifest_slug_accepts_safe_names() {
        for name in ["sample", "my-plugin", "my_plugin", "v1.2.3", "a"] {
            assert_eq!(manifest_slug(name).ok(), Some(name));
        }
    }

    #[test]
    fn manifest_slug_rejects_traversal_and_absolute_payloads() {
        for name in [
            "../start",
            "..",
            "a/../b",
            "a/b",
            "a\\b",
            "C:\\windows\\system32",
            "/etc/passwd",
            "a\0b",
            "",
            ".hidden",
            "with space",
        ] {
            assert!(manifest_slug(name).is_err(), "must reject {name:?}");
        }
    }

    #[test]
    fn plugin_object_key_is_confined_to_plugins_prefix() {
        let key = plugin_object_key("botbucket", "sample").expect("valid slug");
        assert_eq!(key, format!("{DEFAULT_PLUGINS_PREFIX}/sample.json"));
        assert!(key.starts_with(&format!("{DEFAULT_PLUGINS_PREFIX}/")));
        assert!(!key.contains(".."));

        for name in ["../start", "/etc/passwd", "a\\b", "a\0b"] {
            assert!(
                plugin_object_key("botbucket", name).is_err(),
                "must not build a key from {name:?}"
            );
        }
        assert!(plugin_object_key("", "sample").is_err());
    }
}
