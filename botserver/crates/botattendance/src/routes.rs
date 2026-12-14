use crate::errors::{api_error, locale_from_headers};
use crate::AttendanceConfig;
use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        Query, State,
    },
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    routing::{get, post, put},
    Json, Router,
};
use botsecurity_crypto::encryption::{derive_scope_key, encrypt_field};
use chrono::Utc;
use diesel::prelude::*;
use futures::{SinkExt, StreamExt};
use log::{debug, info, warn};
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::broadcast::error::RecvError;
use uuid::Uuid;

/// Route prefixes of the attendant LLM assist.
///
/// `/api/attendance/llm` is what the Suite panel calls
/// (`botui/ui/suite/attendant/attendant-transfer.js`); `/api/attendance/llm-assist`
/// is the name the crate shipped with and that `endpoint_inventory` lists, so
/// both are mounted over the same handlers. The smart-replies path keeps each
/// prefix's own spelling. `llm_assist_route_paths` keeps the list next to the
/// registration for the contract test (#3287).
///
/// `config/:bot_id` answers `GET` (what the panel shows) and accepts `PUT` (what
/// Settings > Agent saves, #3239); both verbs are one path.
///
/// The registrations below are literal strings on purpose:
/// `scripts/check_route_contract.py` matches the catalog against literal
/// `.route("…")` calls, so a loop that builds the path with `format!` would look
/// like six undocumented endpoints.
#[cfg(feature = "llm")]
const LLM_ASSIST_PATHS: [&str; 12] = [
    "/api/attendance/llm/tips",
    "/api/attendance/llm/polish",
    "/api/attendance/llm/smart-replies",
    "/api/attendance/llm/summary/:session_id",
    "/api/attendance/llm/sentiment",
    "/api/attendance/llm/config/:bot_id",
    "/api/attendance/llm-assist/tips",
    "/api/attendance/llm-assist/polish",
    "/api/attendance/llm-assist/replies",
    "/api/attendance/llm-assist/summary/:session_id",
    "/api/attendance/llm-assist/sentiment",
    "/api/attendance/llm-assist/config/:bot_id",
];

/// Every LLM-assist path this build registers. Empty when the `llm` feature is
/// off, which is exactly what the contract test detects.
#[cfg(feature = "llm")]
pub fn llm_assist_route_paths() -> &'static [&'static str] {
    &LLM_ASSIST_PATHS
}

/// Same as [`llm_assist_route_paths`] for a build without the `llm` feature: no
/// assist route is mounted, so the panel has nothing to call.
#[cfg(not(feature = "llm"))]
pub fn llm_assist_route_paths() -> &'static [&'static str] {
    &[]
}

