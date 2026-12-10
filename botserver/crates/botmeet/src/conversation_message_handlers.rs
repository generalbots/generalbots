//! HTTP handlers for meet messages, threads, reactions and search (#3149).
//!
//! Every handler resolves the caller's identity, proves room membership and
//! tenant scope, and then calls the store. Failures are typed: an empty body,
//! an unknown room, a non-member, an unknown parent message and an invalid
//! attachment each answer with their own status and code.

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

use crate::conversation_access::{require_member, scope_for, MemberRole, RoomAction, RoomMembership};
use crate::conversation_attachments::retained_attachments;
use crate::conversation_errors::{error_response, ConversationError};
use crate::conversation_message_files;
use crate::conversation_message_reactions;
use crate::conversation_message_reads;
use crate::conversation_messages;
use crate::conversation_reads;
use crate::conversation_search::SearchFilters;
use crate::conversation_threads;
use crate::conversation_types::{
    AttachFilesRequest, DeleteMessageResponse, EditMessageRequest, FollowThreadRequest,
    MarkReadRequest, MessageResponse, ReactToMessageRequest, ReactionSummary, SearchMessagesQuery,
    PostingPolicyRequest, PostingPolicyResponse, SendMessageRequest, SuccessResponse, ThreadSummary,
};

#[derive(Debug, Deserialize)]
pub struct MessageListQuery {
    /// Present for the thread panel; absent for the channel view.
    pub thread_root_id: Option<Uuid>,
    /// Channel inside the room; absent means the default `general` channel.
    pub channel_id: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
pub struct RoomDiscoveryQuery {
    pub q: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ModerationDeleteRequest {
    pub reason: String,
}

type ApiError = (StatusCode, Json<serde_json::Value>);

async fn membership(
    state: &Arc<AppState>,
    user: &AuthenticatedUser,
    conversation_id: Uuid,
) -> Result<RoomMembership, ApiError> {
    let scope = scope_for(&state.conn, user).await;
    require_member(&state.conn, conversation_id, scope)
        .await
        .map_err(|error| error_response(&error))
}

/// Resolve a channel and prove the caller may read it. `manage` is only set by
/// the channel administration routes, never by message reads.
async fn channel_access(
    state: &Arc<AppState>,
    user: &AuthenticatedUser,
    membership: &RoomMembership,
    requested: Option<Uuid>,
    manage: bool,
) -> Result<crate::channel_store::ChannelAccess, ApiError> {
    crate::channel_store::resolve(
        &state.conn,
        membership.conversation_id,
        requested,
        membership.user_id,
        membership.role,
        manage,
    )
    .await
    .map_err(|error| error_response(&error))
}

async fn message_channel_access(
    state: &Arc<AppState>,
    user: &AuthenticatedUser,
    membership: &RoomMembership,
    message_id: Uuid,
) -> Result<crate::channel_store::ChannelAccess, ApiError> {
    let channel = crate::channel_store::channel_of_message(
        &state.conn,
        membership.conversation_id,
        message_id,
    )
    .await
    .map_err(|error| error_response(&error))?;
    channel_access(state, user, membership, channel, false).await
}

fn contains_link(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("http://") || lower.contains("https://") || lower.contains("www.")
}

fn sender_name(user: &AuthenticatedUser, membership: &RoomMembership) -> String {
    if let Some(name) = membership.display_name.as_deref() {
        if !name.trim().is_empty() {
            return name.trim().to_string();
        }
    }
    if !user.username.trim().is_empty() && user.username != "anonymous" {
        return user.username.clone();
    }
    user.user_id.to_string()
}

pub async fn list_conversations(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
) -> Result<Json<Vec<crate::conversation_types::ConversationResponse>>, ApiError> {
    let scope = scope_for(&state.conn, &user).await;
    match crate::conversation_store::list_conversations_for_user(
        &state.conn,
        scope.user_id,
        scope.org_id,
        scope.branch_id,
    )
    .await
    {
        Ok(rooms) => Ok(Json(rooms)),
        Err(error) => {
            log::error!("meet conversations list failed: {error}");
            Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error_code": "internal_error" })),
            ))
        }
    }
}

pub async fn discover_rooms(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Query(query): Query<RoomDiscoveryQuery>,
) -> Result<Json<Vec<crate::conversation_types::ConversationResponse>>, ApiError> {
    let scope = scope_for(&state.conn, &user).await;
    let Some(org_id) = scope.org_id else {
        return Ok(Json(Vec::new()));
    };
    crate::conversation_store::discover_public_rooms(
        &state.conn,
        org_id,
        scope.branch_id,
        query.q.as_deref().unwrap_or(""),
    )
    .await
    .map(Json)
    .map_err(|error| {
        log::error!("meet room discovery failed: {error}");
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error_code": "internal_error" })),
        )
    })
}

