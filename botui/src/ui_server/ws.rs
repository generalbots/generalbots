use axum::{
    extract::{
        ws::{Message as AxumMessage, WebSocket, WebSocketUpgrade},
        OriginalUri, Query, State,
    },
    response::IntoResponse,
};
use futures_util::{SinkExt, StreamExt};
use log::{debug, error, info, warn};
use serde::Deserialize;
use tokio_tungstenite::{
    connect_async_tls_with_config, tungstenite::protocol::Message as TungsteniteMessage,
};

use super::proxy::redacted_proxy_target;
use crate::shared::AppState;

#[derive(Deserialize)]
pub struct WsQuery {
    /// Forwarded as one encoded query parameter to the backend WebSocket.
    pub session_id: Option<String>,
    pub user_id: Option<String>,
    pub bot_name: Option<String>,
}

#[derive(Default, Deserialize)]
pub struct OptionalWsQuery {
    pub(crate) task_id: Option<String>,
    /// Forwarded to the backend progress socket so the server can authenticate
    /// the subscriber (GHSA-cgrm-pcjq-w44p).
    pub(crate) access_token: Option<String>,
}

#[cfg(test)]
mod redaction_tests {
    use super::redacted_proxy_target;

    #[test]
    fn logged_targets_exclude_credentials_and_session_metadata() {
        for query in [
            "session_id=abc&token=SENTINEL&bot_name=demo",
            "ACCESS_TOKEN=SENTINEL-A&Token=SENTINEL-B&id=ok",
            "token&id=ok",
            "id=session-1&capability=cap-1&token=SENTINEL-JWT&access_token=SENTINEL-2",
        ] {
            let url = format!("ws://backend/api/terminal/ws?{query}");
            assert_eq!(
                redacted_proxy_target(&url),
                "ws://backend/api/terminal/ws[REDACTED]"
            );
        }
    }
}

/// Generic WebSocket proxy for backend API WS endpoints (/api/terminal/ws,
/// /api/browser/.../ws, etc.). reqwest-based proxy_api cannot tunnel WS
/// upgrades, so API WS routes must be extened here with a real proxy that
/// preserves the original path + query (id, token, ...).
pub async fn api_ws_proxy(
    ws: WebSocketUpgrade,
    State(state): State<AppState>,
    OriginalUri(uri): OriginalUri,
) -> impl IntoResponse {
    let forwarded_path = uri.path().to_string();
    let forwarded_query = uri.query().map_or_else(String::new, |q| format!("?{q}"));
    ws.on_upgrade(move |socket| handle_api_ws_proxy(socket, state, forwarded_path, forwarded_query))
}

async fn handle_api_ws_proxy(
    client_socket: WebSocket,
    state: AppState,
    path: String,
    query: String,
) {
    let backend_base = state
        .client
        .base_url()
        .replace("https://", "wss://")
        .replace("http://", "ws://");
    let backend_url = format!("{backend_base}{path}{query}");

    info!(
        "Proxying API WebSocket to: {}",
        redacted_proxy_target(&backend_url)
    );

    let backend_socket = if backend_url.starts_with("wss://") {
        let mut tls_builder = native_tls::TlsConnector::builder();
        let ca_path = botlib::security::ca_cert_path();
        if let Ok(pem) = std::fs::read(&ca_path) {
            match native_tls::Certificate::from_pem(&pem) {
                Ok(cert) => {
                    tls_builder.add_root_certificate(cert);
                }
                Err(e) => warn!("Invalid platform CA PEM at {ca_path}: {e}"),
            }
        }
        let Ok(tls_connector) = tls_builder.build() else {
            error!("Failed to build TLS connector for API WebSocket proxy");
            return;
        };
        let connector = tokio_tungstenite::Connector::NativeTls(tls_connector);
        match connect_async_tls_with_config(&backend_url, None, false, Some(connector)).await {
            Ok((socket, _)) => socket,
            Err(_) => {
                error!("Failed to connect to backend API WebSocket over TLS");
                return;
            }
        }
    } else {
        match tokio_tungstenite::connect_async(&backend_url).await {
            Ok((socket, _)) => socket,
            Err(_) => {
                error!("Failed to connect to backend API WebSocket");
                return;
            }
        }
    };

    info!("Connected to backend API WebSocket");

    let (mut client_tx, mut client_rx) = client_socket.split();
    let (mut backend_tx, mut backend_rx) = backend_socket.split();

    loop {
        tokio::select! {
            msg = client_rx.next() => {
                match msg {
                    Some(Ok(AxumMessage::Text(text))) => {
                        if backend_tx.send(TungsteniteMessage::Text(text)).await.is_err() { break; }
                    }
                    Some(Ok(AxumMessage::Binary(data))) => {
                        if backend_tx.send(TungsteniteMessage::Binary(data)).await.is_err() { break; }
                    }
                    Some(Ok(AxumMessage::Ping(data))) => {
                        let _ = client_tx.send(AxumMessage::Pong(data)).await;
                    }
                    Some(Ok(AxumMessage::Pong(_))) => {}
                    Some(Ok(AxumMessage::Close(_))) | None => break,
                    Some(Err(_)) => break,
                }
            }
            msg = backend_rx.next() => {
                match msg {
                    Some(Ok(TungsteniteMessage::Text(text))) => {
                        if client_tx.send(AxumMessage::Text(text)).await.is_err() { break; }
                    }
                    Some(Ok(TungsteniteMessage::Binary(data))) => {
                        if client_tx.send(AxumMessage::Binary(data)).await.is_err() { break; }
                    }
                    Some(Ok(TungsteniteMessage::Ping(data))) => {
                        let _ = backend_tx.send(TungsteniteMessage::Pong(data)).await;
                    }
                    Some(Ok(TungsteniteMessage::Pong(_))) => {}
                    Some(Ok(TungsteniteMessage::Close(_))) | None => break,
                    Some(Err(_)) => break,
                    _ => {}
                }
            }
        }
    }
    debug!("[API_WS_PROXY] Proxy connection closed");
}