pub fn configure_attendance_routes() -> Router<Arc<AttendanceConfig>> {
    let router = Router::new()
        .route(
            "/api/attendance/queue",
            get(crate::queue_handlers::list_queue),
        )
        .route(
            "/api/attendance/attendants",
            get(crate::queue_handlers::list_attendants),
        )
        .route(
            "/api/attendance/join",
            post(crate::queue_handlers::join_attendant),
        )
        .route(
            "/api/attendance/agents",
            get(crate::queue_handlers::list_agents),
        )
        .route(
            "/api/attendance/agents/:id/status",
            put(crate::queue_handlers::update_agent_status),
        )
        .route(
            "/api/attendance/sessions/:id/messages",
            get(crate::queue_handlers::session_messages),
        )
        .route(
            "/api/attendance/assign",
            post(crate::queue_handlers::assign_conversation),
        )
        .route(
            "/api/attendance/claim-next",
            post(crate::queue_handlers::claim_next_conversation),
        )
        .route(
            "/api/attendance/assign-by-skill",
            post(crate::queue_handlers::assign_by_skill),
        )
        .route(
            "/api/attendance/transfer",
            post(crate::queue_handlers::transfer_conversation),
        )
        .route(
            "/api/attendance/resolve",
            post(crate::queue_handlers::resolve_conversation),
        )
        .route(
            "/api/attendance/insights/:session_id",
            get(crate::queue_handlers::get_insights),
        )
        .route(
            "/api/attendance/kanban",
            get(crate::queue_handlers::get_kanban),
        )
        .route("/api/attendance/respond", post(attendant_respond))
        .route("/api/attendance/ws", get(attendant_websocket_handler))
        .route(
            "/api/attendance/webhooks",
            get(crate::webhooks::list_webhooks).post(crate::webhooks::create_webhook),
        )
        .route(
            "/api/attendance/webhooks/:id",
            get(crate::webhooks::get_webhook)
                .put(crate::webhooks::update_webhook)
                .delete(crate::webhooks::delete_webhook),
        )
        .route(
            "/api/attendance/webhooks/:id/test",
            post(crate::webhooks::test_webhook),
        );

    #[cfg(feature = "llm")]
    let router = {
        use crate::llm_assist_handlers as assist;
        use crate::llm_assist_write as write;

        router
            .route("/api/attendance/llm/tips", post(assist::generate_tips))
            .route("/api/attendance/llm/polish", post(assist::polish_message))
            .route(
                "/api/attendance/llm/smart-replies",
                post(assist::generate_smart_replies),
            )
            .route(
                "/api/attendance/llm/summary/:session_id",
                get(assist::generate_summary),
            )
            .route(
                "/api/attendance/llm/sentiment",
                post(assist::analyze_sentiment),
            )
            .route(
                "/api/attendance/llm/config/:bot_id",
                get(assist::get_llm_config).put(write::put_llm_config),
            )
            .route(
                "/api/attendance/llm-assist/tips",
                post(assist::generate_tips),
            )
            .route(
                "/api/attendance/llm-assist/polish",
                post(assist::polish_message),
            )
            .route(
                "/api/attendance/llm-assist/replies",
                post(assist::generate_smart_replies),
            )
            .route(
                "/api/attendance/llm-assist/summary/:session_id",
                get(assist::generate_summary),
            )
            .route(
                "/api/attendance/llm-assist/sentiment",
                post(assist::analyze_sentiment),
            )
            .route(
                "/api/attendance/llm-assist/config/:bot_id",
                get(assist::get_llm_config).put(write::put_llm_config),
            )
    };

    router
}

#[derive(Debug, Deserialize)]
pub struct AttendantRespondRequest {
    pub session_id: String,
    pub message: String,
    pub attendant_id: String,
}

