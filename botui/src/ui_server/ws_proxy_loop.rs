//! WebSocket proxy loops shared by the chat, task-progress and app paths.
//! Split out of `ws.rs` to keep both modules under the 450-line limit.

use axum::extract::ws::{Message as AxumMessage, WebSocket};
use futures_util::{SinkExt, StreamExt};
use log::{debug, error, info, warn};
use tokio_tungstenite::{
    connect_async_tls_with_config,
    tungstenite::{self, protocol::Message as TungsteniteMessage},
};

use super::proxy::redacted_proxy_target;
use super::ws::{OptionalWsQuery, WsQuery};
use crate::shared::AppState;

fn session_request(
    url: &str,
    session: Option<&str>,
) -> Option<tungstenite::handshake::client::Request> {
    use tungstenite::{client::IntoClientRequest, http::header};
    let mut request = url.into_client_request().ok()?;
    if let Some(cookie) = session {
        let mut value = header::HeaderValue::from_str(cookie).ok()?;
        value.set_sensitive(true);
        request.headers_mut().insert(header::COOKIE, value);
    }
    Some(request)
}

/// Connect to an app-collaboration WS endpoint, preserving its full path.
pub(crate) async fn handle_ws_passthrough(
    client_socket: WebSocket,
    backend_url: String,
    session: Option<String>,
) {
    let Some(request) = session_request(&backend_url, session.as_deref()) else {
        return;
    };
    let backend_socket = match tokio_tungstenite::connect_async(request).await {
        Ok((socket, _)) => socket,
        Err(_) => {
            // #3622 — app WS routes preserve the raw query (including a legacy
            // `?token=`), so the failure log must go through redaction.
            let redacted = redacted_proxy_target(&backend_url);
            error!("Failed to connect to app WebSocket {redacted}");
            return;
        }
    };
    let (mut client_tx, mut client_rx) = client_socket.split();
    let (mut backend_tx, mut backend_rx) = backend_socket.split();
    loop {
        tokio::select! {
            msg = client_rx.next() => match msg {
                Some(Ok(AxumMessage::Text(text))) => {
                    if backend_tx.send(TungsteniteMessage::Text(text)).await.is_err() { break; }
                }
                Some(Ok(AxumMessage::Binary(data))) => {
                    if backend_tx.send(TungsteniteMessage::Binary(data)).await.is_err() { break; }
                }
                Some(Ok(AxumMessage::Close(_))) | None => break,
                Some(Err(_)) => break,
                _ => {}
            },
            msg = backend_rx.next() => match msg {
                Some(Ok(TungsteniteMessage::Text(text))) => {
                    if client_tx.send(AxumMessage::Text(text)).await.is_err() { break; }
                }
                Some(Ok(TungsteniteMessage::Binary(data))) => {
                    if client_tx.send(AxumMessage::Binary(data)).await.is_err() { break; }
                }
                Some(Ok(TungsteniteMessage::Close(_))) | None => break,
                Some(Err(_)) => break,
                _ => {}
            },
        }
    }
}

fn chat_backend_url(base: &str, params: &WsQuery) -> String {
    format!(
        "{}/ws?bot_name={}&session_id={}&user_id={}",
        base.replace("https://", "wss://")
            .replace("http://", "ws://"),
        encode_query_value(params.bot_name.as_deref().unwrap_or("default")),
        encode_query_value(params.session_id.as_deref().unwrap_or("")),
        encode_query_value(params.user_id.as_deref().unwrap_or("")),
    )
}

pub(crate) async fn handle_ws_proxy(
    client_socket: WebSocket,
    state: AppState,
    params: WsQuery,
    session: Option<String>,
) {
    let backend_url = chat_backend_url(state.client.base_url(), &params);

    let Some(request) = session_request(&backend_url, session.as_deref()) else {
        return;
    };
    info!("Proxying chat WebSocket");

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
            error!("Failed to build TLS connector for WebSocket proxy");
            return;
        };
        let connector = tokio_tungstenite::Connector::NativeTls(tls_connector);
        match connect_async_tls_with_config(request, None, false, Some(connector)).await {
            Ok((socket, _)) => socket,
            Err(_) => {
                error!("Failed to connect to backend WebSocket");
                return;
            }
        }
    } else {
        match tokio_tungstenite::connect_async(request).await {
            Ok((socket, _)) => socket,
            Err(_) => {
                error!("Failed to connect to backend WebSocket");
                return;
            }
        }
    };

    info!("Connected to backend WebSocket");

    let (mut client_tx, mut client_rx) = client_socket.split();
    let (mut backend_tx, mut backend_rx) = backend_socket.split();

    // Proxy loop: respond to pings locally to keep both sides alive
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
                        // Respond to client pings directly (backend may be busy)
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
                        // Respond to backend pings directly (client may be slow)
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
    info!("[WS_PROXY] Proxy connection closed");
}

