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
use diesel::Connection;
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

const REPLY_RECEIPTS_KEY: &str = "attendant_reply_receipts";
const MAX_REPLY_RECEIPTS: usize = 32;

#[derive(Debug, Deserialize)]
pub struct AttendantRespondRequest {
    pub session_id: String,
    pub message: String,
    pub attendant_id: String,
    #[serde(default)]
    pub client_message_id: Option<String>,
}

#[derive(Debug, serde::Serialize)]
pub struct AttendantRespondResponse {
    pub success: bool,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delivery: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duplicate: Option<bool>,
}

enum ReplyPersistError {
    NotQueued,
    NotOwner,
    Save(String),
    Task(String),
}

impl From<diesel::result::Error> for ReplyPersistError {
    fn from(error: diesel::result::Error) -> Self {
        Self::Save(error.to_string())
    }
}

fn respond_error(
    status: StatusCode,
    locale: &botlib::i18n::Locale,
    code: &str,
) -> (StatusCode, Json<AttendantRespondResponse>) {
    let message = botlib::i18n::get(locale, code);
    (
        status,
        Json(AttendantRespondResponse {
            success: false,
            message: message.clone(),
            error: Some(message),
            delivery: None,
            duplicate: None,
        }),
    )
}

fn respond_ok(
    locale: &botlib::i18n::Locale,
    delivery: &str,
    duplicate: bool,
) -> (StatusCode, Json<AttendantRespondResponse>) {
    let code = if delivery == "delivered" {
        "attendance-response-sent"
    } else {
        "attendance-response-accepted"
    };
    (
        StatusCode::OK,
        Json(AttendantRespondResponse {
            success: true,
            message: botlib::i18n::get(locale, code),
            error: None,
            delivery: Some(delivery.to_string()),
            duplicate: Some(duplicate),
        }),
    )
}

fn normalize_client_message_id(raw: Option<&str>) -> Result<Option<String>, ()> {
    match raw.map(str::trim) {
        None | Some("") => Ok(None),
        Some(value)
            if value.len() <= 128
                && value
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ':')) =>
        {
            Ok(Some(value.to_string()))
        }
        Some(_) => Err(()),
    }
}

fn receipt_state(context: &serde_json::Value, id: &str) -> Option<String> {
    let entries = context.get(REPLY_RECEIPTS_KEY)?.as_array()?;
    entries
        .iter()
        .find(|entry| entry.get("id").and_then(|value| value.as_str()) == Some(id))
        .and_then(|entry| entry.get("state"))
        .and_then(|value| value.as_str())
        .map(str::to_string)
}

fn set_receipt_state(context: &mut serde_json::Value, id: &str, state: &str) {
    let now = Utc::now().to_rfc3339();
    if !context.is_object() {
        *context = serde_json::json!({});
    }
    let Some(object) = context.as_object_mut() else {
        return;
    };
    let mut entries = match object.get(REPLY_RECEIPTS_KEY).and_then(|value| value.as_array()) {
        Some(values) => values.clone(),
        None => Vec::new(),
    };
    let mut found = false;
    for entry in &mut entries {
        if entry.get("id").and_then(|value| value.as_str()) == Some(id) {
            if let Some(entry_object) = entry.as_object_mut() {
                entry_object.insert("state".to_string(), serde_json::json!(state));
                entry_object.insert("updated_at".to_string(), serde_json::json!(now.clone()));
            }
            found = true;
            break;
        }
    }
    if !found {
        entries.push(serde_json::json!({
            "id": id,
            "state": state,
            "updated_at": now.clone(),
        }));
    }
    if entries.len() > MAX_REPLY_RECEIPTS {
        let start = entries.len() - MAX_REPLY_RECEIPTS;
        entries.drain(0..start);
    }
    object.insert(
        REPLY_RECEIPTS_KEY.to_string(),
        serde_json::Value::Array(entries),
    );
}

