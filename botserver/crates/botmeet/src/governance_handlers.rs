//! HTTP surface for #3152 governance, compliance and bot identity.

use axum::{
    extract::{Extension, Path, Query, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Json},
};
use serde::Deserialize;
use std::sync::Arc;
use uuid::Uuid;

use botcore::shared::state::AppState;
use botsecurity::auth::AuthenticatedUser;
use diesel::prelude::*;

use crate::conversation_access::MemberRole;
use crate::conversation_errors::{error_response, ConversationError};
use crate::conversation_message_reads;
use crate::conversation_messages;
use crate::conversation_types::{MessageResponse, SendMessageRequest};
use crate::governance_store::{self, RoomPolicyRequest};
use crate::room_handlers::{member_for, ApiError};

fn admin_or_owner(user: &AuthenticatedUser, role: MemberRole) -> bool {
    user.is_admin() || role == MemberRole::Owner
}

pub async fn moderate_member(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path((room, target)): Path<(Uuid, Uuid)>,
    Json(req): Json<governance_store::ModerateMemberRequest>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let member = member_for(&state, &user, room).await?;
    governance_store::moderate_member(&state.conn, room, target, &req, &member)
        .await
        .map(Json)
        .map_err(|error| error_response(&error))
}

pub async fn create_report(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(room): Path<Uuid>,
    Json(req): Json<governance_store::ReportRequest>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let member = member_for(&state, &user, room).await?;
    governance_store::create_report(&state.conn, room, member.user_id, &req)
        .await
        .map(Json)
        .map_err(|error| error_response(&error))
}

pub async fn list_reports(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(room): Path<Uuid>,
) -> Result<Json<Vec<serde_json::Value>>, ApiError> {
    let member = member_for(&state, &user, room).await?;
    governance_store::list_reports(&state.conn, room, &member)
        .await
        .map(Json)
        .map_err(|error| error_response(&error))
}

pub async fn update_policy(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(room): Path<Uuid>,
    Json(req): Json<RoomPolicyRequest>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let member = member_for(&state, &user, room).await?;
    governance_store::update_room_policy(&state.conn, room, &req, &member, user.is_admin())
        .await
        .map(Json)
        .map_err(|error| error_response(&error))
}

pub async fn get_policy(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(room): Path<Uuid>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let _member = member_for(&state, &user, room).await?;
    governance_store::get_room_policy(&state.conn, room)
        .await
        .map(Json)
        .map_err(|error| error_response(&error))
}

pub async fn purge(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(room): Path<Uuid>,
    Json(req): Json<governance_store::PurgeRequest>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let member = member_for(&state, &user, room).await?;
    if !admin_or_owner(&user, member.role) {
        return Err(error_response(&ConversationError::NotAllowed));
    }
    governance_store::purge_room(&state.conn, room, &req, member.user_id)
        .await
        .map(Json)
        .map_err(|error| error_response(&error))
}

#[derive(Debug, Deserialize)]
pub struct ExportQuery {
    pub channel_id: Option<Uuid>,
}

pub async fn export_room(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(room): Path<Uuid>,
    Query(query): Query<ExportQuery>,
) -> Result<impl IntoResponse, ApiError> {
    let member = member_for(&state, &user, room).await?;
    if !admin_or_owner(&user, member.role) {
        return Err(error_response(&ConversationError::NotAllowed));
    }
    let payload =
        governance_store::export_room(&state.conn, room, query.channel_id, member.user_id)
            .await
            .map_err(|error| error_response(&error))?;
    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_DISPOSITION,
        format!("attachment; filename=\"meet-room-{room}.json\"")
            .parse()
            .map_err(|_| error_response(&ConversationError::Internal))?,
    );
    headers.insert(
        header::CONTENT_TYPE,
        "application/json".parse().map_err(|_| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error_code": "internal_error" })),
            )
        })?,
    );
    Ok((headers, Json(payload)))
}