fn normalize_ws_bot_name(name: &str) -> String {
    const APP_ROUTES: &[&str] = &[
        "chat",
        "app",
        "ws",
        "cloud",
        "suite",
        "ui",
        "api",
        "auth",
        "desktop",
        "sources",
        "integrations",
        "settings",
        "admin",
        "wizard",
        "login",
        "signup",
        "drive",
        "tasks",
        "mail",
        "calendar",
        "migration",
        "translation",
        "meet",
        "docs",
        "sheet",
        "slides",
        "paper",
        "research",
        "learn",
        "analytics",
        "dashboards",
        "monitoring",
        "governance",
        "people",
        "xrm",
        "tickets",
        "billing",
        "products",
        "video",
        "player",
        "canvas",
        "social",
        "project",
        "goals",
        "workspace",
        "designer",
        "vibe",
        "erp",
        "fraud",
        "attendant",
        "banking",
        "biometry",
        "brazil",
        "browser",
        "campaigns",
        "events",
        "approvals",
        "database",
        "email",
        "handoff",
        "hr",
        "itsm",
        "kyc",
        "lists",
        "o365",
        "minutes",
        "plan",
        "plugins",
        "pos",
        "retail",
        "tax",
        "terminal",
        "timeclock",
        "tools",
        "vision",
        "about",
        "notepad",
        "notes",
        "assistant",
        "audit",
        "automations",
        "calculator",
        "clock",
        "editor",
        "jukebox",
        "memory",
        "photos",
        "recycle",
        "snapshot",
        "store",
        "timer",
        "weather",
        "widgets",
    ];
    if name.is_empty() || APP_ROUTES.contains(&name) || name.contains('.') {
        "default".to_string()
    } else {
        name.to_string()
    }
}

// Only a same-host browser Chat or Canvas upgrade may carry the suite session.
// Keep it out of URLs and never forward unrelated cookies to the gateway.
fn suite_session(headers: &axum::http::HeaderMap) -> Option<String> {
    use axum::http::header::{COOKIE, HOST, ORIGIN};
    if headers.get_all(HOST).iter().count() != 1 || headers.get_all(ORIGIN).iter().count() != 1 {
        return None;
    }
    let host = headers.get(HOST)?.to_str().ok()?;
    let origin = headers.get(ORIGIN)?.to_str().ok()?;
    if origin != format!("https://{host}") && origin != format!("http://{host}") {
        return None;
    }
    let cookies = headers.get(COOKIE)?.to_str().ok()?;
    cookies
        .split(';')
        .map(str::trim)
        .find(|pair| {
            pair.strip_prefix("gb-access-token=")
                .is_some_and(|value| !value.is_empty())
        })
        .map(str::to_owned)
}