async fn persist_attendant_reply(
    config: &Arc<AttendanceConfig>,
    session: &crate::models::UserSession,
    message: &str,
    attendant_id: &str,
    client_message_id: Option<&str>,
) -> Result<Option<String>, ReplyPersistError> {
    let session_id = session.id;
    let bot_id = session.bot_id;
    let attendant = attendant_id.to_string();
    let client_id = client_message_id.map(str::to_string);
    let message = message.to_string();
    let hook = config.save_message.clone();
    let encrypted = if hook.is_none() {
        let key_bytes = derive_scope_key(&config.master_key, "message", &bot_id);
        match encrypt_field(&message, &key_bytes) {
            Ok(value) => Some(value),
            Err(error) => return Err(ReplyPersistError::Save(error.to_string())),
        }
    } else {
        None
    };

    let pool = config.pool.clone();
    let joined = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| ReplyPersistError::Task(format!("pool: {error}")))?;
        conn.transaction::<Option<String>, ReplyPersistError, _>(|tx| {
            use crate::schema::user_sessions;
            let current = user_sessions::table
                .filter(user_sessions::id.eq(session_id))
                .for_update()
                .first::<crate::models::UserSession>(tx)
                .map_err(|error| ReplyPersistError::Save(format!("session lock: {error}")))?;
            let needs_human = current
                .context_data
                .get("needs_human")
                .and_then(|value| value.as_bool())
                .unwrap_or(false);
            if !needs_human {
                return Err(ReplyPersistError::NotQueued);
            }
            let assigned = current
                .context_data
                .get("assigned_to")
                .and_then(|value| value.as_str());
            if assigned != Some(attendant.as_str()) {
                return Err(ReplyPersistError::NotOwner);
            }
            let mut context = current.context_data.clone();
            if let Some(id) = client_id.as_deref() {
                if let Some(state) = receipt_state(&context, id) {
                    return Ok(Some(state));
                }
            }
            if let Some(ref save_fn) = hook {
                save_fn(session_id, &message, "attendant", 2)
                    .map_err(ReplyPersistError::Save)?;
            } else {
                use crate::schema::message_history;
                let encrypted_content = match encrypted.as_deref() {
                    Some(value) => value.to_string(),
                    None => String::new(),
                };
                diesel::insert_into(message_history::table)
                    .values((
                        message_history::id.eq(Uuid::new_v4()),
                        message_history::session_id.eq(session_id),
                        message_history::user_id.eq(session_id),
                        message_history::role.eq(2),
                        message_history::content_encrypted.eq(encrypted_content),
                        message_history::message_type.eq(1),
                        message_history::message_index.eq(0i32),
                        message_history::created_at.eq(diesel::dsl::now),
                    ))
                    .execute(tx)
                    .map_err(|error| ReplyPersistError::Save(format!("Insert error: {error}")))?;
            }
            if let Some(id) = client_id.as_deref() {
                set_receipt_state(&mut context, id, "persisted");
            }
            let now = Utc::now();
            diesel::update(user_sessions::table.filter(user_sessions::id.eq(session_id)))
                .set((
                    user_sessions::context_data.eq(&context),
                    user_sessions::updated_at.eq(now),
                ))
                .execute(tx)
                .map_err(|error| ReplyPersistError::Save(format!("touch: {error}")))?;
            Ok(None)
        })
    })
    .await;
    match joined {
        Ok(result) => result,
        Err(error) => Err(ReplyPersistError::Task(format!("task: {error}"))),
    }
}

