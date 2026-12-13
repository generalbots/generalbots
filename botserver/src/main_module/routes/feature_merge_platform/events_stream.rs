//! #3475 — administrative event stream contract.
//!
//! Filtered subscriptions keep the #2503 live contract: any authenticated
//! consumer receives only the event types it names, starting at the tail of
//! the stream. The unfiltered stream is the administrator's inspection
//! surface: it requires an administrator identity and starts with the most
//! recent [`ADMIN_BACKLOG`] envelopes so opening the console shows history
//! instead of an empty timeline. Live events continue after that backlog.

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::sse::{Event as SseEvent, KeepAlive, Sse};
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Json, Router};
use botcore::shared::state::AppState;
use botevents::office::runtime::runtime;
use botevents::NativeEnvelope;
use serde::Deserialize;
use serde_json::json;
use std::convert::Infallible;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use crate::security::user_role::{derive_stable_user_uuid, resolve_user_role, ROLE_ADMIN};

type NativeEventStream = Pin<Box<dyn futures::Stream<Item = Result<SseEvent, Infallible>> + Send>>;

/// Recent envelopes an administrator sees when the inspector opens. The
/// stream stays append-only; this window is only the initial view.
const ADMIN_BACKLOG: usize = 300;

#[derive(Deserialize)]
struct StreamQuery {
    #[serde(default)]
    types: Option<String>,
    #[serde(default)]
    access_token: Option<String>,
}

/// The issue text uses a singular alias; the taxonomy publishes the plural
/// wire name. Both resolve to the same canonical event type.
fn canonical_type(name: &str) -> &str {
    if name == "sheet.exported" {
        "sheets.exported"
    } else {
        name
    }
}

fn parse_types(raw: Option<&str>) -> Vec<String> {
    raw.map_or_else(Vec::new, |value| {
        value
            .split(',')
            .map(str::trim)
            .filter(|item| !item.is_empty())
            .map(canonical_type)
            .map(str::to_string)
            .collect()
    })
}

fn cookie_value(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get(header::COOKIE)
        .and_then(|value| value.to_str().ok())
        .and_then(|cookies| {
            cookies.split(';').find_map(|pair| {
                let mut parts = pair.trim().splitn(2, '=');
                if parts.next() == Some(name) {
                    parts.next().map(str::to_string)
                } else {
                    None
                }
            })
        })
}

struct StreamCaller {
    user_id: String,
    roles: Vec<String>,
}

fn token_caller(token: Option<&str>) -> Option<StreamCaller> {
    let (user_id, roles) =
        token.and_then(crate::main_module::routes::anonymous_auth::resolve_token_user)?;
    Some(StreamCaller { user_id, roles })
}

/// The stream is reached through `EventSource`/WebSocket, which cannot set an
/// Authorization header, so credentials come as `?access_token=` or the
/// `gb-access-token` cookie. Admin status is resolved from the token's group
/// roles first and from RBAC membership second, exactly like the chat
/// handshake (`anonymous_auth::resolve_session_user`).
fn caller_is_admin(state: &AppState, caller: &StreamCaller) -> bool {
    if caller
        .roles
        .iter()
        .any(|role| botsecurity::rbac_middleware::is_admin_group_name(role))
    {
        return true;
    }
    let user_id = derive_stable_user_uuid(&caller.user_id);
    resolve_user_role(&state.conn, user_id) == ROLE_ADMIN
}

fn error_json(status: StatusCode, code: &str) -> axum::response::Response {
    (status, Json(json!({ "error": code }))).into_response()
}

/// Authenticates the handshake and enforces the administrative contract for
/// the unfiltered stream. Returns the event-type filter (`[]` means all).
fn authorize(
    state: &AppState,
    headers: &HeaderMap,
    params: &StreamQuery,
) -> Result<Vec<String>, axum::response::Response> {
    let token = params
        .access_token
        .clone()
        .or_else(|| cookie_value(headers, "gb-access-token"));
    let Some(caller) = token_caller(token.as_deref()) else {
        return Err(error_json(
            StatusCode::UNAUTHORIZED,
            "authentication_required",
        ));
    };
    let types = parse_types(params.types.as_deref());
    if types.is_empty() && !caller_is_admin(state, &caller) {
        return Err(error_json(StatusCode::FORBIDDEN, "admin_required"));
    }
    Ok(types)
}

/// First stream index a subscriber sees. Filtered consumers start at the tail;
/// the administrator inspector starts at the recent backlog window.
fn stream_start(len: usize, all_types: bool) -> usize {
    if all_types {
        len.saturating_sub(ADMIN_BACKLOG)
    } else {
        len
    }
}

