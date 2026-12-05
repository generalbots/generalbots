mod anchors;
mod merge;
mod offline;
mod socket_edit;
mod undo;
mod version;
mod websocket;

// Co-editing correctness primitives (#2447). Re-exported so callers can adopt
// them incrementally without changing the transport path in this slice.
pub use anchors::{AnchorId, AnchorRegistry, AnchorStatus, GridPoint};
pub use merge::{CellKey, CellOp, CellState, LamportClock};
pub use offline::{reconcile, OfflineQueue, ReconcileResult};
pub use undo::UndoManager;
// #3208 — version cursor: stamped writes, stale rejection and op-log replay.
pub use version::{replay, stage, StaleWrite, WriteOutcome, WriteStamp};

pub use websocket::{handle_sheet_connection, handle_sheet_websocket};

use crate::types::CollabMessage;
use axum::{extract::Path, response::IntoResponse, Json};
use botsheet_core::sessions::SheetSession;
use botsheet_core::state::SheetState;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::{broadcast, RwLock};

/// Per-sheet cell register, shared by the REST and WebSocket write paths so
/// both stamp into one order (#3208).
static MERGE_STATES: std::sync::OnceLock<RwLock<HashMap<String, CellState>>> =
    std::sync::OnceLock::new();

fn merge_states() -> &'static RwLock<HashMap<String, CellState>> {
    MERGE_STATES.get_or_init(|| RwLock::new(HashMap::new()))
}

/// Drops the register of a deleted workbook so a recreated id starts clean.
pub async fn forget_merge_state(sheet_id: &str) {
    merge_states().write().await.remove(sheet_id);
}

/// Commits one cell write: reserves the sheet-wide `seq`, stages it against the
/// convergent register and logs the accepted operation.
///
/// `base_seq` is the client version cursor. A stale write consumes its `seq`
/// but is not logged, so the counter only ever moves forward while the log
/// keeps exactly the operations that changed a cell.
pub async fn commit_cell_write(
    state: &SheetState,
    session: &Arc<SheetSession>,
    sheet_id: &str,
    actor: &str,
    cell: CellKey,
    value: Option<String>,
    base_seq: Option<u64>,
) -> WriteOutcome {
    let seq = session.reserve_seq();
    let outcome = {
        let mut states = merge_states().write().await;
        let cells = states
            .entry(sheet_id.to_string())
            .or_insert_with(CellState::new);
        // A reloaded session rebuilds the register from the durable op log, so
        // a cursor issued before a restart is still compared against the real
        // cell version.
        if cells.is_empty() {
            version::replay(cells, &session.ops_since(0));
        }
        version::stage(cells, actor, cell, value.clone(), seq, base_seq)
    };
    if let WriteOutcome::Applied(stamp) = &outcome {
        session.log_op(
            stamp.seq,
            actor,
            "cell_update",
            serde_json::json!({
                "row": cell.row,
                "col": cell.col,
                "worksheet_index": cell.worksheet,
                "value": value,
            }),
        );
        session.touch();
        session.schedule_save(state);
    }
    outcome
}

pub type CollaborationChannels =
    Arc<tokio::sync::RwLock<HashMap<String, broadcast::Sender<CollabMessage>>>>;

static COLLAB_CHANNELS: std::sync::OnceLock<CollaborationChannels> = std::sync::OnceLock::new();

pub type PresenceMap = Arc<tokio::sync::RwLock<HashMap<String, Vec<UserPresence>>>>;

static PRESENCE: std::sync::OnceLock<PresenceMap> = std::sync::OnceLock::new();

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

pub async fn handle_get_collaborators(Path(sheet_id): Path<String>) -> impl IntoResponse {
    let presence = get_presence().read().await;
    let users: Vec<&UserPresence> = presence
        .get(&sheet_id)
        .map(|v| v.iter().collect())
        .unwrap_or_else(Vec::new);

    Json(serde_json::json!({
        "count": users.len(),
        "users": users
    }))
}

pub async fn handle_get_presence(Path(sheet_id): Path<String>) -> impl IntoResponse {
    let presence = get_presence().read().await;
    let users = presence.get(&sheet_id).cloned().unwrap_or_else(Vec::new);
    Json(serde_json::json!({ "users": users }))
}

pub async fn handle_get_typing(Path(sheet_id): Path<String>) -> impl IntoResponse {
    let typing = get_typing().read().await;
    let indicators = typing.get(&sheet_id).cloned().unwrap_or_else(Vec::new);

    let now = Utc::now();
    let active: Vec<&TypingIndicator> = indicators
        .iter()
        .filter(|t| (now - t.started_at).num_seconds() < 5)
        .collect();

    Json(serde_json::json!({ "typing": active }))
}

pub async fn handle_get_selections(Path(sheet_id): Path<String>) -> impl IntoResponse {
    let selections = get_selections().read().await;
    let sels = selections.get(&sheet_id).cloned().unwrap_or_else(Vec::new);
    Json(serde_json::json!({ "selections": sels }))
}

pub async fn handle_get_mentions(Path(user_id): Path<String>) -> impl IntoResponse {
    let mentions = get_mentions().read().await;
    let user_mentions = mentions.get(&user_id).cloned().unwrap_or_else(Vec::new);
    Json(serde_json::json!({ "mentions": user_mentions }))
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
