use axum::{
    extract::{Multipart, Path, State},
    http::StatusCode,
    response::{Html, IntoResponse, Response},
    routing::{delete, get, post},
    Router,
};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use uuid::Uuid;

use super::paths::plugin_object_key;
use super::render::{self, ListContext};
use super::{audit, html_escape, load_manifests_from_drive, parse_manifest, sign_manifest};
use crate::DesignerState;

pub(super) fn signing_key() -> Result<String, String> {
    std::env::var("GB_PLUGIN_SIGNING_KEY")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| "plugin signing key is not configured".to_string())
}

/// #3383 — a refusal keeps the exact HTMX fragment the client already parses,
/// but the response carries the status the operation actually had. A scripted
/// client must see `400`/`403`/`502` instead of a misleading `200`, while the
/// browser still receives the `#plugin-list` replacement plus the status region.
pub(super) fn fragment(status: StatusCode, body: String) -> Response {
    (status, Html(body)).into_response()
}

pub async fn handle_list_plugins(State(state): State<Arc<DesignerState>>) -> Html<String> {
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
) -> Response {
    let bucket = &state.bucket_name;
    let plugins = match load_manifests_from_drive(bucket, &state.load_from_drive) {
        Ok(plugins) => plugins,
        Err(error) => {
            log::error!("Failed to load plugins for toggle: {error}");
            return handle_list_plugins(State(state.clone()))
                .await
                .into_response();
        }
    };

    let mut notice = String::new();
    let mut failure: Option<StatusCode> = None;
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
                return fragment(StatusCode::FORBIDDEN, format!("{notice}{view}"));
            }
        };
        let manifest_path = match plugin_object_key(bucket, &updated.name) {
            Ok(path) => path,
            Err(error) => {
                log::error!("Refusing to save plugin manifest with unsafe name: {error}");
                audit::record("denied", &updated.name, "unsafe manifest name");
                let view = handle_list_plugins(State(state.clone())).await.0;
                return fragment(StatusCode::BAD_REQUEST, view);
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
            return fragment(StatusCode::INTERNAL_SERVER_ERROR, format!("{notice}{view}"));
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
                        failure = Some(StatusCode::BAD_GATEWAY);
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
                failure = Some(StatusCode::INTERNAL_SERVER_ERROR);
                notice = render::oob_status(
                    "plugins-toggle-failed",
                    "warning",
                    "Could not change the plugin state",
                );
            }
        }
    }

    let view = handle_list_plugins(State(state.clone())).await.0;
    let status = match failure {
        Some(status) => status,
        None => StatusCode::OK,
    };
    fragment(status, format!("{notice}{view}"))
}

pub async fn handle_remove_plugin(
    State(state): State<Arc<DesignerState>>,
    Path(plugin_id): Path<Uuid>,
) -> Response {
    let bucket = &state.bucket_name;
    let plugins = match load_manifests_from_drive(bucket, &state.load_from_drive) {
        Ok(plugins) => plugins,
        Err(error) => {
            log::error!("Failed to load plugins for removal: {error}");
            return handle_list_plugins(State(state.clone()))
                .await
                .into_response();
        }
    };

    let mut notice = String::new();
    let mut failure: Option<StatusCode> = None;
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
                    log::info!("Plugin removed: {} from bucket {}", manifest.name, bucket);
                    // #3383 — removal must also leave the runtime registry, or
                    // `PLUGIN_CALL` keeps resolving a manifest that no longer
                    // exists in Drive. `unregister` only drops the map entry.
                    if let Some(registry) = botcorepkg::plugin::global_registry() {
                        registry.unregister(&manifest.name).await;
                    }
                    audit::record("remove", &manifest.name, &manifest.version);
                    notice = render::oob_status("plugins-remove-done", "success", "Plugin removed");
                }
                Err(error) => {
                    log::error!("Failed to remove plugin manifest: {error}");
                    audit::record("denied", &manifest.name, "Drive delete failed");
                    failure = Some(StatusCode::BAD_GATEWAY);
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
                failure = Some(StatusCode::BAD_REQUEST);
                notice = render::oob_status(
                    "plugins-remove-failed",
                    "warning",
                    "Could not remove the plugin",
                );
            }
        }
    }

    let view = handle_list_plugins(State(state.clone())).await.0;
    let status = match failure {
        Some(status) => status,
        None => StatusCode::OK,
    };
    fragment(status, format!("{notice}{view}"))
}

