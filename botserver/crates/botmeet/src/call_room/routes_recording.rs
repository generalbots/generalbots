//! Recording and transcript routes for room calls (#3151).
//!
//! Controls are host-only and need explicit consent. With no recorder
//! configured the answer is the typed `not_configured` (HTTP 501) — never a
//! pretend "recording" flag. The transcript endpoint only attaches the artifact
//! reference and requires a configured speech-to-text service; the text is
//! produced from the stored media, never fabricated here.

use axum::{
    extract::{Extension, Path, State},
    response::Json,
};
use std::sync::Arc;
use uuid::Uuid;

use botcore::shared::state::AppState;
use botsecurity::auth::AuthenticatedUser;

use crate::conversation_errors::ConversationError;
use crate::conversation_store::DbPool;
use crate::stt::SttEndpoint;

use super::recording;
use super::routes::{fail, member, pool_for, require_host, ApiError, ApiResult};
use super::store;
use super::types::{CallRecordingView, RecordingStartBody, TranscriptBody};

async fn active_id(pool: &DbPool, room: Uuid) -> Result<Uuid, ApiError> {
    store::active(pool, room)
        .await
        .map_err(fail)?
        .map(|call| call.id)
        .ok_or_else(|| fail(ConversationError::NoActiveCall))
}

/// `POST {base}/:id/recording/start` — legacy alias, active call of the room.
pub async fn start_active(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(room): Path<Uuid>,
    body: Option<Json<RecordingStartBody>>,
) -> ApiResult<CallRecordingView> {
    let pool = pool_for(&state).await?;
    let call_id = active_id(&pool, room).await?;
    start_impl(&state, &user, room, call_id, body).await
}

/// `POST {base}/:id/calls/:call_id/recording/start`
pub async fn start(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path((room, call_id)): Path<(Uuid, Uuid)>,
    body: Option<Json<RecordingStartBody>>,
) -> ApiResult<CallRecordingView> {
    start_impl(&state, &user, room, call_id, body).await
}

async fn start_impl(
    state: &Arc<AppState>,
    user: &AuthenticatedUser,
    room: Uuid,
    call_id: Uuid,
    body: Option<Json<RecordingStartBody>>,
) -> ApiResult<CallRecordingView> {
    let pool = pool_for(state).await?;
    require_host(&pool, &user, room, call_id).await?;
    let consent = body.map(|Json(body)| body).and_then(|body| body.consent);
    Ok(Json(
        recording::start(&pool, room, call_id, user.user_id, consent)
            .await
            .map_err(fail)?,
    ))
}

/// `POST {base}/:id/recording/stop` — legacy alias, active call of the room.
pub async fn stop_active(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(room): Path<Uuid>,
) -> ApiResult<CallRecordingView> {
    let pool = pool_for(&state).await?;
    let call_id = active_id(&pool, room).await?;
    stop_impl(&state, &user, room, call_id).await
}

/// `POST {base}/:id/calls/:call_id/recording/stop`
pub async fn stop(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path((room, call_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<CallRecordingView> {
    stop_impl(&state, &user, room, call_id).await
}

async fn stop_impl(
    state: &Arc<AppState>,
    user: &AuthenticatedUser,
    room: Uuid,
    call_id: Uuid,
) -> ApiResult<CallRecordingView> {
    let pool = pool_for(state).await?;
    require_host(&pool, &user, room, call_id).await?;
    Ok(Json(
        recording::stop(&pool, room, call_id).await.map_err(fail)?,
    ))
}

/// `GET {base}/:id/calls/:call_id/recording`
pub async fn state_of(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path((room, call_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Option<CallRecordingView>> {
    let pool = pool_for(&state).await?;
    member(&pool, &user, room).await?;
    let call = store::load(&pool, room, call_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| fail(ConversationError::NoActiveCall))?;
    Ok(Json(call.recording))
}

/// `POST {base}/:id/calls/:call_id/recording/transcript`
///
/// Requires a stopped, consented recording and a configured speech-to-text
/// service. The response carries the artifact reference; this endpoint never
/// writes transcript text itself.
pub async fn transcript(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path((room, call_id)): Path<(Uuid, Uuid)>,
    body: Option<Json<TranscriptBody>>,
) -> ApiResult<CallRecordingView> {
    let pool = pool_for(&state).await?;
    require_host(&pool, &user, room, call_id).await?;
    let bot_id = user.current_bot_id.unwrap_or_else(Uuid::nil);
    if SttEndpoint::resolve(&state, bot_id).is_none() {
        log::info!("meet calls: transcript refused for call {call_id}: speech-to-text is off");
        return Err(fail(ConversationError::NotConfigured));
    }
    let language = body.map(|Json(body)| body).and_then(|body| body.language);
    Ok(Json(
        recording::attach_transcript(&pool, room, call_id, language.as_deref())
            .await
            .map_err(fail)?,
    ))
}
