mod anchors;
mod audience;
mod control;
mod control_dispatch;
mod merge;
mod offline;
mod offline_dispatch;
mod register;
mod send_queue;
mod socket_edit;
mod socket_frames;
mod undo;
mod version;
mod websocket;

#[cfg(test)]
#[path = "office_roundtrip_support.rs"]
mod office_roundtrip_support;
#[cfg(test)]
#[path = "office_roundtrip_tests.rs"]
mod office_roundtrip_tests;
#[cfg(test)]
#[path = "office_isolation_tests.rs"]
mod office_isolation_tests;
#[cfg(test)]
#[path = "presence_tests.rs"]
mod presence_tests;
#[cfg(test)]
#[path = "validation_write_tests.rs"]
mod validation_write_tests;

// Co-editing correctness primitives (#2447). Re-exported so callers can adopt
// them incrementally without changing the transport path in this slice.
#[cfg(test)]
pub(crate) async fn undo_sheet_for_test(
    state: &std::sync::Arc<SheetState>,
    sheet_id: &str,
    actor: &str,
) -> Vec<CollabMessage> {
    let requester = control_dispatch::Requester {
        id: actor,
        name: "Test",
        color: "#000000",
    };
    control_dispatch::handle(
        state,
        sheet_id,
        requester,
        control::SheetCollabFrame::Undo { target: None },
    )
    .await
    .broadcasts
}
pub use anchors::{AnchorId, AnchorRegistry, AnchorStatus, Axis, GridPoint, StructuralOp};
pub use audience::{
    for_classification, scrub_presence, scrub_selections, sheet_audience, AudiencePolicy,
    PresenceAudience,
};
pub use control::{
    is_control_type, parse_frame, validate, ControlError, SheetCollabFrame, SheetCollabReply,
    WireAnchor, WireCell, WireCellValue, WireEdit, CONTROL_TYPES, MAX_REPLAY_OPS,
    MAX_REPLAY_VALUE_BYTES, MAX_SHIFT_COUNT,
};
pub use merge::{CellKey, CellOp, CellState, LamportClock};
pub use offline::{merge_replay, reconcile, OfflineQueue, ReconcileResult, ReplayMerge, ReplayOp};
pub use undo::{InverseOp, UndoManager, UndoOutcome, UndoRefusal, UndoStep, DEFAULT_DEPTH};
// #3208 — version cursor: stamped writes, stale rejection and op-log replay.
pub use version::{replay, stage, stale_snapshot, StaleWrite, WriteOutcome, WriteStamp};

pub use websocket::{handle_sheet_connection, handle_sheet_websocket};

