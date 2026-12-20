//! Canonical `/shared/*` asset route plus legacy alias resolution (#4569).
//!
//! The allowlist lives in `botcontracts::ui`/`botscale::surfaces`; this module
//! only serves mapped files with safe path resolution and pinned MIME types.

use axum::{
    extract::Path,
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use serde_json::{json, Value};

#[cfg(not(feature = "embed-ui"))]
use crate::ui_server::constants::get_ui_root;
#[cfg(feature = "embed-ui")]
use crate::ui_server::constants::Assets;
#[cfg(not(feature = "embed-ui"))]
use crate::ui_server::safe_path::resolve_static_path;

fn asset_response(
    bytes: Vec<u8>,
    content_type: &str,
    no_store: bool,
) -> Response {
    let mut builder = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, content_type);
    if no_store {
        builder = builder.header(header::CACHE_CONTROL, "no-store");
    }
    match builder.body(axum::body::Body::from(bytes)) {
        Ok(response) => response,
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

/// `/shared/*path` on suite, cloud and login routers. Unknown paths are 404;
/// private/application trees are never mapped by this handler.
pub async fn serve_shared_asset(Path(path): Path<String>) -> Response {
    let request_path = format!("/shared/{}", path.trim_start_matches('/'));
    let Some(route) = botscale::surfaces::resolve_asset_route(&request_path) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    #[cfg(feature = "embed-ui")]
    {
        match Assets::get(&route.source_path) {
            Some(content) => asset_response(
                content.data.to_vec(),
                &route.content_type,
                route.no_store,
            ),
            None => StatusCode::NOT_FOUND.into_response(),
        }
    }
    #[cfg(not(feature = "embed-ui"))]
    {
        let ui_root = get_ui_root();
        let candidate = ui_root.join(route.source_path.as_str());
        let Some(safe_path) = resolve_static_path(&ui_root, &candidate) else {
            return StatusCode::NOT_FOUND.into_response();
        };
        match tokio::fs::read(&safe_path).await {
            Ok(bytes) => asset_response(bytes, &route.content_type, route.no_store),
            Err(_) => StatusCode::NOT_FOUND.into_response(),
        }
    }
}

fn ready_payload(surface: &str) -> (StatusCode, Value) {
    let draining = std::env::var("GB_DRAINING")
        .map(|value| value == "1" || value.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    let status = if draining {
        StatusCode::SERVICE_UNAVAILABLE
    } else {
        StatusCode::OK
    };
    (
        status,
        json!({
            "status": if draining { "draining" } else { "ok" },
            "surface": surface,
            "version": env!("CARGO_PKG_VERSION"),
            "draining": draining,
        }),
    )
}

pub async fn suite_ready() -> (StatusCode, Json<Value>) {
    let (status, payload) = ready_payload("suite");
    (status, Json(payload))
}

pub async fn cloud_ready() -> (StatusCode, Json<Value>) {
    let (status, payload) = ready_payload("cloud");
    (status, Json(payload))
}

pub async fn login_ready() -> (StatusCode, Json<Value>) {
    let (status, payload) = ready_payload("login");
    (status, Json(payload))
}
