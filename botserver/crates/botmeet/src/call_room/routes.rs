//! HTTP surface for room calls (#3151).
//!
//! Every endpoint is room-scoped: membership is proven from the caller's own
//! tenant scope, never from the request body. A non-member without a signed
//! link gets the typed `not_member` denial; a link is verified against room,
//! call and caller before it can add anyone to a lobby or a call.

use axum::{
    extract::{Extension, Path, State},
    http::StatusCode,
    response::Json,
};
use std::sync::Arc;
use uuid::Uuid;

use botcore::shared::state::AppState;
use botsecurity::auth::AuthenticatedUser;

use crate::conversation_access::{scope_for, RoomMembership};
use crate::conversation_errors::{error_response, ConversationError};
use crate::conversation_store::DbPool;

use super::store::{self, CallAccess};
use super::types::{
    admission, clamp_max_participants, link_required_denial, may_decide, normalize_call_type,
    parse_decision, role_for, Admission, CallDetail, CallHistoryItem, CallJoinView, CallLinkBody,
    CallLinkView, CallRole, JoinCallBody, JoinPolicy, StartCallBody, WaitingRequestView,
    JOIN_POLICY_OPEN,
};
use super::{link, schema, waiting};

pub type ApiError = (StatusCode, Json<serde_json::Value>);
pub type ApiResult<T> = Result<Json<T>, ApiError>;

pub fn fail(error: ConversationError) -> ApiError {
    error_response(&error)
}

pub(crate) async fn pool_for(state: &Arc<AppState>) -> Result<DbPool, ApiError> {
    schema::ensure(&state.conn).await.map_err(fail)?;
    Ok(state.conn.clone())
}

/// Membership or a typed denial; a non-member never learns whether the room
/// exists (`require_member` maps another tenant to `unknown_room`).
pub(crate) async fn member(
    pool: &DbPool,
    user: &AuthenticatedUser,
    room: Uuid,
) -> Result<RoomMembership, ApiError> {
    let scope = scope_for(pool, user).await;
    crate::conversation_access::require_member(pool, room, scope)
        .await
        .map_err(fail)
}

fn role_of(membership: &RoomMembership, access: &CallAccess) -> CallRole {
    let is_host = !access.host_id.is_nil() && access.host_id == membership.user_id;
    role_for(membership.role, is_host)
}

pub(crate) async fn require_host(
    pool: &DbPool,
    user: &AuthenticatedUser,
    room: Uuid,
    call_id: Uuid,
) -> Result<CallDetail, ApiError> {
    let membership = member(pool, user, room).await?;
    let access = store::access(pool, room, call_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| fail(ConversationError::NoActiveCall))?;
    if role_of(&membership, &access) != CallRole::Host {
        return Err(fail(ConversationError::NotModerator));
    }
    store::load(pool, room, call_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| fail(ConversationError::NoActiveCall))
}

async fn active_call_id(pool: &DbPool, room: Uuid) -> Result<Uuid, ApiError> {
    store::active(pool, room)
        .await
        .map_err(fail)?
        .map(|call| call.id)
        .ok_or_else(|| fail(ConversationError::NoActiveCall))
}

/// `GET {base}/:id/calls/active`
pub async fn active(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(room): Path<Uuid>,
) -> ApiResult<Option<CallDetail>> {
    let pool = pool_for(&state).await?;
    member(&pool, &user, room).await?;
    Ok(Json(store::active(&pool, room).await.map_err(fail)?))
}

/// `GET {base}/:id/calls`
pub async fn history(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(room): Path<Uuid>,
) -> ApiResult<Vec<CallHistoryItem>> {
    let pool = pool_for(&state).await?;
    member(&pool, &user, room).await?;
    Ok(Json(store::history(&pool, room).await.map_err(fail)?))
}

/// `POST {base}/:id/calls/start`
pub async fn start(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(room): Path<Uuid>,
    body: Option<Json<StartCallBody>>,
) -> ApiResult<CallDetail> {
    let pool = pool_for(&state).await?;
    let membership = member(&pool, &user, room).await?;
    let body = body.map(|Json(body)| body);
    let policy =
        JoinPolicy::parse(body.as_ref().and_then(|b| b.join_policy.as_deref())).map_err(fail)?;
    let call_type = normalize_call_type(body.as_ref().and_then(|b| b.call_type.as_deref()));
    let requested_channel = body.as_ref().and_then(|b| b.channel_id);
    let channel = crate::channel_store::resolve(
        &pool,
        room,
        requested_channel,
        membership.user_id,
        membership.role,
        false,
    )
    .await
    .map_err(fail)?;
    if channel.archived {
        return Err(fail(ConversationError::NotAllowed));
    }
    let call = store::start(
        &pool,
        room,
        Some(channel.id),
        membership.user_id,
        &call_type,
        policy,
        clamp_max_participants(body.as_ref().and_then(|b| b.max_participants)),
    )
    .await
    .map_err(fail)?;
    Ok(Json(call))
}

