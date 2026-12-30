pub mod ws;
pub mod ws_auth;
mod send_queue;
mod ws_frames;
mod ws_guard;

pub use ws::handle_slides_websocket;

use crate::access::can_join_deck_collab;
use crate::auth::SlidesUser;
use crate::storage::DriveOps;
use crate::types::SlideMessage;
use crate::SlidesState;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::broadcast;

pub type SlideChannels = Arc<tokio::sync::RwLock<HashMap<String, broadcast::Sender<SlideMessage>>>>;

static SLIDE_CHANNELS: std::sync::OnceLock<SlideChannels> = std::sync::OnceLock::new();

pub type PresenceMap = Arc<tokio::sync::RwLock<HashMap<String, Vec<UserPresence>>>>;

static PRESENCE: std::sync::OnceLock<PresenceMap> = std::sync::OnceLock::new();

/// Which socket generation owns each user's presence row in a deck room.
pub type PresenceOwners = Arc<tokio::sync::RwLock<HashMap<String, HashMap<String, u64>>>>;

static PRESENCE_OWNERS: std::sync::OnceLock<PresenceOwners> = std::sync::OnceLock::new();

pub type TypingMap = Arc<tokio::sync::RwLock<HashMap<String, Vec<TypingIndicator>>>>;

static TYPING: std::sync::OnceLock<TypingMap> = std::sync::OnceLock::new();

pub type SelectionMap = Arc<tokio::sync::RwLock<HashMap<String, Vec<SelectionInfo>>>>;

static SELECTIONS: std::sync::OnceLock<SelectionMap> = std::sync::OnceLock::new();

pub type MentionMap = Arc<tokio::sync::RwLock<HashMap<String, Vec<MentionNotification>>>>;

static MENTIONS: std::sync::OnceLock<MentionMap> = std::sync::OnceLock::new();

pub type QuestionMap = Arc<tokio::sync::RwLock<HashMap<String, Vec<Question>>>>;

static QUESTIONS: std::sync::OnceLock<QuestionMap> = std::sync::OnceLock::new();

pub type PresenterControlMap = Arc<tokio::sync::RwLock<HashMap<String, PresenterControl>>>;

static PRESENTER_CONTROL: std::sync::OnceLock<PresenterControlMap> = std::sync::OnceLock::new();

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserPresence {
    pub user_id: String,
    pub user_name: String,
    pub user_color: String,
    pub current_slide: Option<usize>,
    pub current_element: Option<String>,
    pub last_active: chrono::DateTime<Utc>,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TypingIndicator {
    pub user_id: String,
    pub user_name: String,
    pub slide_index: usize,
    pub element_id: String,
    pub started_at: chrono::DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SelectionInfo {
    pub user_id: String,
    pub user_name: String,
    pub user_color: String,
    pub slide_index: usize,
    pub element_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MentionNotification {
    pub id: String,
    pub presentation_id: String,
    pub from_user_id: String,
    pub from_user_name: String,
    pub to_user_id: String,
    pub slide_index: usize,
    pub message: String,
    pub created_at: chrono::DateTime<Utc>,
    pub read: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Question {
    pub id: String,
    pub presentation_id: String,
    pub author_id: String,
    pub author_name: String,
    pub author_color: String,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slide_index: Option<usize>,
    #[serde(default)]
    pub upvotes: usize,
    #[serde(default)]
    pub answered: bool,
    pub created_at: chrono::DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PresenterControl {
    pub presentation_id: String,
    pub presenter_id: String,
    pub presenter_name: String,
    pub co_presenters: Vec<String>,
}

pub fn get_slide_channels() -> &'static SlideChannels {
    SLIDE_CHANNELS.get_or_init(|| Arc::new(tokio::sync::RwLock::new(HashMap::new())))
}

pub fn get_presence() -> &'static PresenceMap {
    PRESENCE.get_or_init(|| Arc::new(tokio::sync::RwLock::new(HashMap::new())))
}

pub fn get_presence_owners() -> &'static PresenceOwners {
    PRESENCE_OWNERS.get_or_init(|| Arc::new(tokio::sync::RwLock::new(HashMap::new())))
}

pub fn get_typing() -> &'static TypingMap {
    TYPING.get_or_init(|| Arc::new(tokio::sync::RwLock::new(HashMap::new())))
}

pub fn get_selections() -> &'static SelectionMap {
    SELECTIONS.get_or_init(|| Arc::new(tokio::sync::RwLock::new(HashMap::new())))
}

pub fn get_mentions() -> &'static MentionMap {
    MENTIONS.get_or_init(|| Arc::new(tokio::sync::RwLock::new(HashMap::new())))
}

pub fn get_questions() -> &'static QuestionMap {
    QUESTIONS.get_or_init(|| Arc::new(tokio::sync::RwLock::new(HashMap::new())))
}

pub fn get_presenter_control() -> &'static PresenterControlMap {
    PRESENTER_CONTROL.get_or_init(|| Arc::new(tokio::sync::RwLock::new(HashMap::new())))
}

fn forbidden_presence() -> Response {
    (
        StatusCode::FORBIDDEN,
        Json(serde_json::json!({
            "error": "deck_access_denied",
            "code": "slides_collab_forbidden",
        })),
    )
        .into_response()
}