/// The backend accepts a Bearer header on both task-progress routes. Never
/// put the browser session in a URL, even on the internal WebSocket hop.
fn task_progress_request(
    base: &str,
    task_id: Option<&str>,
    access_token: Option<&str>,
) -> Option<tungstenite::handshake::client::Request> {
    use tungstenite::{client::IntoClientRequest, http::header};

    let mut target = format!(
        "{}/ws/task-progress",
        base.replace("https://", "wss://")
            .replace("http://", "ws://")
    );
    if let Some(id) = task_id {
        if matches!(id, "" | "." | "..") {
            return None;
        }
        target.push('/');
        target.push_str(&encode_query_value(id));
    }
    let mut request = target.into_client_request().ok()?;
    let token = access_token.filter(|value| !value.trim().is_empty())?;
    let mut bearer = header::HeaderValue::from_str(&format!("Bearer {token}")).ok()?;
    bearer.set_sensitive(true);
    request.headers_mut().insert(header::AUTHORIZATION, bearer);
    Some(request)
}

pub(crate) async fn handle_task_progress_ws_proxy(
    client_socket: WebSocket,
    state: AppState,
    params: OptionalWsQuery,
    access_token: Option<String>,
) {
    let Some(request) = task_progress_request(
        state.client.base_url(),
        params.task_id.as_deref(),
        access_token.as_deref(),
    ) else {
        warn!("Could not build authenticated task-progress request");
        return;
    };

    info!("Proxying task-progress WebSocket");

    let backend_socket = if request.uri().scheme_str() == Some("wss") {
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
            error!("Failed to build TLS connector for task-progress");
            return;
        };
        let connector = tokio_tungstenite::Connector::NativeTls(tls_connector);
        match connect_async_tls_with_config(request, None, false, Some(connector)).await {
            Ok((socket, _)) => socket,
            Err(_) => {
                error!("Failed to connect to backend task-progress WebSocket");
                return;
            }
        }
    } else {
        match tokio_tungstenite::connect_async(request).await {
            Ok((socket, _)) => socket,
            Err(_) => {
                error!("Failed to connect to backend task-progress WebSocket");
                return;
            }
        }
    };

    info!("Connected to backend task-progress WebSocket");

    let (mut client_tx, mut client_rx) = client_socket.split();
    let (mut backend_tx, mut backend_rx) = backend_socket.split();

    let client_to_backend = async {
        while let Some(msg) = client_rx.next().await {
            match msg {
                Ok(AxumMessage::Text(text)) => {
                    let res: Result<(), tungstenite::Error> =
                        backend_tx.send(TungsteniteMessage::Text(text)).await;
                    if res.is_err() {
                        break;
                    }
                }
                Ok(AxumMessage::Binary(data)) => {
                    let res: Result<(), tungstenite::Error> =
                        backend_tx.send(TungsteniteMessage::Binary(data)).await;
                    if res.is_err() {
                        break;
                    }
                }
                Ok(AxumMessage::Ping(data)) => {
                    let res: Result<(), tungstenite::Error> =
                        backend_tx.send(TungsteniteMessage::Ping(data)).await;
                    if res.is_err() {
                        break;
                    }
                }
                Ok(AxumMessage::Pong(data)) => {
                    let res: Result<(), tungstenite::Error> =
                        backend_tx.send(TungsteniteMessage::Pong(data)).await;
                    if res.is_err() {
                        break;
                    }
                }
                Ok(AxumMessage::Close(_)) | Err(_) => break,
            }
        }
    };

    let backend_to_client = async {
        while let Some(msg) =
            backend_rx.next().await as Option<Result<TungsteniteMessage, tungstenite::Error>>
        {
            match msg {
                Ok(TungsteniteMessage::Text(text)) => {
                    let is_manifest = text.contains("manifest_update");
                    if is_manifest {
                    } else if text.contains("task_progress") {
                        debug!("[WS_PROXY] Forwarding task_progress to client");
                    }
                    match client_tx.send(AxumMessage::Text(text)).await {
                        Ok(()) => if is_manifest {},
                        Err(_) => {
                            error!("[WS_PROXY] Failed to send message to client");
                            break;
                        }
                    }
                }
                Ok(TungsteniteMessage::Binary(data)) => {
                    if client_tx.send(AxumMessage::Binary(data)).await.is_err() {
                        break;
                    }
                }
                Ok(TungsteniteMessage::Ping(data)) => {
                    if client_tx.send(AxumMessage::Ping(data)).await.is_err() {
                        break;
                    }
                }
                Ok(TungsteniteMessage::Pong(data)) => {
                    if client_tx.send(AxumMessage::Pong(data)).await.is_err() {
                        break;
                    }
                }
                Ok(TungsteniteMessage::Close(_)) | Err(_) => break,
                Ok(_) => {}
            }
        }
    };

    tokio::select! {
        () = client_to_backend => info!("Task-progress client connection closed"),
        () = backend_to_client => info!("Task-progress backend connection closed"),
    }
}