/// Shared join path for the active-call alias and the explicit call route.
async fn join_impl(
    state: &Arc<AppState>,
    user: &AuthenticatedUser,
    room: Uuid,
    call_id: Uuid,
    body: Option<JoinCallBody>,
) -> Result<CallJoinView, ApiError> {
    let pool = pool_for(state).await?;
    let access = store::access(&pool, room, call_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| fail(ConversationError::NoActiveCall))?;
    if !access.active {
        return Err(fail(ConversationError::NoActiveCall));
    }
    let scope = scope_for(&pool, user).await;
    let membership = crate::conversation_access::require_member(&pool, room, scope).await;
    let link_token = body.as_ref().and_then(|b| b.link.as_deref());

    let role = match membership {
        Ok(membership) => role_of(&membership, &access),
        Err(ConversationError::NotMember) => {
            // The shared rule: no link, no entry (typed `not_member`).
            link_required_denial(false, link_token.is_some()).map_err(fail)?;
            let token = link_token.ok_or_else(|| fail(ConversationError::InvalidCallLink))?;
            let claims = link::verify(token, room, call_id, user.user_id).map_err(fail)?;
            let claimed = CallRole::parse(&claims.role);
            // A link never escalates: only the real call host keeps the host
            // role; anyone else is a guest whatever the claim says.
            if claimed == CallRole::Host && access.host_id == user.user_id {
                CallRole::Host
            } else {
                CallRole::Guest
            }
        }
        Err(error) => return Err(fail(error)),
    };

    let display_name = body.as_ref().and_then(|b| b.display_name.as_deref());
    match admission(access.policy, role) {
        Admission::Direct => {
            let call = store::join(&pool, room, call_id, user.user_id, role)
                .await
                .map_err(fail)?;
            Ok(CallJoinView {
                outcome: "joined".to_string(),
                role: role.as_str().to_string(),
                call: Some(call),
                request: None,
            })
        }
        Admission::Wait => {
            let request = waiting::knock(&pool, room, call_id, user.user_id, role, display_name)
                .await
                .map_err(fail)?;
            if request.status == "admitted" {
                let call = store::join(&pool, room, call_id, user.user_id, role)
                    .await
                    .map_err(fail)?;
                return Ok(CallJoinView {
                    outcome: "joined".to_string(),
                    role: role.as_str().to_string(),
                    call: Some(call),
                    request: Some(request),
                });
            }
            Ok(CallJoinView {
                outcome: request.status.clone(),
                role: role.as_str().to_string(),
                call: None,
                request: Some(request),
            })
        }
    }
}

/// `POST {base}/:id/calls/join` — joins the room's active call.
///
/// This is the legacy entry point kept for the call bar: it resolves the room's
/// active call and runs the same admission path.
pub async fn join_active(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(room): Path<Uuid>,
    body: Option<Json<JoinCallBody>>,
) -> ApiResult<CallJoinView> {
    let pool = pool_for(&state).await?;
    let call_id = active_call_id(&pool, room).await?;
    let view = join_impl(&state, &user, room, call_id, body.map(|Json(b)| b)).await?;
    Ok(Json(view))
}

/// `POST {base}/:id/calls/:call_id/join`
pub async fn join(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path((room, call_id)): Path<(Uuid, Uuid)>,
    body: Option<Json<JoinCallBody>>,
) -> ApiResult<CallJoinView> {
    let view = join_impl(&state, &user, room, call_id, body.map(|Json(b)| b)).await?;
    Ok(Json(view))
}

/// `POST {base}/:id/calls/leave`
pub async fn leave_active(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(room): Path<Uuid>,
) -> ApiResult<serde_json::Value> {
    let pool = pool_for(&state).await?;
    let call_id = active_call_id(&pool, room).await?;
    leave_call(&pool, &user, room, call_id).await
}

