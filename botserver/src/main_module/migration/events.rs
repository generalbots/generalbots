//! Authenticated progress snapshots for the Migration execution console.

use std::{convert::Infallible, pin::Pin, sync::Arc, time::Duration};

use axum::{
    extract::{Extension, Path, Query, State},
    http::HeaderMap,
    response::sse::{Event, KeepAlive, Sse},
};
use botcore::shared::state::AppState;
use futures::stream::{self, Stream};
use serde_json::json;
use uuid::Uuid;

use crate::security::auth_api::types::AuthenticatedUser;

use super::{engine::JobState, engine_routes::{self, JobQuery}, engine_store::MigrationStore, ApiError};

type JobEvents = Pin<Box<dyn Stream<Item = Result<Event, Infallible>> + Send>>;

pub(super) async fn events(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(job_id): Path<Uuid>,
    Query(query): Query<JobQuery>,
    headers: HeaderMap,
) -> Result<Sse<JobEvents>, ApiError> {
    let scope = engine_routes::scope(&state, &headers, &user, &query)?;
    let stream = stream::unfold(
        (state, scope, job_id, None::<String>, 0_u64, true),
        |(state, scope, job_id, previous, sequence, first)| async move {
            if !first {
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
            let mut conn = match state.conn.get() {
                Ok(conn) => conn,
                Err(_) => return None,
            };
            let job = match MigrationStore::get_job(
                &mut conn, scope.org_id, scope.branch_id, job_id,
            ) {
                Ok(Some(job)) => job,
                _ => return None,
            };
            if job.bundle_run.as_ref().is_some_and(|run| run.bot_id != scope.bot_id) {
                return None;
            }
            let updated = job.updated_at.to_rfc3339();
            let terminal = matches!(job.state, JobState::Done | JobState::Failed | JobState::RolledBack);
            if terminal && previous.as_deref() == Some(updated.as_str()) {
                return None;
            }
            if previous.as_deref() == Some(updated.as_str()) && !terminal {
                return Some((Ok(Event::default().comment("unchanged")),
                    (state, scope, job_id, previous, sequence, false)));
            }
            let next_sequence = sequence + 1;
            let payload = json!({ "kind": "snapshot", "job": job });
            let event = Event::default()
                .event("snapshot")
                .id(next_sequence.to_string())
                .data(payload.to_string());
            if terminal {
                return Some((Ok(event), (state, scope, job_id, Some(updated), next_sequence, true)));
            }
            Some((Ok(event), (state, scope, job_id, Some(updated), next_sequence, false)))
        },
    );
    Ok(Sse::new(Box::pin(stream) as JobEvents).keep_alive(KeepAlive::default()))
}
