//! Live sample SSE subscription route (#4244).

use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::response::sse::{Event as SseEvent, KeepAlive, Sse};
use axum::response::Response;
use botcore::shared::state::AppState;
use futures::stream;
use serde::Deserialize;
use serde_json::json;
use std::convert::Infallible;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use super::workday_routes::{
    authorize_run, bearer, cookie_token, parse_run_id, resolve_actor, unauthorized, Actor,
};
use super::workday_store::{
    list_events_since, load_run, resolve_sample_session,
};

fn parse_events_token(headers: &HeaderMap, query: &EventsQuery) -> Option<String> {
    query
        .access_token
        .clone()
        .filter(|value| !value.trim().is_empty())
        .or_else(|| bearer(headers))
        .or_else(|| cookie_token(headers))
}

#[derive(Deserialize)]
pub struct EventsQuery {
    #[serde(default)]
    pub access_token: Option<String>,
    #[serde(default)]
    pub after: Option<i64>,
}

type SampleEventStream = Pin<Box<dyn futures::Stream<Item = Result<SseEvent, Infallible>> + Send>>;

pub async fn handle_events(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(run_raw): Path<String>,
    Query(query): Query<EventsQuery>,
) -> Result<Sse<SampleEventStream>, Response> {
    let token = parse_events_token(&headers, &query);
    let Some(actor) = resolve_actor(&state, &headers, token.as_deref()) else {
        return Err(unauthorized());
    };
    let run_id = parse_run_id(&run_raw)?;
    let run = authorize_run(&state, &actor, run_id)?;
    let after = query.after.unwrap_or(0).max(0);
    let stream_actor = actor.clone();
    let stream_token = token.unwrap_or_else(String::new);
    let stream = stream::unfold(
        (state.clone(), run.id, stream_actor, after, stream_token),
        |(state, run_id, actor, mut last_id, token)| async move {
            loop {
                // Colleague access is rechecked before every emission so a
                // rotated/revoked credential or a suspended run closes an
                // already-open EventSource instead of receiving later events.
                if let Actor::Colleague { session } = &actor {
                    let still_valid = resolve_sample_session(&state.conn, &token)
                        .ok()
                        .flatten()
                        .is_some_and(|current| {
                            current.run_id == run_id
                                && current.participant_id == session.participant_id
                                && current.role == session.role
                        });
                    if !still_valid {
                        return None;
                    }
                }
                let events = list_events_since(&state.conn, run_id, last_id)
                    .unwrap_or_else(|_| Vec::new());
                if let Some(event) = events.into_iter().next() {
                    last_id = event.id;
                    let data = json!({
                        "id": event.id,
                        "run_id": event.run_id,
                        "revision": event.revision,
                        "kind": event.kind,
                        "app_ids": event.app_ids,
                        "payload": event.payload,
                        "role": actor.role(),
                        "at": event.created_at.to_rfc3339()
                    });
                    let mut sse = SseEvent::default().event("sample").id(event.id.to_string());
                    if let Ok(text) = serde_json::to_string(&data) {
                        sse = sse.data(text);
                    }
                    return Some((Ok(sse), (state, run_id, actor, last_id, token)));
                }
                // A suspended or revoked run closes the stream; the client
                // reconnects or refreshes its saved selection.
                if let Ok(Some(current)) = load_run(&state.conn, run_id) {
                    if current.status != "active" {
                        return None;
                    }
                }
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
        },
    );
    let boxed: SampleEventStream = Box::pin(stream);
    Ok(Sse::new(boxed).keep_alive(KeepAlive::default()))
}

