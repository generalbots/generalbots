//! HTTP handlers for persistent room spaces (#3147).
//!
//! The handler's job is identity, tenant scope and the role matrix. All store
//! work lives in `room_store`; every refusal is a typed `ConversationError`
//! so the UI switches on a code, never on prose.

use axum::{
    extract::{Extension, Path, Query, State},
    http::StatusCode,
    response::Json,
};
use serde::Deserialize;
use std::sync::Arc;
use uuid::Uuid;

use botcore::shared::state::AppState;
use botsecurity::auth::AuthenticatedUser;

use crate::conversation_access::{require_member, scope_for, RoomAction, RoomMembership};
use crate::conversation_errors::{error_response, ConversationError};
use crate::conversation_types::ConversationResponse;
use crate::room_store;

pub(crate) type ApiError = (StatusCode, Json<serde_json::Value>);

pub(crate) async fn member_for(
    state: &Arc<AppState>,
    user: &AuthenticatedUser,
    conversation_id: Uuid,
) -> Result<RoomMembership, ApiError> {
    let scope = scope_for(&state.conn, user).await;
    require_member(&state.conn, conversation_id, scope)
        .await
        .map_err(|error| error_response(&error))
}

pub(crate) fn require_action(member: &RoomMembership, action: RoomAction) -> Result<(), ApiError> {
    if member.allows(action) {
        Ok(())
    } else {
        Err(error_response(&ConversationError::NotAllowed))
    }
}

#[derive(Debug, Deserialize)]
pub struct DiscoverParams {
    #[serde(alias = "q")]
    pub query: Option<String>,
    pub limit: Option<i64>,
}

pub async fn discover_rooms(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Query(params): Query<DiscoverParams>,
) -> Result<Json<Vec<room_store::DiscoveredRoom>>, ApiError> {
    let scope = scope_for(&state.conn, &user).await;
    room_store::discover_rooms(
        &state.conn,
        scope,
        params.query.as_deref(),
        params.limit.unwrap_or(50),
    )
    .await
    .map(Json)
    .map_err(|error| error_response(&error))
}

pub async fn get_room(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(conversation_id): Path<Uuid>,
) -> Result<Json<ConversationResponse>, ApiError> {
    let _member = member_for(&state, &user, conversation_id).await?;
    room_store::room_for_member(&state.conn, conversation_id)
        .await
        .map(Json)
        .map_err(|error| error_response(&error))
}

pub async fn update_settings(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(conversation_id): Path<Uuid>,
    Json(req): Json<room_store::UpdateSettingsRequest>,
) -> Result<Json<ConversationResponse>, ApiError> {
    let member = member_for(&state, &user, conversation_id).await?;
    require_action(&member, RoomAction::Settings)?;
    room_store::update_settings(&state.conn, conversation_id, &req, &member)
        .await
        .map(Json)
        .map_err(|error| error_response(&error))
}

pub async fn add_member(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(conversation_id): Path<Uuid>,
    Json(req): Json<room_store::AddMemberRequest>,
) -> Result<Json<room_store::MembershipChange>, ApiError> {
    let member = member_for(&state, &user, conversation_id).await?;
    room_store::add_member(&state.conn, conversation_id, &req, &member)
        .await
        .map(Json)
        .map_err(|error| error_response(&error))
}

pub async fn remove_member(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path((conversation_id, target_user_id)): Path<(Uuid, Uuid)>,
) -> Result<Json<room_store::MembershipChange>, ApiError> {
    let member = member_for(&state, &user, conversation_id).await?;
    room_store::remove_member(&state.conn, conversation_id, target_user_id, &member)
        .await
        .map(Json)
        .map_err(|error| error_response(&error))
}

#[derive(Debug, Deserialize)]
pub struct RoleRequest {
    pub role: String,
}

pub async fn set_member_role(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path((conversation_id, target_user_id)): Path<(Uuid, Uuid)>,
    Json(req): Json<RoleRequest>,
) -> Result<Json<room_store::MembershipChange>, ApiError> {
    let member = member_for(&state, &user, conversation_id).await?;
    room_store::set_member_role(
        &state.conn,
        conversation_id,
        target_user_id,
        &req.role,
        &member,
    )
    .await
    .map(Json)
    .map_err(|error| error_response(&error))
}

#[derive(Debug, Deserialize)]
pub struct TransferRequest {
    pub user_id: Uuid,
}

pub async fn transfer_ownership(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(conversation_id): Path<Uuid>,
    Json(req): Json<TransferRequest>,
) -> Result<Json<room_store::MembershipChange>, ApiError> {
    let member = member_for(&state, &user, conversation_id).await?;
    room_store::transfer_ownership(&state.conn, conversation_id, req.user_id, &member)
        .await
        .map(Json)
        .map_err(|error| error_response(&error))
}

#[derive(Debug, Deserialize, Default)]
pub struct JoinRequestBody {
    pub message: Option<String>,
}

pub async fn request_join(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(conversation_id): Path<Uuid>,
    Json(body): Json<JoinRequestBody>,
) -> Result<Json<room_store::JoinRequestResponse>, ApiError> {
    let scope = scope_for(&state.conn, &user).await;
    let info = room_store::room_join_info(&state.conn, conversation_id, scope)
        .await
        .map_err(|error| error_response(&error))?
        .ok_or_else(|| error_response(&ConversationError::UnknownRoom))?;
    if info.archived || info.join_policy == "invite" {
        return Err(error_response(&ConversationError::NotAllowed));
    }
    match room_store::is_guest_account(&state.conn, user.user_id).await {
        Ok(true) => return Err(error_response(&ConversationError::NotAllowed)),
        Ok(false) => {}
        Err(error) => return Err(error_response(&error)),
    }
    room_store::create_join_request(
        &state.conn,
        conversation_id,
        user.user_id,
        body.message.as_deref(),
    )
    .await
    .map(Json)
    .map_err(|error| error_response(&error))
}

