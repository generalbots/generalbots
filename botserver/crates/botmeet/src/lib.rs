use axum::{
    extract::{Form, Path, State},
    http::StatusCode,
    response::{Html, IntoResponse, Json},
    routing::{get, post},
    Router,
};
use futures::{SinkExt, StreamExt};
use log::{error, info};
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;

use botcore::shared::state::AppState;
use botcore::urls::ApiUrls;

pub mod call_room;
pub mod channel_handlers;
pub mod channel_store;
pub mod conversation_access;
pub mod conversation_attachments;
pub mod conversation_attention_handlers;
pub mod conversation_calls;
pub mod conversation_errors;
pub mod conversation_mentions;
pub mod conversation_moderation;
pub mod conversation_message_files;
pub mod conversation_message_handlers;
pub mod conversation_message_reactions;
pub mod conversation_message_reads;
pub mod conversation_messages;
pub mod conversation_notification_plan;
pub mod conversation_notifications;
pub mod conversation_presence;
pub mod conversation_reads;
pub mod conversation_search;
pub mod conversation_store;
pub mod conversation_threads;
pub mod conversation_types;
pub mod conversation_unread;
pub mod conversations;
pub mod dashboard;
pub mod governance_handlers;
pub mod governance_store;
pub mod invite_flow;
pub mod join_membership;
pub mod minutes;
pub mod polls;
pub mod recording;
pub(crate) mod recording_access;
pub mod recording_file_routes;
pub mod recording_routes;
pub mod recording_transcript_routes;
pub mod room_chat;
pub mod room_handlers;
pub mod room_persistence;
pub mod room_store;
pub mod service;
pub mod signaling;
pub mod stt;
pub mod token;
pub mod transcription;
pub mod trunks;
pub mod turn;
pub mod turn_config;
pub mod ui;
pub mod webinar;
pub mod webinar_api;
pub mod webinar_types;
pub mod whiteboard;
pub mod whiteboard_export;

use room_persistence::ScheduleMeetingRequest;
use signaling::SignalingRooms;

#[derive(Debug, Deserialize)]
pub struct CreateMeetingRequest {
    pub name: String,
    pub created_by: String,
    pub settings: Option<service::MeetingSettings>,
}

#[derive(Debug, Deserialize)]
pub struct JoinRoomRequest {
    pub participant_name: String,
    pub participant_id: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct LeaveRoomRequest {
    pub participant_id: String,
}

/// `#2736`: the room is client-supplied but checked against the caller's
/// membership; the user is never taken from the request body.
#[derive(Debug, Deserialize)]
pub struct GetTokenRequest {
    pub room_id: String,
}

#[derive(Debug, Deserialize)]
pub struct TurnCredentialsQuery {
    pub room_id: Option<String>,
}

/// `#3351` — the dialog creates a link, so the request only carries the room
/// and the invite policy. Unknown fields (the old `emails`) are ignored.
#[derive(Debug, Deserialize)]
pub struct SendInvitesRequest {
    pub room_id: String,
    #[serde(default)]
    pub role: Option<String>,
    #[serde(default)]
    pub expires_in_seconds: Option<i64>,
    #[serde(default)]
    pub max_uses: Option<i32>,
}

#[derive(Debug, Deserialize)]
pub struct MeetJoinHtmxRequest {
    pub user_name: Option<String>,
    pub meeting_code: Option<String>,
    pub room_id: Option<String>,
    pub join_video: Option<String>,
    pub join_audio: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct MuteAllRequest {
    pub room_id: Option<String>,
}

mod configure;
mod handle_meet_join_htmx;
mod handle_mute_all;
mod voice_start;

pub use configure::*;
pub use handle_meet_join_htmx::*;
pub use handle_mute_all::*;
pub use voice_start::*;

#[cfg(test)]
#[path = "secret_resolution_tests.rs"]
mod secret_resolution_tests;