use crate::auth::{resolve_user_id, SheetError, SheetUser};
use crate::state::SheetState;
use crate::types::CollabMessage;
use axum::{
    extract::{Extension, Path, State},
    http::StatusCode,
    response::IntoResponse,
    Json,
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::broadcast;

/// The per-workbook register (cell state, undo history, anchors) and the one
/// commit path every write goes through. Values are re-exported here so callers
/// keep using `collaboration::…` paths.
pub use register::{
    commit_cell_batch, commit_cell_write, commit_sort_changes, forget_merge_state, CellDisplay,
    CommitSource,
};

/// Everything the collaboration path keeps for one workbook: the convergent
/// cell register, the per-author undo history and the comment anchors (#3210).
/// One register per id so REST writes, socket writes, undo steps and offline
/// replays all fold into the same state.
#[derive(Debug, Default)]
pub struct SheetCollab {
    pub cells: CellState,
    pub undo: UndoManager,
    pub anchors: AnchorRegistry,
}

impl SheetCollab {
    pub fn new() -> Self {
        Self::default()
    }
}

pub type CollaborationChannels =
    Arc<tokio::sync::RwLock<HashMap<String, broadcast::Sender<CollabMessage>>>>;

static COLLAB_CHANNELS: std::sync::OnceLock<CollaborationChannels> = std::sync::OnceLock::new();

pub type PresenceMap = Arc<tokio::sync::RwLock<HashMap<String, Vec<UserPresence>>>>;

static PRESENCE: std::sync::OnceLock<PresenceMap> = std::sync::OnceLock::new();

/// Which socket generation owns each user's presence row in a sheet room.
pub type PresenceOwners = Arc<tokio::sync::RwLock<HashMap<String, HashMap<String, u64>>>>;

static PRESENCE_OWNERS: std::sync::OnceLock<PresenceOwners> = std::sync::OnceLock::new();

pub type TypingMap = Arc<tokio::sync::RwLock<HashMap<String, Vec<TypingIndicator>>>>;

static TYPING: std::sync::OnceLock<TypingMap> = std::sync::OnceLock::new();

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserPresence {
    pub user_id: String,
    pub user_name: String,
    pub user_color: String,
    pub current_cell: Option<String>,
    pub current_worksheet: Option<usize>,
    pub last_active: chrono::DateTime<Utc>,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TypingIndicator {
    pub user_id: String,
    pub user_name: String,
    pub cell: String,
    pub worksheet_index: usize,
    pub started_at: chrono::DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SelectionInfo {
    pub user_id: String,
    pub user_name: String,
    pub user_color: String,
    pub start_row: u32,
    pub start_col: u32,
    pub end_row: u32,
    pub end_col: u32,
    pub worksheet_index: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MentionNotification {
    pub id: String,
    pub sheet_id: String,
    pub from_user_id: String,
    pub from_user_name: String,
    pub to_user_id: String,
    pub cell: String,
    pub message: String,
    pub created_at: chrono::DateTime<Utc>,
    pub read: bool,
}

pub type SelectionMap = Arc<tokio::sync::RwLock<HashMap<String, Vec<SelectionInfo>>>>;

static SELECTIONS: std::sync::OnceLock<SelectionMap> = std::sync::OnceLock::new();

pub type MentionMap = Arc<tokio::sync::RwLock<HashMap<String, Vec<MentionNotification>>>>;

static MENTIONS: std::sync::OnceLock<MentionMap> = std::sync::OnceLock::new();

pub fn get_collab_channels() -> &'static CollaborationChannels {
    COLLAB_CHANNELS.get_or_init(|| Arc::new(tokio::sync::RwLock::new(HashMap::new())))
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

pub fn get_random_color() -> String {
    use rand::Rng;
    let colors = [
        "#FF6B6B", "#4ECDC4", "#45B7D1", "#96CEB4", "#FFEAA7", "#DDA0DD", "#98D8C8", "#F7DC6F",
        "#BB8FCE", "#85C1E9", "#F1948A", "#82E0AA", "#F8C471", "#AED6F1", "#D7BDE2",
    ];
    let idx = rand::rng().random_range(0..colors.len());
    colors[idx].to_string()
}

/// Presence rows older than this are considered stale and swept.
const PRESENCE_TTL_SECS: i64 = 75;

/// Typing rows older than this are swept (frontend also filters at 5s).
const TYPING_TTL_SECS: i64 = 8;

/// Removes zombie collaboration state: presence rows whose owners have not
/// sent anything for the TTL, typing indicators beyond their lifetime, empty
/// per-sheet maps, and broadcast channels without any live receiver (#791).
///
/// Runs on an interval task; correctness never depends on it because every
/// clean disconnect removes its own rows, but abrupt tab closes, half-closed
/// sockets and abandoned pages would otherwise keep stale entries forever.
pub async fn sweep_collab_stale() {
    let now = Utc::now();
    {
        let mut presence = get_presence().write().await;
        presence.retain(|_sheet, users| {
            users.retain(|u| (now - u.last_active).num_seconds() < PRESENCE_TTL_SECS);
            !users.is_empty()
        });
    }
    {
        let mut typing = get_typing().write().await;
        typing.retain(|_sheet, indicators| {
            indicators.retain(|t| (now - t.started_at).num_seconds() < TYPING_TTL_SECS);
            !indicators.is_empty()
        });
    }
    {
        let mut selections = get_selections().write().await;
        selections.retain(|_sheet, sels| !sels.is_empty());
    }
    {
        let mut channels = get_collab_channels().write().await;
        channels.retain(|_sheet, tx| tx.receiver_count() > 0);
    }
}

/// Starts the periodic sweeper once per process. Called from the WebSocket
/// connect path so the task only exists on servers that actually collaborate.
pub fn ensure_sweep_started() {
    static SWEEP_STARTED: std::sync::Once = std::sync::Once::new();
    SWEEP_STARTED.call_once(|| {
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(std::time::Duration::from_secs(20)).await;
                sweep_collab_stale().await;
            }
        });
    });
}

fn forbidden_presence() -> SheetError {
    (
        StatusCode::FORBIDDEN,
        Json(serde_json::json!({
            "error": "sheet_access_denied",
            "code": "sheet_collab_forbidden",
        })),
    )
}

async fn authorize_presence(
    state: &Arc<SheetState>,
    user: Option<&SheetUser>,
    sheet_id: &str,
) -> Result<(), SheetError> {
    let user_id = resolve_user_id(user)?;
    let has_room = {
        let presence = get_presence().read().await;
        let typing = get_typing().read().await;
        let selections = get_selections().read().await;
        presence.contains_key(sheet_id)
            || typing.contains_key(sheet_id)
            || selections.contains_key(sheet_id)
    };
    if has_room
        && state
            .sessions
            .get_or_load(state.as_ref(), &user_id, sheet_id)
            .await
            .is_err()
    {
        return Err(forbidden_presence());
    }
    Ok(())
}

pub async fn handle_get_collaborators(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Path(sheet_id): Path<String>,
) -> Result<Json<serde_json::Value>, SheetError> {
    authorize_presence(&state, user.as_deref(), &sheet_id).await?;
    let presence = get_presence().read().await;
    let raw = presence.get(&sheet_id).cloned().unwrap_or_else(Vec::new);
    let users = scrub_presence(sheet_audience(&sheet_id), &raw);

    Ok(Json(serde_json::json!({
        "count": raw.len(),
        "users": users
    })))
}

pub async fn handle_get_presence(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Path(sheet_id): Path<String>,
) -> Result<Json<serde_json::Value>, SheetError> {
    authorize_presence(&state, user.as_deref(), &sheet_id).await?;
    let presence = get_presence().read().await;
    let raw = presence.get(&sheet_id).cloned().unwrap_or_else(Vec::new);
    let users = scrub_presence(sheet_audience(&sheet_id), &raw);
    Ok(Json(serde_json::json!({ "count": raw.len(), "users": users })))
}

pub async fn handle_get_typing(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Path(sheet_id): Path<String>,
) -> Result<Json<serde_json::Value>, SheetError> {
    authorize_presence(&state, user.as_deref(), &sheet_id).await?;
    let audience = sheet_audience(&sheet_id);
    if !audience.typing {
        return Ok(Json(serde_json::json!({ "typing": Vec::<TypingIndicator>::new() })));
    }
    let typing = get_typing().read().await;
    let indicators = typing.get(&sheet_id).cloned().unwrap_or_else(Vec::new);

    let now = Utc::now();
    let active: Vec<&TypingIndicator> = indicators
        .iter()
        .filter(|t| (now - t.started_at).num_seconds() < 5)
        .collect();

    Ok(Json(serde_json::json!({ "typing": active })))
}

pub async fn handle_get_selections(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Path(sheet_id): Path<String>,
) -> Result<Json<serde_json::Value>, SheetError> {
    authorize_presence(&state, user.as_deref(), &sheet_id).await?;
    let selections = get_selections().read().await;
    let raw = selections.get(&sheet_id).cloned().unwrap_or_else(Vec::new);
    let sels = scrub_selections(sheet_audience(&sheet_id), &raw);
    Ok(Json(serde_json::json!({ "selections": sels })))
}

pub async fn handle_get_mentions(
    user: Option<Extension<SheetUser>>,
    Path(user_id): Path<String>,
) -> Result<Json<serde_json::Value>, SheetError> {
    let caller = resolve_user_id(user.as_deref())?;
    if caller != user_id {
        return Err((
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({
                "error": "mentions_forbidden",
                "code": "sheet_mentions_forbidden",
            })),
        ));
    }
    let mentions = get_mentions().read().await;
    let user_mentions = mentions.get(&user_id).cloned().unwrap_or_else(Vec::new);
    Ok(Json(serde_json::json!({ "mentions": user_mentions })))
}