#[derive(Debug, Deserialize)]
pub struct RequestListParams {
    pub status: Option<String>,
}

pub async fn list_join_requests(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(conversation_id): Path<Uuid>,
    Query(params): Query<RequestListParams>,
) -> Result<Json<Vec<room_store::JoinRequestResponse>>, ApiError> {
    let member = member_for(&state, &user, conversation_id).await?;
    require_action(&member, RoomAction::Settings)?;
    room_store::list_join_requests(&state.conn, conversation_id, params.status.as_deref())
        .await
        .map(Json)
        .map_err(|error| error_response(&error))
}

pub async fn decide_join_request(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path((conversation_id, request_id, decision)): Path<(Uuid, Uuid, String)>,
) -> Result<Json<room_store::JoinRequestResponse>, ApiError> {
    let member = member_for(&state, &user, conversation_id).await?;
    require_action(&member, RoomAction::Settings)?;
    room_store::decide_join_request(
        &state.conn,
        conversation_id,
        request_id,
        &decision,
        member.user_id,
    )
    .await
    .map(Json)
    .map_err(|error| error_response(&error))
}

pub async fn create_invite(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(conversation_id): Path<Uuid>,
    Json(req): Json<room_store::CreateInviteRequest>,
) -> Result<Json<room_store::InviteCreated>, ApiError> {
    let scope = scope_for(&state.conn, &user).await;
    let member = match require_member(&state.conn, conversation_id, scope).await {
        Err(ConversationError::UnknownRoom) if user.is_authenticated() => {
            room_store::bind_live_room(&state.conn, conversation_id, &user)
                .map_err(|error| error_response(&error))?;
            member_for(&state, &user, conversation_id).await?
        }
        result => result.map_err(|error| error_response(&error))?,
    };
    room_store::create_invite(&state.conn, conversation_id, &req, &member)
        .await
        .map(Json)
        .map_err(|error| error_response(&error))
}

pub async fn list_invites(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(conversation_id): Path<Uuid>,
) -> Result<Json<Vec<room_store::InviteSummary>>, ApiError> {
    let member = member_for(&state, &user, conversation_id).await?;
    require_action(&member, RoomAction::Invite)?;
    room_store::list_invites(&state.conn, conversation_id)
        .await
        .map(Json)
        .map_err(|error| error_response(&error))
}

pub async fn revoke_invite(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path((conversation_id, invite_id)): Path<(Uuid, Uuid)>,
) -> Result<Json<room_store::MembershipChange>, ApiError> {
    let member = member_for(&state, &user, conversation_id).await?;
    require_action(&member, RoomAction::Invite)?;
    room_store::revoke_invite(&state.conn, conversation_id, invite_id, member.user_id)
        .await
        .map(Json)
        .map_err(|error| error_response(&error))
}

#[derive(Deserialize)]
pub struct InviteRedemption {
    token: String,
}

// Keep the bearer capability out of access logs and browser history.
pub async fn redeem_invite(
    state: State<Arc<AppState>>,
    user: Extension<AuthenticatedUser>,
    Json(payload): Json<InviteRedemption>,
) -> Result<Json<room_store::AcceptedInvite>, ApiError> {
    accept_invite(state, user, Path(payload.token)).await
}

pub async fn accept_invite(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(token): Path<String>,
) -> Result<Json<room_store::AcceptedInvite>, ApiError> {
    room_store::accept_invite(&state.conn, &token, &user)
        .await
        .map(Json)
        .map_err(|error| error_response(&error))
}

#[derive(Debug, Deserialize)]
pub struct AuditParams {
    pub limit: Option<i64>,
}

pub async fn list_audit(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(conversation_id): Path<Uuid>,
    Query(params): Query<AuditParams>,
) -> Result<Json<Vec<room_store::AuditEntry>>, ApiError> {
    let member = member_for(&state, &user, conversation_id).await?;
    require_action(&member, RoomAction::Settings)?;
    room_store::list_audit(&state.conn, conversation_id, params.limit.unwrap_or(100))
        .await
        .map(Json)
        .map_err(|error| error_response(&error))
}

pub async fn archive_room(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(conversation_id): Path<Uuid>,
) -> Result<Json<room_store::MembershipChange>, ApiError> {
    let member = member_for(&state, &user, conversation_id).await?;
    room_store::archive_room(&state.conn, conversation_id, &member)
        .await
        .map(Json)
        .map_err(|error| error_response(&error))
}

#[derive(Debug, Deserialize)]
pub struct DeleteRoomRequest {
    pub confirm: String,
}

pub async fn delete_room(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(conversation_id): Path<Uuid>,
    Json(req): Json<DeleteRoomRequest>,
) -> Result<Json<room_store::MembershipChange>, ApiError> {
    let member = member_for(&state, &user, conversation_id).await?;
    room_store::delete_room(&state.conn, conversation_id, &req.confirm, &member)
        .await
        .map(Json)
        .map_err(|error| error_response(&error))
}