pub async fn get_messages(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(conversation_id): Path<Uuid>,
    Query(query): Query<MessageListQuery>,
) -> Result<Json<Vec<MessageResponse>>, ApiError> {
    let member = membership(&state, &user, conversation_id).await?;
    let channel = channel_access(&state, &user, &member, query.channel_id, false).await?;
    let result = match query.thread_root_id {
        Some(root_id) => {
            conversation_message_reads::list_thread_messages(&state.conn, conversation_id, root_id)
                .await
        }
        None => {
            conversation_message_reads::list_channel_messages(
                &state.conn,
                conversation_id,
                Some(channel.id),
            )
            .await
        }
    };
    result.map(Json).map_err(|error| error_response(&error))
}

pub async fn send_message(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(conversation_id): Path<Uuid>,
    Json(req): Json<SendMessageRequest>,
) -> Result<Json<MessageResponse>, ApiError> {
    let member = membership(&state, &user, conversation_id).await?;
    if !member.allows(RoomAction::Post) {
        return Err(error_response(&ConversationError::NotAllowed));
    }
    let channel = channel_access(&state, &user, &member, req.channel_id, false).await?;
    if !channel.can_post(member.role) {
        return Err(error_response(&ConversationError::NotAllowed));
    }
    // #3152 — moderation and abuse controls before touching storage.
    if member.suspended_until.map(|at| at > chrono::Utc::now()).unwrap_or(false)
        || member.muted_until.map(|at| at > chrono::Utc::now()).unwrap_or(false)
    {
        return Err(error_response(&ConversationError::NotAllowed));
    }
    if !crate::governance_store::post_allowed(conversation_id, member.user_id) {
        return Err(error_response(&ConversationError::SlowMode));
    }
    let attachments = req.attachments.as_deref().unwrap_or(&[]);
    if !attachments.is_empty() {
        if !member.can_attach || member.block_attachments {
            return Err(error_response(&ConversationError::InvalidAttachment(
                "blocked",
            )));
        }
        if !crate::governance_store::upload_allowed(conversation_id, member.user_id) {
            return Err(error_response(&ConversationError::SlowMode));
        }
    }
    if (member.block_links || !member.can_link) && contains_link(&req.content) {
        return Err(error_response(&ConversationError::InvalidAttachment(
            "links_blocked",
        )));
    }
    if member.slow_mode_seconds > 0 {
        let since = crate::governance_store::seconds_since_last_post(
            &state.conn,
            conversation_id,
            member.user_id,
        )
        .await
        .map_err(|error| error_response(&error))?;
        if since < i64::from(member.slow_mode_seconds) {
            return Err(error_response(&ConversationError::SlowMode));
        }
    }
    let name = sender_name(&user, &member);
    conversation_messages::send_message(
        &state.conn,
        conversation_id,
        channel.id,
        &req,
        member.user_id,
        &name,
        &member.member_kind,
        member.badge.as_deref(),
        member.role,
    )
    .await
    .map(Json)
    .map_err(|error| error_response(&error))
}

pub async fn get_posting_policy(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(conversation_id): Path<Uuid>,
) -> Result<Json<PostingPolicyResponse>, ApiError> {
    membership(&state, &user, conversation_id).await?;
    crate::conversation_store::get_posting_policy(&state.conn, conversation_id)
        .await
        .map(Json)
        .map_err(|error| error_response(&error))
}

pub async fn set_posting_policy(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(conversation_id): Path<Uuid>,
    Json(request): Json<PostingPolicyRequest>,
) -> Result<Json<PostingPolicyResponse>, ApiError> {
    let member = membership(&state, &user, conversation_id).await?;
    if !member.role.can_moderate() {
        return Err(error_response(&crate::conversation_errors::ConversationError::NotModerator));
    }
    crate::conversation_store::set_posting_policy(
        &state.conn,
        conversation_id,
        &request.posting_policy,
    )
    .await
    .map(Json)
    .map_err(|error| error_response(&error))
}

pub async fn edit_message(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path((conversation_id, message_id)): Path<(Uuid, Uuid)>,
    Json(req): Json<EditMessageRequest>,
) -> Result<Json<MessageResponse>, ApiError> {
    let member = membership(&state, &user, conversation_id).await?;
    let _channel = message_channel_access(&state, &user, &member, message_id).await?;
    conversation_messages::edit_message(
        &state.conn,
        conversation_id,
        message_id,
        &req,
        member.user_id,
        member.role,
    )
    .await
    .map(Json)
    .map_err(|error| error_response(&error))
}

