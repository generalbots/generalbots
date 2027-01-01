//! `/ws/free-router` — browser extension relay for per-user free AI providers.
//!
//! The extension connects with the signed-in suite token (`?access_token=` or
//! the cookie), sends `hello` with its provider/model catalog and then executes
//! `request` frames using credentials stored only in the browser. This
//! handler never sees or stores a provider token.

use std::sync::Arc;

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::sync::mpsc;
use uuid::Uuid;

use botcore::shared::state::AppState;
use botsecurity_auth::device_pairing;

use crate::core::ai_accounts;
use crate::llm::free_relay::{self, FreeBridgeInfo};
use crate::security::user_role::derive_stable_user_uuid;

#[derive(Debug, Default, Deserialize)]
pub struct FreeRouterQuery {
    #[serde(alias = "token")]
    pub access_token: Option<String>,
}

fn token_from(headers: &HeaderMap, params: &FreeRouterQuery) -> Option<String> {
    if let Some(value) = headers
        .get("authorization")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        return Some(value.to_string());
    }
    if let Some(value) = headers
        .get("cookie")
        .and_then(|value| value.to_str().ok())
        .and_then(|cookies| {
            cookies.split(';').find_map(|pair| {
                let (name, value) = pair.trim().split_once('=')?;
                matches!(name, "gb-access-token" | "gb_access_token")
                    .then(|| value.to_string())
            })
        })
        .filter(|value| !value.is_empty())
    {
        return Some(value);
    }
    params
        .access_token
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn resolve_session(headers: &HeaderMap, params: &FreeRouterQuery) -> Option<(Uuid, String)> {
    let token = token_from(headers, params)?;
    let (raw_id, _roles) =
        crate::main_module::routes::anonymous_auth::resolve_token_user(&token)?;
    let user_id = derive_stable_user_uuid(&raw_id);
    let token_hash = device_pairing::hash_token(&token);
    Some((user_id, token_hash))
}

fn session_revoked(state: &AppState, token_hash: &str) -> bool {
    let Ok(mut conn) = state.conn.get() else {
        return false;
    };
    match device_pairing::grant_is_revoked(&mut conn, token_hash) {
        Ok(revoked) => revoked,
        Err(error) => {
            log::warn!("free router: device revocation lookup failed: {error}");
            false
        }
    }
}

fn bounded(value: Option<&Value>, max: usize) -> Option<String> {
    value
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(|text| text.chars().take(max).collect())
}

fn fetch_email(state: &AppState, user_id: Uuid) -> Option<String> {
    #[derive(diesel::QueryableByName)]
    struct EmailRow {
        #[diesel(sql_type = diesel::sql_types::Text)]
        email: String,
    }
    let mut conn = state.conn.get().ok()?;
    use diesel::RunQueryDsl;
    diesel::sql_query("SELECT email FROM users WHERE id = $1 AND is_active = true LIMIT 1")
        .bind::<diesel::sql_types::Uuid, _>(user_id)
        .get_result::<EmailRow>(&mut conn)
        .ok()
        .map(|row| row.email)
}

fn hello_models(frame: &Value) -> Value {
    let mut catalog: Vec<Value> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    if let Some(list) = frame.get("models").and_then(Value::as_array) {
        for entry in list.iter().take(128) {
            let (raw_id, raw_label) = match entry {
                Value::String(text) => (text.as_str(), text.as_str()),
                Value::Object(object) => (
                    object.get("id").and_then(Value::as_str).unwrap_or(""),
                    object.get("label").and_then(Value::as_str).unwrap_or(""),
                ),
                _ => continue,
            };
            let id = raw_id.trim();
            if id.is_empty() || id.chars().count() > 160 || seen.iter().any(|known| known == id) {
                continue;
            }
            let label = raw_label
                .trim()
                .chars()
                .take(200)
                .collect::<String>();
            let label = if label.is_empty() {
                id.to_string()
            } else {
                label
            };
            seen.push(id.to_string());
            catalog.push(json!({ "id": id, "label": label }));
        }
    }
    Value::Array(catalog)
}

fn hello_info(frame: &Value) -> FreeBridgeInfo {
    FreeBridgeInfo {
        plan: bounded(frame.get("plan"), 40),
        email: bounded(frame.get("email"), 200),
    }
}