/// Encode a query value or one path segment, keeping RFC 3986 unreserved bytes.
fn encode_query_value(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(byte as char);
            }
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_handshake_keeps_credentials_in_a_sensitive_header() -> Result<(), &'static str> {
        let request = task_progress_request("https://backend", Some("a/b?c"), Some("sample+/="))
            .ok_or("handshake missing")?;
        assert_eq!(request.uri().scheme_str(), Some("wss"));
        assert_eq!(request.uri().path(), "/ws/task-progress/a%2Fb%3Fc");
        assert!(request.uri().query().is_none());
        let header = request.headers().get("authorization").ok_or("no bearer")?;
        assert!(header.is_sensitive());
        assert_eq!(header, "Bearer sample+/=");
        assert!(!format!("{request:?}").contains("sample+/="));
        let all = task_progress_request("http://backend", None, Some("sample"))
            .ok_or("missing unfiltered handshake")?;
        assert_eq!(all.uri().to_string(), "ws://backend/ws/task-progress");
        Ok(())
    }

    #[test]
    fn progress_handshake_rejects_missing_or_malformed_credentials_and_dot_segments() {
        for token in [None, Some(" "), Some("sample\r\ninvalid")] {
            assert!(task_progress_request("http://backend", None, token).is_none());
        }
        for id in ["", ".", ".."] {
            assert!(task_progress_request("http://backend", Some(id), Some("abc")).is_none());
        }
    }

    #[test]
    fn chat_url_round_trips_three_independent_fields() -> Result<(), url::ParseError> {
        let params = WsQuery {
            bot_name: Some("São + team&name".into()),
            session_id: Some("abc=1&more=2#tail".into()),
            user_id: Some("user+tag%40example".into()),
        };
        let url = url::Url::parse(&chat_backend_url("https://backend", &params))?;
        assert_eq!(url.scheme(), "wss");
        assert_eq!(url.path(), "/ws");
        assert!(url.fragment().is_none());
        let pairs: Vec<_> = url.query_pairs().collect();
        assert_eq!(pairs.len(), 3);
        assert_eq!(pairs[0].1, "São + team&name");
        assert_eq!(pairs[1].1, "abc=1&more=2#tail");
        assert_eq!(pairs[2].1, "user+tag%40example");
        Ok(())
    }

    #[test]
    fn chat_url_retains_defaults_without_identifiers() {
        let params = WsQuery {
            bot_name: None,
            session_id: None,
            user_id: None,
        };
        assert_eq!(
            chat_backend_url("http://backend", &params),
            "ws://backend/ws?bot_name=default&session_id=&user_id="
        );
    }
}

#[test]
fn chat_upgrade_keeps_session_out_of_the_url() {
    let url = "ws://localhost/ws?bot_name=demo";
    let request = session_request(url, Some("gb-access-token=sample")).expect("valid request");
    assert_eq!(request.uri().to_string(), url);
    assert!(request.headers()["cookie"].is_sensitive());
    assert_eq!(request.headers()["cookie"], "gb-access-token=sample");
    let public = session_request(url, None).expect("public request");
    assert!(!public.headers().contains_key("cookie"));
}