pub async fn handle_get_collaborators<D: DriveOps + Send + Sync + 'static>(
    State(state): State<Arc<SlidesState<D>>>,
    user: SlidesUser,
    Path(presentation_id): Path<String>,
) -> Response {
    if !can_join_deck_collab(state.as_ref(), &presentation_id, &user).await {
        return forbidden_presence();
    }
    let presence = get_presence().read().await;
    // No presence recorded for a deck is the normal, empty case.
    let users: Vec<&UserPresence> = match presence.get(&presentation_id) {
        Some(v) => v.iter().collect(),
        None => Vec::new(),
    };

    Json(serde_json::json!({
        "count": users.len(),
        "users": users
    }))
    .into_response()
}

pub async fn handle_get_presence<D: DriveOps + Send + Sync + 'static>(
    State(state): State<Arc<SlidesState<D>>>,
    user: SlidesUser,
    Path(presentation_id): Path<String>,
) -> Response {
    if !can_join_deck_collab(state.as_ref(), &presentation_id, &user).await {
        return forbidden_presence();
    }
    let presence = get_presence().read().await;
    let users = match presence.get(&presentation_id) {
        Some(users) => users.clone(),
        None => Vec::new(),
    };
    Json(serde_json::json!({ "users": users })).into_response()
}

pub async fn handle_get_typing<D: DriveOps + Send + Sync + 'static>(
    State(state): State<Arc<SlidesState<D>>>,
    user: SlidesUser,
    Path(presentation_id): Path<String>,
) -> Response {
    if !can_join_deck_collab(state.as_ref(), &presentation_id, &user).await {
        return forbidden_presence();
    }
    let now = Utc::now();
    let active: Vec<TypingIndicator> = {
        let mut typing = get_typing().write().await;
        let active = match typing.get_mut(&presentation_id) {
            Some(indicators) => {
                indicators.retain(|t| (now - t.started_at).num_seconds() < 5);
                indicators.clone()
            }
            None => Vec::new(),
        };
        if active.is_empty() {
            typing.remove(&presentation_id);
        }
        active
    };

    Json(serde_json::json!({ "typing": active })).into_response()
}

pub async fn handle_get_selections<D: DriveOps + Send + Sync + 'static>(
    State(state): State<Arc<SlidesState<D>>>,
    user: SlidesUser,
    Path(presentation_id): Path<String>,
) -> Response {
    if !can_join_deck_collab(state.as_ref(), &presentation_id, &user).await {
        return forbidden_presence();
    }
    let selections = get_selections().read().await;
    let sels = match selections.get(&presentation_id) {
        Some(sels) => sels.clone(),
        None => Vec::new(),
    };
    Json(serde_json::json!({ "selections": sels })).into_response()
}

pub async fn handle_get_mentions(
    user: SlidesUser,
    Path(user_id): Path<String>,
) -> Response {
    if user.owner_id() != user_id {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({
                "error": "mentions_forbidden",
                "code": "slides_mentions_forbidden",
            })),
        )
            .into_response();
    }
    let mentions = get_mentions().read().await;
    let user_mentions = match mentions.get(&user_id) {
        Some(mentions) => mentions.clone(),
        None => Vec::new(),
    };
    Json(serde_json::json!({ "mentions": user_mentions })).into_response()
}

pub async fn handle_get_questions(Path(presentation_id): Path<String>) -> impl IntoResponse {
    let questions = get_questions().read().await;
    let list = match questions.get(&presentation_id) {
        Some(list) => list.clone(),
        None => Vec::new(),
    };
    Json(serde_json::json!({ "questions": list }))
}

pub async fn handle_get_presenter_control(
    Path(presentation_id): Path<String>,
) -> impl IntoResponse {
    let controls = get_presenter_control().read().await;
    let control = controls.get(&presentation_id).cloned();
    Json(serde_json::json!({ "presenter": control }))
}

pub async fn broadcast_slide_change(
    presentation_id: &str,
    user_id: &str,
    user_name: &str,
    msg_type: &str,
    slide_index: Option<usize>,
    element_id: Option<&str>,
    data: Option<serde_json::Value>,
) {
    let channels = get_slide_channels().read().await;
    if let Some(tx) = channels.get(presentation_id) {
        let msg = SlideMessage {
            msg_type: msg_type.to_string(),
            presentation_id: presentation_id.to_string(),
            user_id: user_id.to_string(),
            user_name: user_name.to_string(),
            user_color: get_random_color(),
            slide_index,
            element_id: element_id.map(|s| s.to_string()),
            data,
            content: None,
            timestamp: Utc::now(),
        };
        if let Err(e) = tx.send(msg) {
            log::warn!("Slides collaboration: failed to broadcast slide event: {e}");
        }
    }
}

pub async fn mark_mention_read(user_id: &str, mention_id: &str) {
    let mut mentions = get_mentions().write().await;
    if let Some(user_mentions) = mentions.get_mut(user_id) {
        for mention in user_mentions.iter_mut() {
            if mention.id == mention_id {
                mention.read = true;
            }
        }
    }
}

pub async fn clear_user_mentions(user_id: &str) {
    let mut mentions = get_mentions().write().await;
    mentions.remove(user_id);
}

fn get_random_color() -> String {
    use rand::Rng;
    let colors = [
        "#FF6B6B", "#4ECDC4", "#45B7D1", "#96CEB4", "#FFEAA7", "#DDA0DD", "#98D8C8", "#F7DC6F",
        "#BB8FCE", "#85C1E9", "#F1948A", "#82E0AA", "#F8C471", "#AED6F1", "#D7BDE2",
    ];
    let idx = rand::rng().random_range(0..colors.len());
    colors[idx].to_string()
}