pub async fn create_bot(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(room): Path<Uuid>,
    Json(req): Json<governance_store::CreateBotRequest>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let member = member_for(&state, &user, room).await?;
    governance_store::create_bot(&state.conn, room, &req, &member)
        .await
        .map(Json)
        .map_err(|error| error_response(&error))
}

fn bot_token(headers: &HeaderMap) -> Option<String> {
    headers
        .get("x-meet-bot-token")
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

pub async fn bot_channels(
    State(state): State<Arc<AppState>>,
    Path(room): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<Vec<serde_json::Value>>, ApiError> {
    let token = bot_token(&headers).ok_or_else(|| error_response(&ConversationError::NotMember))?;
    let bot = governance_store::bot_from_token(&state.conn, room, &token)
        .await
        .map_err(|error| error_response(&error))?;
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)]
        name: String,
        #[diesel(sql_type = diesel::sql_types::Text)]
        slug: String,
        #[diesel(sql_type = diesel::sql_types::Bool)]
        is_private: bool,
    }
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT ch.id, ch.name, ch.slug, ch.is_private
         FROM meet_channels ch
         JOIN meet_channel_members cm ON cm.channel_id = ch.id
         WHERE ch.room_id = $1 AND cm.user_id = $2 AND ch.archived_at IS NULL
         ORDER BY ch.position, ch.created_at",
    )
    .bind::<diesel::sql_types::Uuid, _>(room)
    .bind::<diesel::sql_types::Uuid, _>(bot.bot_id)
    .get_results(&mut state.conn.get().map_err(|_| error_response(&ConversationError::Internal))?)
    .map_err(|error| {
        log::error!("meet bot channel list: {error}");
        error_response(&ConversationError::Internal)
    })?;
    Ok(Json(
        rows.into_iter()
            .map(|row| {
                serde_json::json!({
                    "id": row.id, "name": row.name, "slug": row.slug,
                    "is_private": row.is_private,
                })
            })
            .collect(),
    ))
}

pub async fn bot_messages(
    State(state): State<Arc<AppState>>,
    Path((room, channel)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
) -> Result<Json<Vec<MessageResponse>>, ApiError> {
    let token = bot_token(&headers).ok_or_else(|| error_response(&ConversationError::NotMember))?;
    let bot = governance_store::bot_from_token(&state.conn, room, &token)
        .await
        .map_err(|error| error_response(&error))?;
    governance_store::bot_channel_allowed(&state.conn, room, channel, bot.bot_id)
        .await
        .map_err(|error| error_response(&error))?;
    conversation_message_reads::list_channel_messages(&state.conn, room, Some(channel))
        .await
        .map(Json)
        .map_err(|error| error_response(&error))
}

pub async fn bot_post(
    State(state): State<Arc<AppState>>,
    Path((room, channel)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    Json(req): Json<SendMessageRequest>,
) -> Result<Json<MessageResponse>, ApiError> {
    let token = bot_token(&headers).ok_or_else(|| error_response(&ConversationError::NotMember))?;
    let bot = governance_store::bot_from_token(&state.conn, room, &token)
        .await
        .map_err(|error| error_response(&error))?;
    governance_store::bot_channel_allowed(&state.conn, room, channel, bot.bot_id)
        .await
        .map_err(|error| error_response(&error))?;
    let mut req = req;
    if req.message_type.is_none() {
        req.message_type = Some("card".to_string());
    }
    conversation_messages::send_message(
        &state.conn,
        room,
        channel,
        &req,
        bot.bot_id,
        &bot.name,
        &bot.kind,
        Some(if bot.kind == "app" { "APP" } else { "BOT" }),
        bot.role,
    )
    .await
    .map(Json)
    .map_err(|error| error_response(&error))
}

pub async fn analytics(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
) -> Result<Json<governance_store::MeetAnalytics>, ApiError> {
    if !user.is_admin() {
        return Err(error_response(&ConversationError::NotAllowed));
    }
    governance_store::analytics(&state.conn, user.organization_id)
        .await
        .map(Json)
        .map_err(|error| error_response(&error))
}