/// GET /ws/free-router
pub async fn free_router_ws(
    ws: WebSocketUpgrade,
    State(state): State<Arc<AppState>>,
    Query(params): Query<FreeRouterQuery>,
    headers: HeaderMap,
) -> Response {
    let Some((user_id, token_hash)) = resolve_session(&headers, &params) else {
        return (StatusCode::UNAUTHORIZED, "authentication required").into_response();
    };
    if session_revoked(&state, &token_hash) {
        return (StatusCode::UNAUTHORIZED, "paired device was revoked").into_response();
    }
    if let Ok(mut conn) = state.conn.get() {
        device_pairing::touch_grant(&mut conn, &token_hash);
    }
    ws.max_message_size(16 * 1024 * 1024)
        .max_frame_size(16 * 1024 * 1024)
        .on_upgrade(move |socket| serve(socket, state, user_id, token_hash))
}

async fn serve(socket: WebSocket, state: Arc<AppState>, user_id: Uuid, token_hash: String) {
    let (mut sender, mut receiver) = socket.split();
    let (out_tx, mut out_rx) = mpsc::unbounded_channel::<String>();
    let writer = tokio::spawn(async move {
        while let Some(text) = out_rx.recv().await {
            if sender.send(Message::Text(text.into())).await.is_err() {
                break;
            }
        }
    });
    let conn_id = free_relay::register(user_id, out_tx.clone());
    let _ = out_tx.send(json!({ "type": "ready", "provider": ai_accounts::FREE }).to_string());
    let mut linked = false;

    while let Some(incoming) = receiver.next().await {
        let Ok(message) = incoming else {
            break;
        };
        if session_revoked(&state, &token_hash) {
            let _ = out_tx.send(
                json!({ "type": "unlink", "provider": ai_accounts::FREE, "reason": "revoked" })
                    .to_string(),
            );
            break;
        }
        match message {
            Message::Text(text) => {
                let Ok(frame) = serde_json::from_str::<Value>(&text) else {
                    continue;
                };
                match frame.get("type").and_then(Value::as_str).unwrap_or_default() {
                    "ping" => {
                        let _ = out_tx.send(json!({ "type": "pong" }).to_string());
                    }
                    "hello" => {
                        let catalog = hello_models(&frame);
                        let info = hello_info(&frame);
                        free_relay::set_info(user_id, conn_id, info.clone());
                        let email = info.email.clone().or_else(|| fetch_email(&state, user_id));
                        if let Err(error) =
                            ai_accounts::ensure_user(&state.conn, user_id, email.as_deref())
                        {
                            log::warn!("free router: ensure_user failed: {error}");
                        }
                        if let Err(error) =
                            ai_accounts::save_router_catalog(&state.conn, user_id, &catalog)
                        {
                            log::warn!("free router: save catalog failed: {error}");
                        }
                        if let Err(error) = ai_accounts::mark_linked(
                            &state.conn,
                            user_id,
                            ai_accounts::FREE,
                            email.as_deref(),
                            info.plan.as_deref().or(Some("free")),
                            None,
                            None,
                        ) {
                            log::warn!("free router: mark_linked failed: {error}");
                        } else {
                            linked = true;
                        }
                        let _ = out_tx.send(
                            json!({
                                "type": "linked",
                                "provider": ai_accounts::FREE,
                                "status": "linked",
                                "models": catalog,
                            })
                            .to_string(),
                        );
                    }
                    "unlink" => {
                        linked = false;
                        if let Err(error) = ai_accounts::update_status(
                            &state.conn,
                            user_id,
                            ai_accounts::FREE,
                            "unlinked",
                            None,
                            None,
                            None,
                        ) {
                            log::warn!("free router: unlink failed: {error}");
                        }
                        let _ = out_tx.send(
                            json!({ "type": "unlinked", "provider": ai_accounts::FREE })
                                .to_string(),
                        );
                    }
                    _ => free_relay::route_frame(user_id, &frame),
                }
            }
            Message::Close(_) => break,
            _ => {}
        }
    }

    free_relay::unregister(user_id, conn_id);
    drop(out_tx);
    writer.abort();
    if linked {
        log::info!("free router: extension disconnected for user {user_id}");
    }
}