#[derive(Debug, Deserialize, Default)]
pub struct DeleteMessageRequest {
    pub reason: Option<String>,
}

pub async fn delete_message(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path((conversation_id, message_id)): Path<(Uuid, Uuid)>,
    body: Option<Json<DeleteMessageRequest>>,
) -> Result<Json<DeleteMessageResponse>, ApiError> {
    let member = membership(&state, &user, conversation_id).await?;
    let _channel = message_channel_access(&state, &user, &member, message_id).await?;
    conversation_messages::delete_message(
        &state.conn,
        conversation_id,
        message_id,
        member.user_id,
        member.role,
        body.as_ref().and_then(|Json(req)| req.reason.as_deref()),
    )
    .await
    .map(Json)
    .map_err(|error| error_response(&error))
}

pub async fn moderate_delete_message(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path((conversation_id, message_id)): Path<(Uuid, Uuid)>,
    Json(req): Json<ModerationDeleteRequest>,
) -> Result<Json<DeleteMessageResponse>, ApiError> {
    let member = membership(&state, &user, conversation_id).await?;
    if !member.role.can_moderate() {
        return Err(error_response(
            &crate::conversation_errors::ConversationError::NotModerator,
        ));
    }
    crate::conversation_moderation::delete_message(
        &state.conn,
        conversation_id,
        message_id,
        member.user_id,
        member.role,
        &req.reason,
    )
    .await
    .map(Json)
    .map_err(|error| error_response(&error))
}

pub async fn react_to_message(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path((conversation_id, message_id)): Path<(Uuid, Uuid)>,
    Json(req): Json<ReactToMessageRequest>,
) -> Result<Json<Vec<ReactionSummary>>, ApiError> {
    let member = membership(&state, &user, conversation_id).await?;
    let _channel = message_channel_access(&state, &user, &member, message_id).await?;
    conversation_message_reactions::toggle_reaction(
        &state.conn,
        conversation_id,
        message_id,
        member.user_id,
        &req.reaction,
    )
    .await
    .map(Json)
    .map_err(|error| error_response(&error))
}

pub async fn pin_message(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path((conversation_id, message_id)): Path<(Uuid, Uuid)>,
) -> Result<Json<SuccessResponse>, ApiError> {
    let member = membership(&state, &user, conversation_id).await?;
    if !member.allows(RoomAction::Moderate) {
        return Err(error_response(&ConversationError::NotAllowed));
    }
    let _channel = message_channel_access(&state, &user, &member, message_id).await?;
    conversation_message_files::pin_message(&state.conn, conversation_id, message_id)
        .await
        .map(|_| {
            Json(SuccessResponse {
                success: true,
                message: None,
            })
        })
        .map_err(|error| error_response(&error))
}

pub async fn attach_files(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path((conversation_id, message_id)): Path<(Uuid, Uuid)>,
    Json(req): Json<AttachFilesRequest>,
) -> Result<Json<MessageResponse>, ApiError> {
    let member = membership(&state, &user, conversation_id).await?;
    let _channel = message_channel_access(&state, &user, &member, message_id).await?;
    if !crate::governance_store::upload_allowed(conversation_id, member.user_id) {
        return Err(error_response(&ConversationError::SlowMode));
    }
    conversation_message_files::append_attachments(
        &state.conn,
        conversation_id,
        message_id,
        &req.attachments,
        member.user_id,
    )
    .await
    .map(Json)
    .map_err(|error| error_response(&error))
}

pub async fn search_messages(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(conversation_id): Path<Uuid>,
    Query(params): Query<SearchMessagesQuery>,
) -> Result<Json<Vec<MessageResponse>>, ApiError> {
    let member = membership(&state, &user, conversation_id).await?;
    let channel = channel_access(&state, &user, &member, params.channel_id, false).await?;
    let from = conversation_reads::parse_optional_at(params.from_date.as_deref())
        .map_err(|error| error_response(&error))?;
    let to = conversation_reads::parse_optional_at(params.to_date.as_deref())
        .map_err(|error| error_response(&error))?;
    let filters = SearchFilters::new(
        &params.query,
        params.user_id,
        from,
        to,
        params.has_attachment,
        params.limit,
        params.offset,
    )
    .map_err(|error| error_response(&error))?;
    conversation_message_reads::search_messages(&state.conn, conversation_id, &filters, Some(channel.id))
        .await
        .map(Json)
        .map_err(|error| error_response(&error))
}