/// Broadcasts a REST-originated cell write with the `seq` it took from the
/// sheet counter (#3208), so peers' reconnect cursors advance on REST edits
/// exactly as they do on WebSocket ones.
pub async fn broadcast_sheet_change(
    sheet_id: &str,
    user_id: &str,
    user_name: &str,
    row: u32,
    col: u32,
    value: &str,
    display_value: Option<&str>,
    formula: Option<&str>,
    worksheet_index: usize,
    seq: u64,
) {
    let channels = get_collab_channels().read().await;
    if let Some(tx) = channels.get(sheet_id) {
        let msg = CollabMessage {
            msg_type: "cell_update".to_string(),
            sheet_id: sheet_id.to_string(),
            user_id: user_id.to_string(),
            user_name: user_name.to_string(),
            user_color: get_random_color(),
            row: Some(row),
            col: Some(col),
            value: Some(value.to_string()),
            formula: formula.map(str::to_string),
            display_value: Some(display_value.unwrap_or(value).to_string()),
            content: None,
            worksheet_index: Some(worksheet_index),
            seq: Some(seq),
            target_user_id: None,
            timestamp: Utc::now(),
        };
        if let Err(e) = tx.send(msg) {
            log::warn!("Sheet collaboration: failed to broadcast cell update: {e}");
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