#[derive(Debug, serde::Serialize)]
pub struct AttendantRespondResponse {
    pub success: bool,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

pub async fn attendant_respond(
    State(config): State<Arc<AttendanceConfig>>,
    headers: HeaderMap,
    Json(request): Json<AttendantRespondRequest>,
) -> impl IntoResponse {
    let locale = locale_from_headers(&headers);
    info!(
        "Attendant {} responding to session {}",
        request.attendant_id, request.session_id
    );

    let Ok(session_id) = Uuid::parse_str(&request.session_id) else {
        let message = botlib::i18n::get(&locale, "error-attendance-session-id-invalid");

        return (
            StatusCode::BAD_REQUEST,
            Json(AttendantRespondResponse {
                success: false,
                message: message.clone(),
                error: Some(message),
            }),
        );
    };

    let session_result = tokio::task::spawn_blocking({
        let pool = config.pool.clone();
        move || {
            let mut db_conn = pool.get().ok()?;
            use crate::schema::user_sessions;
            user_sessions::table
                .find(session_id)
                .first::<crate::models::UserSession>(&mut db_conn)
                .ok()
        }
    })
    .await
    .ok()
    .flatten();

    let Some(session) = session_result else {
        let message = botlib::i18n::get(&locale, "error-attendance-session-not-found");

        return (
            StatusCode::NOT_FOUND,
            Json(AttendantRespondResponse {
                success: false,
                message: message.clone(),
                error: Some(message),
            }),
        );
    };

    if !session
        .context_data
        .get("needs_human")
        .and_then(|value| value.as_bool())
        .unwrap_or(false)
    {
        let message = botlib::i18n::get(&locale, "error-attendance-not-queued");
        return (
            StatusCode::CONFLICT,
            Json(AttendantRespondResponse {
                success: false,
                message: message.clone(),
                error: Some(message),
            }),
        );
    }

    if let Some(assigned) = session
        .context_data
        .get("assigned_to")
        .and_then(|value| value.as_str())
    {
        if assigned != request.attendant_id.as_str() {
            let message = botlib::i18n::get(&locale, "error-attendance-not-owner");
            return (
                StatusCode::FORBIDDEN,
                Json(AttendantRespondResponse {
                    success: false,
                    message: message.clone(),
                    error: Some(message),
                }),
            );
        }
    }

    if let Err(e) = save_attendance_message(&config, &session, &request.message, "attendant").await
    {
        log::error!("Failed to save attendant message: {}", e);
    }

    {
        let pool = config.pool.clone();
        let session_id = session.id;
        let touched = tokio::task::spawn_blocking(move || {
            let mut db_conn = pool.get().map_err(|e| format!("pool: {e}"))?;
            use crate::schema::user_sessions;
            diesel::update(user_sessions::table.filter(user_sessions::id.eq(session_id)))
                .set(user_sessions::updated_at.eq(Utc::now()))
                .execute(&mut db_conn)
                .map_err(|e| format!("touch: {e}"))
        })
        .await;
        if let Ok(Err(e)) = touched {
            warn!("Failed to touch attendant session: {e}");
        }
    }

    crate::events::publish(serde_json::json!({
        "type": "attendant_response",
        "session_id": session.id.to_string(),
        "content": request.message.clone(),
        "assigned_to": request.attendant_id.clone(),
        "timestamp": Utc::now().to_rfc3339(),
    }));

    if let Some(ref send_response) = config.send_bot_response {
        let response = crate::models::BotResponse {
            bot_id: session.bot_id.to_string(),
            session_id: session.id.to_string(),
            user_id: session.user_id.clone(),
            channel: session
                .context_data
                .get("channel")
                .and_then(|v| v.as_str())
                .unwrap_or("web")
                .to_string(),
            content: request.message.clone(),
            ..Default::default()
        };
        if let Err(e) = send_response(response) {
            warn!("Failed to send bot response: {}", e);
        }
    }

    if let Some(ref broadcast_fn) = config.broadcast_notification {
        let notification = crate::models::AttendantNotification {
            notification_type: "attendant_response".to_string(),
            session_id: session.id.to_string(),
            user_id: session.user_id.clone(),
            user_name: session
                .context_data
                .get("name")
                .and_then(|v| v.as_str())
                .map(String::from),
            user_phone: session
                .context_data
                .get("phone")
                .and_then(|v| v.as_str())
                .map(String::from),
            channel: session
                .context_data
                .get("channel")
                .and_then(|v| v.as_str())
                .unwrap_or("web")
                .to_string(),
            content: request.message.clone(),
            timestamp: Utc::now().to_rfc3339(),
            assigned_to: Some(request.attendant_id.clone()),
            priority: 0,
        };
        broadcast_fn(notification);
    }

    (
        StatusCode::OK,
        Json(AttendantRespondResponse {
            success: true,
            message: botlib::i18n::get(&locale, "attendance-response-sent"),
            error: None,
        }),
    )
}

pub async fn save_attendance_message(
    config: &Arc<AttendanceConfig>,
    session: &crate::models::UserSession,
    content: &str,
    sender: &str,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    if let Some(ref save_fn) = config.save_message {
        save_fn(
            session.id,
            content,
            sender,
            if sender == "user" { 0 } else { 2 },
        )?;
        return Ok(());
    }
    let pool = config.pool.clone();
    let session_id = session.id;

    let key_bytes = derive_scope_key(&config.master_key, "message", &session.bot_id);
    let encrypted_content = encrypt_field(content, &key_bytes)?;

    let sender_clone = sender.to_string();
    tokio::task::spawn_blocking(move || {
        let mut db_conn = pool.get().map_err(|e| format!("DB error: {}", e))?;
        use crate::schema::message_history;
        diesel::insert_into(message_history::table)
            .values((
                message_history::id.eq(Uuid::new_v4()),
                message_history::session_id.eq(session_id),
                message_history::user_id.eq(session_id),
                message_history::role.eq(if sender_clone == "user" { 1 } else { 2 }),
                message_history::content_encrypted.eq(encrypted_content),
                message_history::message_type.eq(1),
                message_history::message_index.eq(0i32),
                message_history::created_at.eq(diesel::dsl::now),
            ))
            .execute(&mut db_conn)
            .map_err(|e| format!("Insert error: {}", e))?;
        Ok::<(), String>(())
    })
    .await
    .map_err(|e| format!("Task error: {}", e))??;
    Ok(())
}

pub async fn attendant_websocket_handler(
    ws: WebSocketUpgrade,
    headers: HeaderMap,
    Query(params): Query<HashMap<String, String>>,
) -> impl IntoResponse {
    let attendant_id = params.get("attendant_id").cloned();
    let Some(attendant_id) = attendant_id else {
        let locale = locale_from_headers(&headers);

        return api_error(
            &locale,
            StatusCode::BAD_REQUEST,
            "error-attendance-attendant-id-required",
        )
        .into_response();
    };
    info!(
        "Attendant WebSocket connection request from: {}",
        attendant_id
    );
    ws.on_upgrade(move |socket| handle_attendant_websocket(socket, attendant_id))
        .into_response()
}

async fn handle_attendant_websocket(socket: WebSocket, attendant_id: String) {
    let (mut sender, mut receiver) = socket.split();
    info!("Attendant WebSocket connected: {}", attendant_id);
    let welcome = serde_json::json!({
        "type": "connected", "attendant_id": attendant_id.clone(),
        "message": "Connected to attendant notification service", "timestamp": Utc::now().to_rfc3339()
    });
    if sender
        .send(Message::Text(welcome.to_string()))
        .await
        .is_err()
    {
        log::error!("Failed to send welcome message to attendant");
        return;
    }

    let mut events = crate::events::subscribe();
    let mut keepalive = tokio::time::interval(Duration::from_secs(25));
    keepalive.tick().await;

    loop {
        tokio::select! {
            incoming = receiver.next() => match incoming {
                Some(Ok(Message::Close(_))) | None => break,
                Some(Ok(Message::Ping(payload))) => {
                    if sender.send(Message::Pong(payload)).await.is_err() {
                        break;
                    }
                }
                Some(Ok(_)) => {}
                Some(Err(e)) => {
                    debug!("Attendant {} receive error: {}", attendant_id, e);
                    break;
                }
            },
            event = events.recv() => match event {
                Ok(value) => {
                    if sender.send(Message::Text(value.to_string())).await.is_err() {
                        break;
                    }
                }
                Err(RecvError::Lagged(missed)) => {
                    let frame = serde_json::json!({
                        "type": "lagged", "missed": missed,
                        "timestamp": Utc::now().to_rfc3339()
                    });
                    if sender.send(Message::Text(frame.to_string())).await.is_err() {
                        break;
                    }
                }
                Err(RecvError::Closed) => break,
            },
            _ = keepalive.tick() => {
                let frame = serde_json::json!({
                    "type": "keepalive", "timestamp": Utc::now().to_rfc3339()
                });
                if sender.send(Message::Text(frame.to_string())).await.is_err() {
                    break;
                }
            }
        }
    }
    info!("Attendant WebSocket disconnected: {}", attendant_id);
}