pub async fn handle_upload_manifest(
    State(state): State<Arc<DesignerState>>,
    mut multipart: Multipart,
) -> Response {
    let bucket = state.bucket_name.clone();
    let mut uploaded: Option<Vec<u8>> = None;

    while let Ok(Some(field)) = multipart.next_field().await {
        if field.name() == Some("manifest") {
            match field.bytes().await {
                Ok(bytes) => uploaded = Some(bytes.to_vec()),
                Err(error) => {
                    return fragment(
                        StatusCode::BAD_REQUEST,
                        upload_error(
                            "plugins-upload-error-file",
                            "Could not read the uploaded file.",
                            Some(error.to_string().as_str()),
                        ),
                    )
                }
            }
            break;
        }
    }

    let Some(bytes) = uploaded else {
        return fragment(
            StatusCode::BAD_REQUEST,
            upload_error("plugins-upload-error-missing", "Choose a .json manifest to upload.", None),
        );
    };
    let text = match String::from_utf8(bytes) {
        Ok(text) => text,
        Err(_) => {
            return fragment(
                StatusCode::BAD_REQUEST,
                upload_error("plugins-upload-error-encoding", "The manifest must be UTF-8 JSON.", None),
            )
        }
    };
    let mut manifest = match parse_manifest(&text) {
        Ok(manifest) => manifest,
        Err(error) => {
            return fragment(
                StatusCode::BAD_REQUEST,
                upload_error("plugins-upload-error-invalid", "The manifest is invalid.", Some(error.as_str())),
            )
        }
    };
    let key = match signing_key() {
        Ok(key) => key,
        Err(error) => {
            audit::record("denied", &manifest.name, "signing not configured");
            return fragment(StatusCode::FORBIDDEN, render::signing_missing_panel(&error));
        }
    };

    // The name becomes the Drive object key; keep the path gate before any
    // write even though `plugin_object_key` checks again below.
    if manifest.name.contains('/') || manifest.name.contains('\\') || manifest.name.contains("..") {
        audit::record("denied", &manifest.name, "unsafe manifest name");
        return fragment(
            StatusCode::BAD_REQUEST,
            upload_error("plugins-upload-error-name", "The plugin name must not contain path separators.", None),
        );
    }
    if let Err(error) = sign_manifest(&mut manifest, &key) {
        audit::record("denied", &manifest.name, "signing failed");
        return fragment(
            StatusCode::INTERNAL_SERVER_ERROR,
            upload_error("plugins-upload-error-sign", "Could not sign the manifest.", Some(error.as_str())),
        );
    }

    let path = match plugin_object_key(&bucket, &manifest.name) {
        Ok(path) => path,
        Err(error) => {
            return fragment(
                StatusCode::BAD_REQUEST,
                upload_error("plugins-upload-error-path", "The manifest path is unsafe.", Some(error.as_str())),
            )
        }
    };
    let json = match serde_json::to_string_pretty(&manifest) {
        Ok(json) => json,
        Err(error) => {
            return fragment(
                StatusCode::INTERNAL_SERVER_ERROR,
                upload_error(
                    "plugins-upload-error-serialize",
                    "Could not serialize the manifest.",
                    Some(error.to_string().as_str()),
                ),
            )
        }
    };
    if let Err(error) = (state.write_to_drive)(&bucket, &path, json.as_bytes(), "application/json")
    {
        log::error!("Failed to persist uploaded plugin manifest: {error}");
        audit::record("denied", &manifest.name, "Drive write failed");
        return fragment(
            StatusCode::BAD_GATEWAY,
            upload_error("plugins-upload-error-save", "Could not save the manifest.", Some(error.as_str())),
        );
    }

    log::info!(
        "Uploaded signed plugin manifest: {} v{}",
        manifest.name,
        manifest.version
    );

    // #3383 — installation must reach the runtime registry too, otherwise a
    // designer upload is listed as installed but `PLUGIN_CALL` answers
    // "plugin is not authorized" until a reload. The adapter derives the bot
    // scope and source path from server-owned state and re-signs the runtime
    // shape; a failure is logged but does not undo the Drive install.
    if let Some(registry) = botcorepkg::plugin::global_registry() {
        match super::adapter::default_bot_id(&state) {
            Some(bot_id) => {
                if let Err(error) =
                    super::adapter::register_uploaded(registry, &manifest, &bot_id, &path, &key)
                        .await
                {
                    log::error!(
                        "Uploaded plugin '{}' could not enter the runtime registry: {error}",
                        manifest.name
                    );
                }
            }
            None => log::warn!(
                "Plugin '{}' installed but the default bot scope is unavailable",
                manifest.name
            ),
        }
    }

    audit::record("install", &manifest.name, &manifest.version);
    let view = render_listing(&state, Some("installed")).await;
    fragment(
        StatusCode::OK,
        format!(
            "{}{}",
            render::oob_status("plugins-install-done", "success", "Plugin installed"),
            view
        ),
    )
}

fn upload_error(key: &str, fallback: &str, detail: Option<&str>) -> String {
    let detail_html = match detail.map(str::trim).filter(|value| !value.is_empty()) {
        Some(detail) => format!(
            r##"<code data-plugin-error-detail>{}</code>"##,
            html_escape(detail)
        ),
        None => String::new(),
    };
    format!(
        r##"<div id="plugin-list" data-plugin-upload="denied" data-support="supported" data-plugin-error="{key}"><div class="alert alert-error" role="alert"><span data-i18n="{key}">{fallback}</span>{detail}</div></div>"##,
        key = key,
        fallback = html_escape(fallback),
        detail = detail_html,
    )
}

pub use super::page::handle_plugins_page;
pub use super::reload::handle_reload_plugins;

pub fn configure_plugin_routes() -> Router<Arc<DesignerState>> {
    Router::new()
        .route("/api/ui/plugins", get(handle_list_plugins))
        .route("/api/ui/plugins/:id/toggle", post(handle_toggle_plugin))
        .route("/api/ui/plugins/:id", delete(handle_remove_plugin))
        .route("/api/ui/plugins/upload", post(handle_upload_manifest))
        .route("/api/ui/plugins/reload", post(handle_reload_plugins))
        .route("/api/ui/plugins/sample", post(super::seed::handle_seed_sample_plugins))
        .route("/suite/plugins", get(handle_plugins_page))
}

#[cfg(test)]
#[path = "handlers_tests.rs"]
mod tests;
