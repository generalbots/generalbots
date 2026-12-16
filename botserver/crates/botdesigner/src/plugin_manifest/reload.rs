//! #3383 — re-discover executable plugin manifests from Drive on demand.
//!
//! Upload and remove only change Drive. The runtime registry that `PLUGIN_CALL`
//! reads is populated once at boot, so without this action a freshly installed
//! plugin is not callable and a removed one stays reachable until a restart.

use axum::{extract::State, http::StatusCode, response::Response};
use std::sync::Arc;

use super::handlers::{fragment, handle_list_plugins};
use super::render;
use crate::DesignerState;

/// Re-runs the shared discovery step and answers with the refreshed listing.
///
/// Success is `200` with `plugins-reload-done`; a scan that cannot read Drive
/// is `502` and a build without a registry is `501`, both carrying the same
/// fragment plus the matching status region. The client applies the fragment
/// on a non-2xx response, so the browser still explains what happened.
///
/// #3383 — designer-authored manifests are adapted to the runtime schema on
/// the way into the registry, so reload makes a fresh Designer upload callable.
/// Without a signing key or a resolvable bot scope the scan falls back to the
/// runtime-only loader: nothing can be registered unsigned, and a designer
/// manifest cannot be scoped without a bot id.
pub async fn handle_reload_plugins(State(state): State<Arc<DesignerState>>) -> Response {
    let load = state.load_from_drive.clone();
    let bucket = state.bucket_name.clone();
    let registry = match botcorepkg::plugin::global_registry() {
        Some(registry) => registry,
        None => {
            let view = handle_list_plugins(State(state.clone())).await.0;
            return fragment(
                StatusCode::NOT_IMPLEMENTED,
                format!(
                    "{}{view}",
                    render::oob_status(
                        "plugins-reload-unsupported",
                        "warning",
                        "This build cannot re-discover plugins",
                    ),
                ),
            );
        }
    };

    // #3383 — adapt designer manifests in memory before discovery so the same
    // signature, host, bot-scope and work-dir gates apply to both schemas.
    let adapted = match (
        super::handlers::signing_key(),
        super::adapter::default_bot_id(&state),
    ) {
        (Ok(key), Some(bot_id)) => {
            super::adapter::discover_with_adapter(registry, &bucket, &bot_id, &key, &*load).await
        }
        _ => {
            log::warn!(
                "Plugin reload without a signing key or bot scope; designer manifests stay installable but unregistered"
            );
            botcorepkg::plugin::discover_from_loader(registry, &bucket, &*load).await
        }
    };

    match adapted {
        Ok(count) => {
            log::info!("Plugin reload: re-discovered {count} executable manifest(s)");
            let view = handle_list_plugins(State(state.clone())).await.0;
            fragment(
                StatusCode::OK,
                format!(
                    "{}{view}",
                    render::oob_status(
                        "plugins-reload-done",
                        "success",
                        "Plugin registry reloaded",
                    ),
                ),
            )
        }
        Err(error) => {
            log::warn!("Plugin reload failed: {error}");
            let view = handle_list_plugins(State(state.clone())).await.0;
            fragment(
                StatusCode::BAD_GATEWAY,
                format!(
                    "{}{view}",
                    render::oob_status(
                        "plugins-reload-failed",
                        "warning",
                        "Could not reload the plugin registry",
                    ),
                ),
            )
        }
    }
}