/// `GET /ws/events/stream` — server-sent events for the native queue. It lives
/// under the anonymous-allowed `/ws` prefix so `EventSource` (which cannot set
/// an Authorization header) can authenticate with the `access_token` query
/// parameter, exactly like the chat socket.
async fn stream_events(
    State(state): State<Arc<AppState>>,
    Query(params): Query<StreamQuery>,
    headers: HeaderMap,
) -> Result<Sse<NativeEventStream>, axum::response::Response> {
    let types = authorize(&state, &headers, &params)?;
    let start = stream_start(runtime().stream().len(), types.is_empty());
    let pending: Vec<NativeEnvelope> = runtime().stream().since(start).into_iter().rev().collect();
    // Advance past everything captured in the backlog; the socket continues
    // from the first envelope that arrived after it was built.
    let cursor = start + pending.len();
    let stream = futures::stream::unfold(
        (cursor, types, pending),
        move |(mut cursor, types, mut pending)| async move {
            loop {
                if pending.is_empty() {
                    let fresh = runtime().stream().since(cursor);
                    if fresh.is_empty() {
                        tokio::time::sleep(Duration::from_millis(400)).await;
                        continue;
                    }
                    cursor += fresh.len();
                    pending = fresh.into_iter().rev().collect();
                }
                let envelope = match pending.pop() {
                    Some(envelope) => envelope,
                    None => continue,
                };
                if !types.is_empty() && !types.iter().any(|name| name == &envelope.event_type) {
                    continue;
                }
                let data = serde_json::to_string(&envelope).unwrap_or_else(|_| "{}".to_string());
                let event = SseEvent::default().event("native").data(data);
                return Some((Ok(event), (cursor, types, pending)));
            }
        },
    );
    let boxed: NativeEventStream = Box::pin(stream);
    Ok(Sse::new(boxed).keep_alive(KeepAlive::default()))
}

/// `GET /ws/events` — the same native stream over a WebSocket, for browsers
/// that cannot use `EventSource` (and for the suite's push automation). The
/// unfiltered socket is the administrator inspector and opens with backlog.
async fn events_ws(
    State(state): State<Arc<AppState>>,
    ws: WebSocketUpgrade,
    Query(params): Query<StreamQuery>,
    headers: HeaderMap,
) -> axum::response::Response {
    let types = match authorize(&state, &headers, &params) {
        Ok(types) => types,
        Err(response) => return response,
    };
    let start = stream_start(runtime().stream().len(), types.is_empty());
    let backlog: Vec<NativeEnvelope> = runtime().stream().since(start);
    let cursor = start + backlog.len();
    ws.on_upgrade(move |socket| serve_events_ws(socket, types, cursor, backlog))
}

async fn serve_events_ws(
    mut socket: WebSocket,
    types: Vec<String>,
    mut cursor: usize,
    backlog: Vec<NativeEnvelope>,
) {
    for envelope in backlog {
        if !types.is_empty() && !types.iter().any(|name| name == &envelope.event_type) {
            continue;
        }
        let text = serde_json::to_string(&envelope).unwrap_or_else(|_| "{}".to_string());
        if socket.send(Message::Text(text)).await.is_err() {
            return;
        }
    }
    let mut ticker = tokio::time::interval(Duration::from_millis(400));
    loop {
        tokio::select! {
            _ = ticker.tick() => {
                let fresh = runtime().stream().since(cursor);
                for envelope in fresh {
                    cursor += 1;
                    if !types.is_empty()
                        && !types.iter().any(|name| name == &envelope.event_type)
                    {
                        continue;
                    }
                    let text =
                        serde_json::to_string(&envelope).unwrap_or_else(|_| "{}".to_string());
                    if socket.send(Message::Text(text)).await.is_err() {
                        return;
                    }
                }
            }
            incoming = socket.recv() => {
                match incoming {
                    Some(Ok(_)) => continue,
                    _ => return,
                }
            }
        }
    }
}

/// Mounts the administrative event push surface on the botserver API router.
pub(super) fn merge_events_stream(api_router: &mut Router<Arc<AppState>>) {
    *api_router = api_router.clone().merge(
        Router::new()
            .route("/ws/events/stream", get(stream_events))
            .route("/ws/events", get(events_ws)),
    );
}

#[cfg(test)]
mod events_stream_tests {
    use super::{parse_types, stream_start, ADMIN_BACKLOG};

    #[test]
    fn empty_filter_is_the_admin_all_stream() {
        assert!(parse_types(None).is_empty());
        assert!(parse_types(Some("")).is_empty());
        assert!(parse_types(Some(" , ")).is_empty());
    }

    #[test]
    fn filtered_types_are_trimmed_and_canonicalized() {
        let types = parse_types(Some(" sheet.exported, doc.created "));
        assert_eq!(
            types,
            vec!["sheets.exported".to_string(), "doc.created".to_string()]
        );
    }

    #[test]
    fn admin_inspector_opens_on_the_recent_backlog() {
        assert_eq!(stream_start(1_000, true), 1_000 - ADMIN_BACKLOG);
        assert_eq!(stream_start(ADMIN_BACKLOG, true), 0);
        assert_eq!(stream_start(5, true), 0);
        assert_eq!(stream_start(1_000, false), 1_000);
    }
}
