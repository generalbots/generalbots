//! Streaming translation (#3096).
//!
//! The run is streamed as server-sent events, and it is authenticated exactly
//! like every other workspace route: a translation costs money and touches one
//! account's documents, so the socket may not be opened without a verified
//! caller. That means the client reads the stream with `fetch` (which carries
//! the Authorization header) rather than `EventSource` (which cannot), the same
//! reason the workspace never declares this route anonymous.
//!
//! A segment is sent as soon as the model finishes its line, so the review
//! table fills in while the rest of the document is still being translated.

use axum::extract::{Path, Query, State};
use axum::response::sse::{Event as SseEvent, KeepAlive, Sse};
use axum::response::{IntoResponse, Json};
use axum::Extension;
use futures::stream::unfold;
use serde::Deserialize;
use serde_json::json;
use std::convert::Infallible;
use std::pin::Pin;
use std::sync::Arc;

use botcore::shared::state::AppState;

use super::{conflict, internal, not_found, owner_key, unauthorized, ApiError};
use crate::main_module::translation::budget;
use crate::main_module::translation::engine::Plan;
use crate::main_module::translation::engine_stream::{self, StreamEvent};
use crate::main_module::translation::job;
use crate::main_module::translation::store;
use crate::main_module::translation::store_glossary;
use crate::main_module::translation::store_job;
use crate::main_module::translation::types::run_state;
use crate::security::auth::AuthenticatedUser;

/// The stream a browser keeps open for one run.
type TranslationStream = Pin<Box<dyn futures::Stream<Item = Result<SseEvent, Infallible>> + Send>>;

#[derive(Debug, Deserialize)]
pub struct StreamQuery {
    #[serde(default)]
    pub session_id: Option<uuid::Uuid>,
    /// Per-run cost cap in micro-USD, stricter than the deployment default.
    #[serde(default)]
    pub max_cost_micro: Option<i64>,
}

/// `GET /api/translation/jobs/:job_id/stream` — stream a translation run.
pub async fn stream_draft(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(job_id): Path<String>,
    Query(query): Query<StreamQuery>,
) -> Result<Sse<TranslationStream>, axum::response::Response> {
    let owner = match owner_key(&user) {
        Some(owner) => owner,
        None => return Err(unauthorized().into_response()),
    };
    let mut conn = match state.conn.get() {
        Ok(conn) => conn,
        Err(error) => return Err(failed(internal(error, "translation stream: pool"))),
    };
    let draft = match store::load_draft(&mut conn, &owner, &job_id) {
        Ok(Some(draft)) => draft,
        Ok(None) => return Err(not_found().into_response()),
        Err(error) => return Err(failed(internal(error, "translation stream: draft read"))),
    };
    let pending = match store::load_pending(&mut conn, &owner, &job_id) {
        Ok(pending) => pending,
        Err(error) => return Err(failed(internal(error, "translation stream: segments"))),
    };
    if pending.is_empty() {
        return Err(failed(done_now()));
    }
    // A stream is a run like any other: it may only start from a queued state
    // and a cancel or a failure makes it a conflict, not a second run.
    match store_job::load_run(&mut conn, &owner, &job_id) {
        Ok(Some(run)) => {
            if !job::can_transition(&run.state, run_state::RUNNING) {
                let error = conflict(
                    job::conflict_code(&run.state),
                    &run.state,
                    "This translation job has already finished",
                );
                return Err(failed(error));
            }
            if let Err(error) = store_job::mark_running(&mut conn, &owner, &job_id) {
                return Err(failed(internal(error, "translation stream: mark running")));
            }
        }
        Ok(None) => return Err(not_found().into_response()),
        Err(error) => return Err(failed(internal(error, "translation stream: job read"))),
    }
    let terms = match store_glossary::load_job_terms(&mut conn, &owner, &draft.glossary_ids, &[]) {
        Ok(terms) => terms,
        Err(error) => return Err(failed(internal(error, "translation stream: glossary"))),
    };
    let plan = Plan {
        job_id: draft.id.clone(),
        owner_id: owner.clone(),
        bot_id: uuid::Uuid::parse_str(&draft.bot_id).unwrap_or_else(|_| uuid::Uuid::nil()),
        user_id: user.user_id,
        session_id: query.session_id.unwrap_or_else(uuid::Uuid::nil),
        source_language: draft.source_language.clone(),
        target_language: draft.target_language.clone(),
        strategy: draft.strategy,
        terms,
    };
    let pricing = budget::Pricing::from_env();
    let ledger = budget::CostLedger::new(budget::cap_for(
        query.max_cost_micro.unwrap_or(0),
        budget::cap_from_env(),
    ));
    let receiver = engine_stream::run_stream(state, plan, pending, ledger, pricing).await;
    let stream: TranslationStream = Box::pin(unfold(receiver, move |mut receiver| async move {
        match receiver.recv().await {
            Some(StreamEvent::Segment(segment)) => {
                let data = serde_json::to_string(&segment).unwrap_or_else(|_| "{}".to_string());
                Some((
                    Ok(SseEvent::default().event("segment").data(data)),
                    receiver,
                ))
            }
            Some(StreamEvent::Budget(spend)) => {
                let data = serde_json::to_string(&spend).unwrap_or_else(|_| "{}".to_string());
                Some((Ok(SseEvent::default().event("budget").data(data)), receiver))
            }
            Some(StreamEvent::Failed(code)) => {
                let data = json!({ "code": code }).to_string();
                Some((Ok(SseEvent::default().event("error").data(data)), receiver))
            }
            Some(StreamEvent::Done(summary)) => {
                let data = serde_json::to_string(&summary).unwrap_or_else(|_| "{}".to_string());
                Some((Ok(SseEvent::default().event("done").data(data)), receiver))
            }
            None => None,
        }
    }));
    Ok(Sse::new(stream).keep_alive(KeepAlive::default()))
}

/// Renders a workspace error as a response, so the socket and the JSON routes
/// answer the same sanitized body.
fn failed(error: ApiError) -> axum::response::Response {
    error.into_response()
}

/// A draft with nothing left to translate answers with the finished report
/// instead of opening a stream that would never emit a segment.
fn done_now() -> ApiError {
    (
        axum::http::StatusCode::OK,
        Json(json!({
            "code": "translation_nothing_pending",
            "segments": [],
            "cost_micro": 0,
            "latency_ms": 0,
        })),
    )
}