async fn update_reply_receipt(
    config: &Arc<AttendanceConfig>,
    session_id: Uuid,
    client_message_id: Option<&str>,
    state: &'static str,
) -> Result<(), String> {
    let Some(id) = client_message_id else {
        return Ok(());
    };
    let id = id.to_string();
    let state = state.to_string();
    let pool = config.pool.clone();
    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().map_err(|error| format!("pool: {error}"))?;
        conn.transaction::<(), String, _>(|tx| {
            use crate::schema::user_sessions;
            let session = user_sessions::table
                .filter(user_sessions::id.eq(session_id))
                .for_update()
                .first::<crate::models::UserSession>(tx)
                .map_err(|error| format!("session lock: {error}"))?;
            let mut context = session.context_data.clone();
            set_receipt_state(&mut context, &id, &state);
            diesel::update(user_sessions::table.filter(user_sessions::id.eq(session_id)))
                .set((
                    user_sessions::context_data.eq(&context),
                    user_sessions::updated_at.eq(Utc::now()),
                ))
                .execute(tx)
                .map_err(|error| format!("touch: {error}"))?;
            Ok(())
        })
    })
    .await;
    match result {
        Ok(inner) => inner,
        Err(error) => Err(format!("task: {error}")),
    }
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
        return respond_error(
            StatusCode::BAD_REQUEST,
            &locale,
            "error-attendance-session-id-invalid",
        );
    };
    let client_message_id =
        match normalize_client_message_id(request.client_message_id.as_deref()) {
            Ok(value) => value,
            Err(()) => {
                return respond_error(
                    StatusCode::BAD_REQUEST,
                    &locale,
                    "error-attendance-message-id-invalid",
                )
            }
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
        return respond_error(
            StatusCode::NOT_FOUND,
            &locale,
            "error-attendance-session-not-found",
        );
    };

    if !session
        .context_data
        .get("needs_human")
        .and_then(|value| value.as_bool())
        .unwrap_or(false)
    {
        return respond_error(StatusCode::CONFLICT, &locale, "error-attendance-not-queued");
    }

    let assigned = session
        .context_data
        .get("assigned_to")
        .and_then(|value| value.as_str());
    if assigned != Some(request.attendant_id.as_str()) {
        return respond_error(StatusCode::FORBIDDEN, &locale, "error-attendance-not-owner");
    }

    let previous = match persist_attendant_reply(
        &config,
        &session,
        &request.message,
        &request.attendant_id,
        client_message_id.as_deref(),
    )
    .await
    {
        Ok(previous) => previous,
        Err(ReplyPersistError::NotQueued) => {
            return respond_error(StatusCode::CONFLICT, &locale, "error-attendance-not-queued")
        }
        Err(ReplyPersistError::NotOwner) => {
            return respond_error(StatusCode::FORBIDDEN, &locale, "error-attendance-not-owner")
        }
        Err(ReplyPersistError::Save(error)) | Err(ReplyPersistError::Task(error)) => {
            log::error!("Failed to save attendant message: {error}");
            return respond_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                &locale,
                "error-attendance-save-failed",
            );
        }
    };
    let duplicate = previous.is_some();
    if let Some(state) = previous.as_deref() {
        match state {
            "handed_off" => return respond_ok(&locale, "handed_off", true),
            "delivered" => return respond_ok(&locale, "delivered", true),
            "handoff_pending" => return respond_ok(&locale, "handoff_pending", true),
            _ => {}
        }
    }

    let channel = session
        .context_data
        .get("channel")
        .and_then(|value| value.as_str())
        .unwrap_or("web")
        .to_string();
    let is_web = channel == "web";
    let delivery = if let Some(ref send_response) = config.send_bot_response {
        if let Err(error) = update_reply_receipt(
            &config,
            session.id,
            client_message_id.as_deref(),
            "handoff_pending",
        )
        .await
        {
            log::error!("Failed to record attendant reply handoff: {error}");
            return respond_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                &locale,
                "error-attendance-save-failed",
            );
        }
        let response = crate::models::BotResponse {
            bot_id: session.bot_id.to_string(),
            session_id: session.id.to_string(),
            user_id: session.user_id.clone(),
            channel: channel.clone(),
            content: request.message.clone(),
            ..Default::default()
        };
        match send_response(response) {
            Ok(()) => {
                let next = if is_web { "delivered" } else { "handed_off" };
                if let Err(error) = update_reply_receipt(
                    &config,
                    session.id,
                    client_message_id.as_deref(),
                    next,
                )
                .await
                {
                    log::warn!("Failed to record attendant reply delivery: {error}");
                }
                next
            }
            Err(error) => {
                warn!("Failed to send bot response: {}", error);
                if let Err(mark_error) = update_reply_receipt(
                    &config,
                    session.id,
                    client_message_id.as_deref(),
                    "handoff_rejected",
                )
                .await
                {
                    log::warn!("Failed to record rejected attendant handoff: {mark_error}");
                }
                return respond_error(
                    StatusCode::BAD_GATEWAY,
                    &locale,
                    "error-attendance-delivery-failed",
                );
            }
        }
    } else if is_web {
        if let Err(error) = update_reply_receipt(
            &config,
            session.id,
            client_message_id.as_deref(),
            "delivered",
        )
        .await
        {
            log::error!("Failed to record delivery of web attendant reply: {error}");
            return respond_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                &locale,
                "error-attendance-save-failed",
            );
        }
        "delivered"
    } else {
        if let Err(error) = update_reply_receipt(
            &config,
            session.id,
            client_message_id.as_deref(),
            "handoff_rejected",
        )
        .await
        {
            log::warn!("Failed to record rejected attendant handoff: {error}");
        }
        return respond_error(
            StatusCode::SERVICE_UNAVAILABLE,
            &locale,
            "error-attendance-delivery-unavailable",
        );
    };

    crate::events::publish(serde_json::json!({
        "type": "attendant_response",
        "session_id": session.id.to_string(),
        "content": request.message.clone(),
        "assigned_to": request.attendant_id.clone(),
        "timestamp": Utc::now().to_rfc3339(),
    }));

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
            channel: channel.clone(),
            content: request.message.clone(),
            timestamp: Utc::now().to_rfc3339(),
            assigned_to: Some(request.attendant_id.clone()),
            priority: 0,
        };
        broadcast_fn(notification);
    }

    respond_ok(&locale, delivery, duplicate)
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