pub async fn list_threads(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(conversation_id): Path<Uuid>,
) -> Result<Json<Vec<ThreadSummary>>, ApiError> {
    let member = membership(&state, &user, conversation_id).await?;
    conversation_threads::list_thread_summaries(&state.conn, conversation_id, member.user_id)
        .await
        .map(Json)
        .map_err(|error| error_response(&error))
}

pub async fn follow_thread(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path((conversation_id, thread_root_id)): Path<(Uuid, Uuid)>,
    Json(req): Json<FollowThreadRequest>,
) -> Result<Json<SuccessResponse>, ApiError> {
    let member = membership(&state, &user, conversation_id).await?;
    conversation_reads::set_thread_follow(
        &state.conn,
        conversation_id,
        thread_root_id,
        member.user_id,
        req.muted,
    )
    .await
    .map(|_| {
        Json(SuccessResponse {
            success: true,
            message: None,
        })
    })
    .map_err(|error| error_response(&error))
}

pub async fn mark_read(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(conversation_id): Path<Uuid>,
    body: Option<Json<MarkReadRequest>>,
) -> Result<Json<crate::conversation_types::ReadStateResponse>, ApiError> {
    let member = membership(&state, &user, conversation_id).await?;
    let requested_at = body
        .as_ref()
        .and_then(|Json(req)| req.last_read_at.as_deref());
    let at = conversation_reads::parse_optional_at(requested_at)
        .map_err(|error| error_response(&error))?;
    conversation_reads::mark_read(&state.conn, conversation_id, member.user_id, at)
        .await
        .map_err(|error| error_response(&error))?;
    // Answer with the authoritative state so two devices converge on the same
    // numbers instead of each guessing from its own request.
    conversation_reads::read_state(&state.conn, conversation_id, member.user_id)
        .await
        .map(Json)
        .map_err(|error| error_response(&error))
}

/// Deleted messages keep their files; the report is part of the tombstone.
pub fn retained_for(message: &MessageResponse) -> Vec<String> {
    retained_attachments(&message.attachments)
}
/// The role a caller has in this room, exposed for the UI's mention rules.
pub fn role_label(role: MemberRole) -> &'static str {
    match role {
        MemberRole::Owner => "owner",
        MemberRole::Moderator => "moderator",
        MemberRole::Member => "member",
        MemberRole::Guest => "guest",
    }
}

/// The caller's mention notifications. A non-member is never a recipient, so
/// the list is already visibility-scoped by construction.
pub async fn list_mentions(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Query(params): Query<MentionQuery>,
) -> Result<Json<Vec<crate::conversation_notifications::NotificationItem>>, ApiError> {
    crate::conversation_notifications::list_notifications(
        &state.conn,
        user.user_id,
        params.unread.unwrap_or(false),
        None,
    )
    .await
    .map(Json)
    .map_err(|error| error_response(&error))
}

#[derive(Debug, Deserialize)]
pub struct MentionQuery {
    pub unread: Option<bool>,
}

pub async fn read_mention(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(notification_id): Path<Uuid>,
) -> Result<Json<SuccessResponse>, ApiError> {
    crate::conversation_notifications::mark_notification_read(
        &state.conn,
        notification_id,
        user.user_id,
    )
    .await
    .map(|_| {
        Json(SuccessResponse {
            success: true,
            message: None,
        })
    })
    .map_err(|error| error_response(&error))
}

#[cfg(test)]
mod tests {
    use super::retained_for;
    use crate::conversation_types::MessageResponse;
    use chrono::Utc;
    use uuid::Uuid;

    #[test]
    fn tombstone_report_lists_the_files_that_remain() {
        let message = MessageResponse {
            channel_id: None,
            sender_kind: "user".to_string(),
            sender_badge: None,
            id: Uuid::new_v4(),
            conversation_id: Uuid::new_v4(),
            sender_id: Uuid::new_v4(),
            sender_name: "ana".to_string(),
            content: String::new(),
            message_type: "text".to_string(),
            reply_to: None,
            thread_root_id: None,
            attachments: vec!["bucket/report.pdf".to_string()],
            mentions: Vec::new(),
            reactions: Vec::new(),
            reaction_summary: Vec::new(),
            reply_count: 0,
            is_pinned: false,
            is_edited: false,
            is_deleted: true,
            created_at: Utc::now(),
            updated_at: Utc::now(),
        };
        assert_eq!(retained_for(&message), vec!["bucket/report.pdf"]);
    }
}