pub async fn ws_proxy(
    ws: WebSocketUpgrade,
    State(state): State<AppState>,
    OriginalUri(uri): OriginalUri,
    headers: axum::http::HeaderMap,
    Query(params): Query<WsQuery>,
) -> impl IntoResponse {
    let path_parts: Vec<&str> = uri.path().split('/').collect();
    let raw_bot_name = params
        .bot_name
        .filter(|name| name != "ws" && !name.is_empty())
        .or_else(|| {
            path_parts
                .iter()
                .find(|part| {
                    !part.is_empty()
                        && **part != "chat"
                        && **part != "app"
                        && **part != "ws"
                        && **part != "cloud"
                })
                // Unlike Axum Query, the original URI still has its escapes.
                .map(|part| super::safe_path::percent_decode(part))
        })
        .unwrap_or_else(|| "default".to_string());
    let bot_name = normalize_ws_bot_name(&raw_bot_name);

    let params_with_bot = WsQuery {
        bot_name: Some(bot_name),
        ..params
    };

    // #2447 — `/ws/{app}/{doc}` is a realtime COLLABORATION route, not a chat
    // bot route. The old fallback rewrote every one of them to `/ws?bot_name=…`,
    // so sheet/docs/slides edits went to the chat handler and were never
    // broadcast to peers. Preserve the full path (and raw token query) for
    // apps whose WS endpoint actually exists in botserver.
    let segments: Vec<&str> = uri.path().split('/').filter(|s| !s.is_empty()).collect();
    let is_app_route = segments.len() >= 3
        && segments.first() == Some(&"ws")
        && matches!(
            segments.get(1).copied(),
            Some("sheet" | "docs" | "slides" | "canvas" | "plan")
        );
    // The browser extension free AI router lives at `/ws/free-router`; preserve
    // its path and `?access_token=` query instead of rewriting to the chat bot
    // socket.
    let is_free_router = segments.len() == 2
        && segments.first() == Some(&"ws")
        && segments.get(1).copied() == Some("free-router");
    if is_app_route || is_free_router {
        let mut url = format!(
            "{}{}",
            state
                .client
                .base_url()
                .replace("https://", "wss://")
                .replace("http://", "ws://"),
            uri.path()
        );
        if let Some(query) = uri.query() {
            url.push('?');
            url.push_str(query);
        }
        let session = match segments.as_slice() {
            ["ws", "canvas", id]
                if id.len() == 36 && id.bytes().all(|v| v.is_ascii_hexdigit() || v == b'-') =>
            {
                suite_session(&headers)
            }
            _ => None,
        };
        ws.on_upgrade(move |socket| {
            super::ws_proxy_loop::handle_ws_passthrough(socket, url, session)
        })
    } else {
        let session = if uri.path() == "/ws" {
            suite_session(&headers)
        } else {
            None
        };
        ws.on_upgrade(move |socket| {
            super::ws_proxy_loop::handle_ws_proxy(socket, state, params_with_bot, session)
        })
    }
}

pub async fn ws_task_progress_proxy(
    ws: WebSocketUpgrade,
    State(state): State<AppState>,
    Query(params): Query<OptionalWsQuery>,
    headers: axum::http::HeaderMap,
) -> impl IntoResponse {
    // The browser cannot set an Authorization header on a WebSocket handshake;
    // its session travels in the cookie. Forward it (or an explicit query
    // token) to the backend, which authenticates every progress subscriber.
    let token = headers
        .get("authorization")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .or_else(|| {
            headers
                .get("cookie")
                .and_then(|value| value.to_str().ok())
                .and_then(|cookies| {
                    cookies.split(';').find_map(|pair| {
                        let (name, value) = pair.trim().split_once('=')?;
                        matches!(name, "gb-access-token" | "gb_access_token")
                            .then(|| value.to_string())
                    })
                })
        })
        .or_else(|| params.access_token.clone())
        .filter(|value| !value.is_empty());
    ws.on_upgrade(move |socket| {
        super::ws_proxy_loop::handle_task_progress_ws_proxy(socket, state, params, token)
    })
}

#[cfg(test)]
mod suite_session_tests {
    use super::suite_session;
    use axum::http::HeaderMap;

    #[test]
    fn forwards_only_suite_session_from_the_suite_host() {
        let mut headers = HeaderMap::new();
        headers.insert(
            "host",
            axum::http::HeaderValue::from_static("localhost:3000"),
        );
        headers.insert(
            "cookie",
            axum::http::HeaderValue::from_static("other=skip; gb-access-token=sample; ui=skip"),
        );
        assert_eq!(suite_session(&headers), None);
        headers.insert(
            "origin",
            axum::http::HeaderValue::from_static("http://localhost:3001"),
        );
        assert_eq!(suite_session(&headers), None);
        headers.insert(
            "origin",
            axum::http::HeaderValue::from_static("http://localhost:3000"),
        );
        assert_eq!(
            suite_session(&headers).as_deref(),
            Some("gb-access-token=sample")
        );
        headers.append("origin", axum::http::HeaderValue::from_static("https://other.test"));
        assert_eq!(suite_session(&headers), None);
    }
}
