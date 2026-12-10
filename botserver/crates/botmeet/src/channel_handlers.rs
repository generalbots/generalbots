//! HTTP surface for channels inside rooms (#3148).

use axum::{
    extract::{Extension, Path, Query, State},
    response::Json,
};
use serde::Deserialize;
use std::sync::Arc;
use uuid::Uuid;

use botcore::shared::state::AppState;
use botsecurity::auth::AuthenticatedUser;

use crate::channel_store::{self, ChannelReadState, ChannelResponse};
use crate::conversation_access::RoomAction;
use crate::conversation_errors::{error_response, ConversationError};
use crate::conversation_message_reads;
use crate::conversation_types::MessageResponse;
use crate::room_handlers::{member_for, require_action, ApiError};

#[derive(Debug, Deserialize)]
pub struct ListChannelsQuery {
    pub include_archived: Option<bool>,
}

pub async fn list_channels(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(room): Path<Uuid>,
    Query(query): Query<ListChannelsQuery>,
) -> Result<Json<Vec<ChannelResponse>>, ApiError> {
    let member = member_for(&state, &user, room).await?;
    let include_archived = query.include_archived.unwrap_or(false) && member.allows(RoomAction::Settings);
    channel_store::ensure_general(&state.conn, room, Some(member.user_id))
        .await
        .map_err(|error| error_response(&error))?;
    channel_store::list_for_user(&state.conn, room, member.user_id, include_archived)
        .await
        .map(Json)
        .map_err(|error| error_response(&error))
}

pub async fn create_channel(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(room): Path<Uuid>,
    Json(req): Json<channel_store::CreateChannelRequest>,
) -> Result<Json<ChannelResponse>, ApiError> {
    let member = member_for(&state, &user, room).await?;
    require_action(&member, RoomAction::CreateChannel)?;
    channel_store::create_channel(&state.conn, room, &req, member.user_id)
        .await
        .map(Json)
        .map_err(|error| error_response(&error))
}

pub async fn update_channel(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path((room, channel)): Path<(Uuid, Uuid)>,
    Json(req): Json<channel_store::UpdateChannelRequest>,
) -> Result<Json<ChannelResponse>, ApiError> {
    let member = member_for(&state, &user, room).await?;
    require_action(&member, RoomAction::Settings)?;
    channel_store::update_channel(&state.conn, room, channel, &req, member.user_id)
        .await
        .map(Json)
        .map_err(|error| error_response(&error))
}

pub async fn reorder_channels(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(room): Path<Uuid>,
    Json(req): Json<channel_store::ReorderRequest>,
) -> Result<Json<Vec<ChannelResponse>>, ApiError> {
    let member = member_for(&state, &user, room).await?;
    require_action(&member, RoomAction::Settings)?;
    channel_store::reorder_channels(&state.conn, room, &req.channel_ids, member.user_id)
        .await
        .map(Json)
        .map_err(|error| error_response(&error))
}

#[derive(Debug, Deserialize, Default)]
pub struct ArchiveBody {
    pub archived: Option<bool>,
}

pub async fn archive_channel(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path((room, channel)): Path<(Uuid, Uuid)>,
    body: Option<Json<ArchiveBody>>,
) -> Result<Json<ChannelResponse>, ApiError> {
    let member = member_for(&state, &user, room).await?;
    require_action(&member, RoomAction::Settings)?;
    let archived = body
        .as_ref()
        .and_then(|Json(body)| body.archived)
        .unwrap_or(true);
    channel_store::archive_channel(&state.conn, room, channel, archived, member.user_id)
        .await
        .map(Json)
        .map_err(|error| error_response(&error))
}

pub async fn add_channel_member(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path((room, channel)): Path<(Uuid, Uuid)>,
    Json(req): Json<channel_store::ChannelMemberRequest>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let member = member_for(&state, &user, room).await?;
    require_action(&member, RoomAction::Settings)?;
    let added = channel_store::add_channel_member(
        &state.conn,
        room,
        channel,
        &req,
        member.user_id,
    )
    .await
    .map_err(|error| error_response(&error))?;
    Ok(Json(serde_json::json!({ "success": true, "added": added })))
}

pub async fn list_channel_members(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path((room, channel)): Path<(Uuid, Uuid)>,
) -> Result<Json<Vec<channel_store::ChannelMemberView>>, ApiError> {
    let member = member_for(&state, &user, room).await?;
    crate::channel_store::resolve(
        &state.conn,
        room,
        Some(channel),
        member.user_id,
        member.role,
        false,
    )
    .await
    .map_err(|error| error_response(&error))?;
    channel_store::list_channel_members(&state.conn, channel)
        .await
        .map(Json)
        .map_err(|error| error_response(&error))
}

pub async fn remove_channel_member(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path((room, channel, target)): Path<(Uuid, Uuid, Uuid)>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let member = member_for(&state, &user, room).await?;
    require_action(&member, RoomAction::Settings)?;
    let removed = channel_store::remove_channel_member(
        &state.conn,
        room,
        channel,
        target,
        member.user_id,
    )
    .await
    .map_err(|error| error_response(&error))?;
    Ok(Json(serde_json::json!({ "success": true, "removed": removed })))
}

pub async fn read_state(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path((room, channel)): Path<(Uuid, Uuid)>,
) -> Result<Json<ChannelReadState>, ApiError> {
    let member = member_for(&state, &user, room).await?;
    crate::channel_store::resolve(
        &state.conn,
        room,
        Some(channel),
        member.user_id,
        member.role,
        false,
    )
    .await
    .map_err(|error| error_response(&error))?;
    channel_store::read_state(&state.conn, channel, member.user_id)
        .await
        .map(Json)
        .map_err(|error| error_response(&error))
}

pub async fn mark_read(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path((room, channel)): Path<(Uuid, Uuid)>,
) -> Result<Json<ChannelReadState>, ApiError> {
    let member = member_for(&state, &user, room).await?;
    crate::channel_store::resolve(
        &state.conn,
        room,
        Some(channel),
        member.user_id,
        member.role,
        false,
    )
    .await
    .map_err(|error| error_response(&error))?;
    channel_store::mark_read(&state.conn, channel, member.user_id)
        .await
        .map(Json)
        .map_err(|error| error_response(&error))
}

#[derive(Debug, Deserialize)]
pub struct PinsQuery {
    pub channel_id: Option<Uuid>,
}

pub async fn list_pins(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(room): Path<Uuid>,
    Query(query): Query<PinsQuery>,
) -> Result<Json<Vec<MessageResponse>>, ApiError> {
    let member = member_for(&state, &user, room).await?;
    let channel = crate::channel_store::resolve(
        &state.conn,
        room,
        query.channel_id,
        member.user_id,
        member.role,
        false,
    )
    .await
    .map_err(|error| error_response(&error))?;
    conversation_message_reads::list_pinned_messages(&state.conn, room, channel.id)
        .await
        .map(Json)
        .map_err(|error| error_response(&error))
}

/// Alias used by the channel admin panel: `/channels/:channel_id/pins`.
pub async fn list_channel_pins(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path((room, channel)): Path<(Uuid, Uuid)>,
) -> Result<Json<Vec<MessageResponse>>, ApiError> {
    let member = member_for(&state, &user, room).await?;
    let channel = crate::channel_store::resolve(
        &state.conn,
        room,
        Some(channel),
        member.user_id,
        member.role,
        false,
    )
    .await
    .map_err(|error| error_response(&error))?;
    conversation_message_reads::list_pinned_messages(&state.conn, room, channel.id)
        .await
        .map(Json)
        .map_err(|error| error_response(&error))
}
