use std::collections::HashMap;
use std::sync::Arc;

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use futures_util::{SinkExt, StreamExt};
use diesel::RunQueryDsl;
use serde::Deserialize;
use uuid::Uuid;

use botcore::shared::state::AppState;

/// Query parameters accepted by the progress stream. The suite proxies the
/// browser's session token here; a direct client may send it in the cookie or
/// as a Bearer header instead.
#[derive(Debug, Default, Deserialize)]
pub struct ProgressQuery {
    #[serde(alias = "token")]
    pub access_token: Option<String>,
}

/// Verified subscriber identity and tenant scope (GHSA-cgrm-pcjq-w44p).
struct Caller {
    user_id: Uuid,
    branch_id: Option<Uuid>,
    platform_admin: bool,
}

fn token_from(headers: &HeaderMap, params: &ProgressQuery) -> Option<String> {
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
                matches!(name, "gb-access-token" | "gb_access_token").then(|| value.to_string())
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

/// Resolve the subscriber through the same token path the chat socket uses.
///
/// The previous handler accepted no credential at all, so the process-wide
/// broadcast was an unauthenticated cross-tenant feed. No verified token means
/// no stream: auth is a precondition, not a filter.
fn resolve_caller(state: &AppState, headers: &HeaderMap, params: &ProgressQuery) -> Option<Caller> {
    let token = token_from(headers, params)?;
    let (raw_id, _roles) =
        crate::main_module::routes::anonymous_auth::resolve_token_user(&token)?;
    let user_id = crate::security::user_role::derive_stable_user_uuid(&raw_id);

    let mut conn = state.conn.get().ok()?;

    #[derive(diesel::QueryableByName)]
    struct BranchRow {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
    }
    let branch_id = diesel::sql_query(
        "SELECT b.id FROM user_organizations uo \
           JOIN branches b ON b.org_id = uo.org_id \
          WHERE uo.user_id = $1 \
          ORDER BY uo.is_default DESC, b.created_at ASC LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(user_id)
    .get_result::<BranchRow>(&mut conn)
    .optional_ok()
    .map(|row| row.id);

    #[derive(diesel::QueryableByName)]
    struct EmailRow {
        #[diesel(sql_type = diesel::sql_types::Text)]
        email: String,
    }
    let email = diesel::sql_query("SELECT email FROM users WHERE id = $1 AND is_active = true LIMIT 1")
        .bind::<diesel::sql_types::Uuid, _>(user_id)
        .get_result::<EmailRow>(&mut conn)
        .optional_ok()
        .map(|row| row.email);
    let platform_admin = email
        .as_deref()
        .map(|email| {
            crate::security::botsecurity_auth::platform_admin::is_platform_admin_for_email(&mut conn, email)
                .unwrap_or(false)
        })
        .unwrap_or(false);

    Some(Caller {
        user_id,
        branch_id,
        platform_admin,
    })
}

/// Small helper so a missing row/`NULL` is `None` without repeating matches.
trait OptionalOk<T> {
    fn optional_ok(self) -> Option<T>;
}

impl<T> OptionalOk<T> for Result<T, diesel::result::Error> {
    fn optional_ok(self) -> Option<T> {
        match self {
            Ok(value) => Some(value),
            Err(diesel::result::Error::NotFound) => None,
            Err(error) => {
                log::debug!("[task-progress-ws] lookup failed: {error}");
                None
            }
        }
    }
}

/// Whether this event's task belongs to the caller's tenant.
///
/// Events carry only a task id, so ownership is resolved from the owning row:
/// a `tasks` row is matched by branch, a `conversation_autotasks` row by user,
/// and an AutoTask run keyed by bot id by the bot's branch. A task that cannot
/// be attributed is delivered to platform admins only (fail closed).
fn event_visible(
    state: &AppState,
    caller: &Caller,
    task_id: &str,
) -> bool {
    if caller.platform_admin {
        return true;
    }
    let Ok(task_uuid) = Uuid::parse_str(task_id) else {
        return false;
    };
    let Ok(mut conn) = state.conn.get() else {
        return false;
    };

    #[derive(diesel::QueryableByName)]
    struct BranchRow {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        branch_id: Uuid,
    }
    if let Ok(row) = diesel::sql_query("SELECT branch_id FROM tasks WHERE id = $1 LIMIT 1")
        .bind::<diesel::sql_types::Uuid, _>(task_uuid)
        .get_result::<BranchRow>(&mut conn)
    {
        return caller.branch_id == Some(row.branch_id);
    }

    #[derive(diesel::QueryableByName)]
    struct UserRow {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        user_id: Uuid,
    }
    if let Ok(row) = diesel::sql_query("SELECT user_id FROM conversation_autotasks WHERE id = $1 LIMIT 1")
        .bind::<diesel::sql_types::Uuid, _>(task_uuid)
        .get_result::<UserRow>(&mut conn)
    {
        return row.user_id == caller.user_id;
    }

    if let Ok(row) = diesel::sql_query("SELECT branch_id FROM bots WHERE id = $1 LIMIT 1")
        .bind::<diesel::sql_types::Uuid, _>(task_uuid)
        .get_result::<BranchRow>(&mut conn)
    {
        return caller.branch_id == Some(row.branch_id);
    }

    false
}

/// GET /ws/task-progress — streams AutoTask progress events to clients.
///
/// botui proxies `/ws/task-progress[/:task_id]` here (see
/// `botui/src/ui_server/ws.rs::ws_task_progress_proxy`). Events come from the
/// shared `task_progress_broadcast` channel fed by AutoTask producers
/// (terminal output, LLM streaming, ...). Every subscriber is authenticated and
/// only receives events owned by its tenant; a task id filter alone is not an
/// authorization decision.
pub async fn task_progress_ws(
    ws: WebSocketUpgrade,
    State(state): State<Arc<AppState>>,
    Query(params): Query<ProgressQuery>,
    headers: HeaderMap,
) -> Response {
    let Some(caller) = resolve_caller(&state, &headers, &params) else {
        return (StatusCode::UNAUTHORIZED, "authentication required").into_response();
    };
    ws.on_upgrade(move |socket| task_progress_ws_loop(socket, state, None, caller))
}

/// GET /ws/task-progress/:task_id — same stream, filtered to one task.
pub async fn task_progress_ws_with_id(
    ws: WebSocketUpgrade,
    State(state): State<Arc<AppState>>,
    Path(task_id): Path<String>,
    Query(params): Query<ProgressQuery>,
    headers: HeaderMap,
) -> Response {
    let Some(caller) = resolve_caller(&state, &headers, &params) else {
        return (StatusCode::UNAUTHORIZED, "authentication required").into_response();
    };
    ws.on_upgrade(move |socket| task_progress_ws_loop(socket, state, Some(task_id), caller))
}

async fn task_progress_ws_loop(
    socket: WebSocket,
    state: Arc<AppState>,
    task_filter: Option<String>,
    caller: Caller,
) {
    let (mut sender, mut receiver) = socket.split();

    if let Some(filter) = task_filter.as_deref() {
        if !event_visible(&state, &caller, filter) {
            log::warn!(
                "[task-progress-ws] subscription refused for task {filter}: not owned by caller"
            );
            let _ = sender
                .send(Message::Text(
                    serde_json::json!({
                        "type": "forbidden",
                        "message": "This task does not belong to the caller."
                    })
                    .to_string(),
                ))
                .await;
            return;
        }
    }

    // Hello frame — the UI treats `{"type":"connected"}` as ready (see
    // botui/ui/suite/vibe/vibe-websocket.js).
    let hello = serde_json::json!({ "type": "connected" });
    if sender.send(Message::Text(hello.to_string())).await.is_err() {
        return;
    }

    let mut events_rx = match &state.task_progress_broadcast {
        Some(tx) => tx.subscribe(),
        None => {
            log::warn!("[task-progress-ws] no broadcast channel configured");
            return;
        }
    };

    // Ownership is stable per task id; resolve it once instead of on every
    // progress tick.
    let mut visibility: HashMap<String, bool> = HashMap::new();

    loop {
        tokio::select! {
            incoming = receiver.next() => {
                match incoming {
                    Some(Ok(Message::Text(text))) => {
                        if text == "ping"
                            && sender.send(Message::Text("pong".into())).await.is_err() {
                                break;
                            }
                    }
                    Some(Ok(Message::Close(_))) | None => break,
                    Some(Err(e)) => {
                        log::debug!("[task-progress-ws] client error: {e}");
                        break;
                    }
                    _ => {}
                }
            }
            event = events_rx.recv() => {
                match event {
                    Ok(evt) => {
                        if let Some(filter) = &task_filter {
                            if &evt.task_id != filter {
                                continue;
                            }
                        }
                        let visible = *visibility
                            .entry(evt.task_id.clone())
                            .or_insert_with(|| event_visible(&state, &caller, &evt.task_id));
                        if !visible {
                            continue;
                        }
                        match serde_json::to_string(&evt) {
                            Ok(payload) => {
                                if sender.send(Message::Text(payload)).await.is_err() {
                                    break;
                                }
                            }
                            Err(e) => log::warn!("[task-progress-ws] serialize failed: {e}"),
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(n)) => {
                        log::warn!("[task-progress-ws] lagged {n} events");
                    }
                    Err(_) => break,
                }
            }
        }
    }
    log::info!("[task-progress-ws] connection closed");
}

/// Convert an AutoTask-domain progress event into the core event type and
/// push it onto the shared broadcast channel consumed by /ws/task-progress.
///
/// The two structs are field-identical but live in different crates
/// (botautotask has no dependency on botcore), so the mapping is explicit —
/// the compiler forces an update here if either side gains fields.
#[cfg(feature = "automations")]
pub fn forward_autotask_event(app_state: &AppState, event: botautotask::types::TaskProgressEvent) {
    let core_event = botcore::shared::state::TaskProgressEvent {
        event_type: event.event_type.clone(),
        task_id: event.task_id.clone(),
        step: event.step.clone(),
        message: event.message.clone(),
        progress: event.progress,
        total_steps: event.total_steps,
        current_step: event.current_step,
        timestamp: event.timestamp.clone(),
        details: event.details.clone(),
        error: event.error.clone(),
        activity: event
            .activity
            .map(|a| botcore::shared::state::AgentActivity {
                phase: a.phase.clone(),
                items_processed: a.items_processed,
                items_total: a.items_total,
                speed_per_min: a.speed_per_min,
                eta_seconds: a.eta_seconds,
                current_item: a.current_item.clone(),
                bytes_processed: a.bytes_processed,
                tokens_used: a.tokens_used,
                files_created: a.files_created.clone(),
                tables_created: a.tables_created.clone(),
                log_lines: a.log_lines.clone(),
            }),
        text: event.text,
    };
    app_state.broadcast_task_progress(core_event);
}