/// `POST {base}/:id/calls/:call_id/leave`
pub async fn leave(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path((room, call_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<serde_json::Value> {
    let pool = pool_for(&state).await?;
    leave_call(&pool, &user, room, call_id).await
}

async fn leave_call(
    pool: &DbPool,
    user: &AuthenticatedUser,
    room: Uuid,
    call_id: Uuid,
) -> ApiResult<serde_json::Value> {
    // A guest may leave a call they were admitted to without being a member,
    // so membership is attempted but not required: the participation row is the
    // proof and its absence answers `not_in_call`.
    match member(pool, user, room).await {
        Ok(_) => {}
        Err(error) if error.0 == StatusCode::NOT_FOUND => {}
        Err(error) => return Err(error),
    }
    store::leave(pool, room, call_id, user.user_id)
        .await
        .map_err(fail)?;
    Ok(Json(serde_json::json!({ "success": true })))
}

/// `POST {base}/:id/calls/end` — host ends for everyone.
pub async fn end_active(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(room): Path<Uuid>,
) -> ApiResult<serde_json::Value> {
    let pool = pool_for(&state).await?;
    let call_id = active_call_id(&pool, room).await?;
    end_call(&pool, &user, room, call_id).await
}

/// `POST {base}/:id/calls/:call_id/end`
pub async fn end(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path((room, call_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<serde_json::Value> {
    let pool = pool_for(&state).await?;
    end_call(&pool, &user, room, call_id).await
}

async fn end_call(
    pool: &DbPool,
    user: &AuthenticatedUser,
    room: Uuid,
    call_id: Uuid,
) -> ApiResult<serde_json::Value> {
    require_host(pool, user, room, call_id).await?;
    store::end(pool, room, call_id).await.map_err(fail)?;
    Ok(Json(serde_json::json!({ "success": true })))
}

/// `POST {base}/:id/calls/:call_id/link` — signed, expiring, caller-scoped.
///
/// A host may pass `for_user` to invite a guest; the link then names that
/// person and carries the guest role. Everyone else can only mint a link for
/// themselves, so a member cannot hand out identities.
pub async fn issue_link(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path((room, call_id)): Path<(Uuid, Uuid)>,
    body: Option<Json<CallLinkBody>>,
) -> ApiResult<CallLinkView> {
    let pool = pool_for(&state).await?;
    let membership = member(&pool, &user, room).await?;
    let access = store::access(&pool, room, call_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| fail(ConversationError::NoActiveCall))?;
    let role = role_of(&membership, &access);
    let requested_user = body.map(|Json(body)| body).and_then(|body| body.for_user);
    let (target, link_role) = match requested_user {
        Some(target) if target != membership.user_id => {
            if role != CallRole::Host {
                return Err(fail(ConversationError::NotModerator));
            }
            (target, CallRole::Guest)
        }
        _ => (membership.user_id, role),
    };
    let (token, expires_at) = link::issue(room, call_id, target, link_role).map_err(fail)?;
    log::info!(
        "meet calls: link issued for call {call_id} role={} fp={}",
        link_role.as_str(),
        link::fingerprint(&token)
    );
    Ok(Json(CallLinkView {
        url: format!("/meet?room={room}&call={call_id}&callLink={token}"),
        token,
        conversation_id: room,
        call_id,
        role: link_role.as_str().to_string(),
        expires_at,
    }))
}

/// `GET {base}/:id/calls/:call_id/waiting` — moderators only.
pub async fn list_waiting(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path((room, call_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Vec<WaitingRequestView>> {
    let pool = pool_for(&state).await?;
    let call = require_host(&pool, &user, room, call_id).await?;
    // An open call has no lobby: the typed answer says so instead of an empty
    // list that would imply a queue exists.
    if call.join_policy == JOIN_POLICY_OPEN {
        return Err(fail(ConversationError::WaitingRoomClosed));
    }
    Ok(Json(
        waiting::list(&pool, call_id, true).await.map_err(fail)?,
    ))
}

/// `POST {base}/:id/calls/:call_id/waiting/:request_id/:decision`
pub async fn decide(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path((room, call_id, request_id, decision)): Path<(Uuid, Uuid, Uuid, String)>,
) -> ApiResult<WaitingRequestView> {
    let pool = pool_for(&state).await?;
    let membership = member(&pool, &user, room).await?;
    let access = store::access(&pool, room, call_id)
        .await
        .map_err(fail)?
        .ok_or_else(|| fail(ConversationError::NoActiveCall))?;
    may_decide(role_of(&membership, &access)).map_err(fail)?;
    let admit = parse_decision(&decision).map_err(fail)?;
    let view = waiting::decide(&pool, room, call_id, request_id, membership.user_id, admit)
        .await
        .map_err(fail)?;
    Ok(Json(view))
}
