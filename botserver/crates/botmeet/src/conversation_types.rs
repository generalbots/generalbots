//! Request/response types shared by the meet conversation handlers and the
//! DB-backed conversation store modules.

use chrono::Utc;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Deserialize)]
pub struct CreateConversationRequest {
    pub name: String,
    pub description: Option<String>,
    pub conversation_type: Option<String>,
    #[serde(default)]
    pub participants: Vec<Uuid>,
    pub is_private: Option<bool>,
    // #3147 — room model. Every field is optional so the old create payload
    // keeps working; the store derives sensible defaults when absent.
    pub slug: Option<String>,
    pub icon: Option<String>,
    pub color: Option<String>,
    pub visibility: Option<String>,
    pub join_policy: Option<String>,
    pub default_channel: Option<String>,
    /// Directory groups expanded into members at creation time.
    #[serde(default)]
    pub group_ids: Vec<Uuid>,
}

#[derive(Debug, Deserialize)]
pub struct JoinConversationRequest {
    pub user_id: Uuid,
    pub display_name: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct LeaveConversationRequest {
    pub user_id: Uuid,
}

#[derive(Debug, Deserialize)]
pub struct SendMessageRequest {
    pub content: String,
    /// Channel inside the room (#3148). Absent means the room's `general`.
    pub channel_id: Option<Uuid>,
    pub message_type: Option<String>,
    /// The message this one answers (threads, #3149).
    pub reply_to: Option<Uuid>,
    /// Explicit thread root; the server derives it from `reply_to` when absent.
    pub thread_root_id: Option<Uuid>,
    pub attachments: Option<Vec<String>>,
    pub metadata: Option<serde_json::Value>,
    /// Idempotency key: a retried send returns the message that already exists.
    pub client_message_id: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct AttachFilesRequest {
    pub attachments: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct FollowThreadRequest {
    pub muted: bool,
}

#[derive(Debug, Deserialize)]
pub struct PostingPolicyRequest {
    pub posting_policy: String,
}

#[derive(Debug, Serialize)]
pub struct PostingPolicyResponse {
    pub conversation_id: Uuid,
    pub posting_policy: String,
}

#[derive(Debug, Deserialize)]
pub struct MarkReadRequest {
    /// Defaults to now when omitted.
    pub last_read_at: Option<String>,
}

/// One presence heartbeat (#3150). `state` defaults to `online` and `visible`
/// to `true`; an unknown state is refused with `invalid_presence_state`.
#[derive(Debug, Deserialize)]
pub struct PresenceHeartbeatRequest {
    pub state: Option<String>,
    pub visible: Option<bool>,
}

#[derive(Debug, Serialize)]
pub struct PresenceResponse {
    pub user_id: Uuid,
    /// `online`, `away`, `busy`, `in-call` or `offline`.
    pub state: String,
    pub last_seen_at: Option<chrono::DateTime<Utc>>,
    pub visible: bool,
}

/// What the caller has read in one room, and what is still waiting.
#[derive(Debug, Serialize)]
pub struct ReadStateResponse {
    pub conversation_id: Uuid,
    /// `None` until the caller first opens the room.
    pub last_read_at: Option<chrono::DateTime<Utc>>,
    pub unread_count: u32,
    pub mention_count: u32,
    /// First message the caller has not read, for "jump to first unread".
    pub first_unread_message_id: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
pub struct NotificationPreferenceRequest {
    /// `all`, `mentions` or `muted`.
    pub mode: String,
}

#[derive(Debug, Serialize)]
pub struct NotificationPreferenceResponse {
    pub conversation_id: Uuid,
    pub mode: String,
}

#[derive(Debug, Deserialize)]
pub struct EditMessageRequest {
    pub content: String,
}

#[derive(Debug, Deserialize)]
pub struct ReactToMessageRequest {
    pub reaction: String,
}

#[derive(Debug, Deserialize)]
pub struct SearchMessagesQuery {
    #[serde(alias = "q")]
    pub query: String,
    pub from_date: Option<String>,
    pub to_date: Option<String>,
    pub user_id: Option<Uuid>,
    pub has_attachment: Option<bool>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
    /// Channel scope; absent keeps the legacy whole-room search.
    pub channel_id: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
pub struct ScreenShareRequest {
    pub quality: Option<String>,
    pub audio_included: Option<bool>,
}

#[derive(Debug, Serialize)]
pub struct ConversationResponse {
    pub id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub conversation_type: String,
    pub is_private: bool,
    pub participant_count: u32,
    pub unread_count: u32,
    /// Unread mention notifications in this room (the `@` badge).
    pub mention_count: u32,
    pub created_by: Uuid,
    pub created_at: chrono::DateTime<Utc>,
    pub updated_at: chrono::DateTime<Utc>,
    pub last_message: Option<MessageSummary>,
    // #3147 — persistent room fields. `slug` travels with every room so the
    // UI can link to a room without exposing the tenant-scoped id.
    pub slug: Option<String>,
    pub icon: Option<String>,
    pub color: Option<String>,
    pub visibility: String,
    pub join_policy: String,
    pub default_channel: String,
    pub owner_id: Option<Uuid>,
    pub archived_at: Option<chrono::DateTime<Utc>>,
    pub post_policy: String,
    pub invite_policy: String,
    pub channel_policy: String,
    pub retention_days: Option<i32>,
    pub notification_default: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct MessageSummary {
    pub id: Uuid,
    pub sender_id: Uuid,
    pub content: String,
    pub timestamp: chrono::DateTime<Utc>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct MessageResponse {
    pub id: Uuid,
    pub conversation_id: Uuid,
    /// Channel inside the room (#3148).
    pub channel_id: Option<Uuid>,
    pub sender_id: Uuid,
    pub sender_name: String,
    /// `user`, `bot` or `app`; bots get a visible badge (#3152).
    pub sender_kind: String,
    pub sender_badge: Option<String>,
    pub content: String,
    pub message_type: String,
    pub reply_to: Option<Uuid>,
    /// Thread this message belongs to; `None` on a root.
    pub thread_root_id: Option<Uuid>,
    pub attachments: Vec<String>,
    /// Mentions resolved against room membership at send time.
    pub mentions: Vec<MentionResponse>,
    pub reactions: Vec<ReactionResponse>,
    pub reaction_summary: Vec<ReactionSummary>,
    /// Replies directly under this root (0 on a reply).
    pub reply_count: u32,
    pub is_pinned: bool,
    pub is_edited: bool,
    /// Tombstone: the row survives so replies keep their parent.
    pub is_deleted: bool,
    pub created_at: chrono::DateTime<Utc>,
    pub updated_at: chrono::DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReactionResponse {
    pub user_id: Uuid,
    pub reaction: String,
    pub timestamp: chrono::DateTime<Utc>,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct ReactionSummary {
    pub reaction: String,
    pub count: u32,
    pub user_ids: Vec<Uuid>,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct MentionResponse {
    /// `user`, `group` or `channel`.
    pub kind: String,
    /// Text written by the author, without the `@`.
    pub label: String,
    pub user_ids: Vec<Uuid>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ThreadSummary {
    pub root_id: Uuid,
    pub reply_count: u32,
    pub last_reply_at: Option<chrono::DateTime<Utc>>,
    pub replier_ids: Vec<Uuid>,
    /// The caller muted this thread; replies do not raise attention.
    pub muted: bool,
    /// Replies written by other people after the caller's read marker.
    pub unread_count: u32,
}

#[derive(Debug, Serialize)]
pub struct DeleteMessageResponse {
    pub success: bool,
    pub message_key: String,
    /// Files kept in Drive after the tombstone (reported, never orphaned
    /// silently).
    pub retained_attachments: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct ParticipantResponse {
    pub user_id: Uuid,
    pub username: String,
    pub display_name: Option<String>,
    pub role: String,
    pub status: String,
    pub joined_at: chrono::DateTime<Utc>,
    pub is_typing: bool,
}

#[derive(Debug, Serialize)]
pub struct ScreenShareResponse {
    pub id: Uuid,
    pub user_id: Uuid,
    pub conversation_id: Uuid,
    pub status: String,
    pub quality: String,
    pub audio_included: bool,
    pub started_at: chrono::DateTime<Utc>,
}

#[derive(Debug, Serialize)]
pub struct WhiteboardResponse {
    pub id: Uuid,
    pub conversation_id: Uuid,
    pub name: String,
    pub created_by: Uuid,
    pub collaborators: Vec<Uuid>,
    pub content_url: String,
    pub created_at: chrono::DateTime<Utc>,
    pub updated_at: chrono::DateTime<Utc>,
}

#[derive(Debug, Serialize)]
pub struct SuccessResponse {
    pub success: bool,
    pub message: Option<String>,
}
