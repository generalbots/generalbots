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
use std::collections::HashMap;
use serde_json::Value;
use std::sync::Arc;

use botcore::urls::ApiUrls;
use botcore::shared::state::AppState;

pub mod transcription;
pub mod stt;
pub mod minutes;
pub mod conversations;
pub mod conversation_types;
pub mod conversation_store;
pub mod conversation_messages;
pub mod conversation_calls;
pub mod dashboard;
pub mod recording;
pub(crate) mod recording_access;
pub mod recording_file_routes;
pub mod recording_routes;
pub mod recording_transcript_routes;
pub mod room_persistence;
pub mod join_membership;
pub mod service;
pub mod signaling;
pub mod token;
pub mod turn;
pub mod turn_config;
pub mod ui;
pub mod webinar;
pub mod webinar_api;
pub mod webinar_types;
pub mod whiteboard;
pub mod whiteboard_export;
pub mod trunks;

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

#[derive(Debug, Deserialize)]
pub struct SendInvitesRequest {
    pub room_id: String,
    pub emails: Vec<String>,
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
mod voice_start;
mod handle_meet_join_htmx;
mod handle_mute_all;

pub use configure::*;
pub use voice_start::*;
pub use handle_meet_join_htmx::*;
pub use handle_mute_all::*;
