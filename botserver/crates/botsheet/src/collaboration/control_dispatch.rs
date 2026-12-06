//! Socket orchestration for the control frames (#3210).
//!
//! `socket_edit` commits one cell; this module drives the frames that produce
//! *several* writes (an undo step, an offline replay) or none at all (anchors).
//! It owns the order that matters: validate → authorize → plan against the
//! current document → commit through the same version cursor as any edit →
//! patch the workbook → hand the caller a reply and the peers a frame.
//!
//! Authorization is enforced twice on purpose: the verified socket identity is
//! the only actor ever passed to the engine, and the engine refuses a frame
//! that names somebody else (`UndoManager::undo_as`). A view-only grant is
//! refused here before the engine is reached.

use super::control::{SheetCollabFrame, SheetCollabReply, WireCell, WireCellValue, WireEdit};
use super::merge::CellKey;
use super::offline::{merge_replay, ReplayOp};
use super::register::{collab_states, ensure_loaded};
use super::socket_edit::{patch_workbook, CommittedWrite};
use super::undo::{UndoOutcome, UndoRefusal};
use super::{commit_cell_write, CommitSource, ControlError, SheetCollab, WriteOutcome};
use crate::state::SheetState;
use crate::types::CollabMessage;
use botsheet_core::sessions::SheetSession;
use chrono::Utc;
use std::collections::HashMap;
use std::sync::Arc;

/// The verified identity of the connection the frame arrived on. Names and
/// colours are display-only; `id` is what the engine records as the author.
#[derive(Debug, Clone, Copy)]
pub(super) struct Requester<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub color: &'a str,
}

/// What the socket must send: one reply to the requester and, for frames that
/// changed cells, the `cell_update` frames peers advance their cursor on.
pub(super) struct ControlResult {
    pub reply: SheetCollabReply,
    pub broadcasts: Vec<CollabMessage>,
}

impl ControlResult {
    fn reply(reply: SheetCollabReply) -> Self {
        Self {
            reply,
            broadcasts: Vec::new(),
        }
    }
}

/// Handles one control frame parsed from `text` (see `control::parse_frame`).
pub(super) async fn handle(
    state: &Arc<SheetState>,
    sheet_id: &str,
    requester: Requester<'_>,
    frame: SheetCollabFrame,
) -> ControlResult {
    if let Err(error) = super::control::validate(&frame) {
        return refused(&error);
    }
    let session = match state
        .sessions
        .get_or_load(state, requester.id, sheet_id)
        .await
    {
        Ok(session) => session,
        Err(error) => {
            log::warn!("collab control on unknown sheet {sheet_id}: {error}");
            return refused(&ControlError::UnknownSheet);
        }
    };
    let writable = {
        let sheet = session.sheet.read().await;
        crate::auth::acl_allows_edit(&sheet.owner_id, &sheet.acl, requester.id, requester.name)
    };
    // Reading the anchor list is harmless; every other frame writes.
    let reading_only = matches!(frame, SheetCollabFrame::AnchorList);
    if !reading_only && !writable {
        log::warn!(
            "refusing collab control frame from {}: grant is read-only",
            requester.id
        );
        return refused(&ControlError::NotPermitted);
    }

    match frame {
        SheetCollabFrame::Undo { target } => {
            undo_step(state, &session, sheet_id, requester, target, false).await
        }
        SheetCollabFrame::Redo { target } => {
            undo_step(state, &session, sheet_id, requester, target, true).await
        }
        SheetCollabFrame::AnchorCreate {
            worksheet_index,
            row,
            col,
        } => {
            let mut states = collab_states().write().await;
            let collab = states
                .entry(sheet_id.to_string())
                .or_insert_with(SheetCollab::new);
            ensure_loaded(collab, &session);
            let anchor =
                collab
                    .anchors
                    .create(super::anchors::GridPoint::new(worksheet_index, row, col));
            ControlResult::reply(SheetCollabReply::AnchorCreated {
                anchor_id: anchor.0,
                worksheet_index,
                row,
                col,
            })
        }
        SheetCollabFrame::AnchorList => {
            let mut states = collab_states().write().await;
            let collab = states
                .entry(sheet_id.to_string())
                .or_insert_with(SheetCollab::new);
            ensure_loaded(collab, &session);
            ControlResult::reply(SheetCollabReply::Anchors {
                anchors: anchor_list(collab),
            })
        }
        SheetCollabFrame::AnchorShift {
            axis,
            op,
            at,
            count,
            worksheet_index,
        } => {
            let mut states = collab_states().write().await;
            let collab = states
                .entry(sheet_id.to_string())
                .or_insert_with(SheetCollab::new);
            ensure_loaded(collab, &session);
            collab
                .anchors
                .shift(worksheet_index, axis, op, at, count.unwrap_or(1));
            ControlResult::reply(SheetCollabReply::Anchors {
                anchors: anchor_list(collab),
            })
        }
        SheetCollabFrame::OfflineReplay { since, ops } => {
            offline_step(state, &session, sheet_id, requester, since, &ops).await
        }
    }
}

fn anchor_list(collab: &SheetCollab) -> Vec<super::control::WireAnchor> {
    collab
        .anchors
        .points()
        .into_iter()
        .map(|(id, point, status)| super::control::WireAnchor::of(id.0, point, status))
        .collect()
}

fn refused(error: &ControlError) -> ControlResult {
    ControlResult::reply(SheetCollabReply::Refused {
        code: error.code(),
        message: error.message(),
    })
}

/// Undo/redo: the engine plans the inverse against the current document, then
/// every value is committed as an ordinary operation (never a snapshot write).
async fn undo_step(
    state: &Arc<SheetState>,
    session: &Arc<SheetSession>,
    sheet_id: &str,
    requester: Requester<'_>,
    target: Option<String>,
    redo: bool,
) -> ControlResult {
    let (outcome, remaining) = {
        let mut states = collab_states().write().await;
        let collab = states
            .entry(sheet_id.to_string())
            .or_insert_with(SheetCollab::new);
        ensure_loaded(collab, session);
        let target = target.as_deref().unwrap_or(requester.id);
        let outcome = if redo {
            collab.undo.redo_as(requester.id, target, &collab.cells)
        } else {
            collab.undo.undo_as(requester.id, target, &collab.cells)
        };
        (outcome, collab.undo.depth(requester.id).0)
    };

    let step = match outcome {
        UndoOutcome::Applied(step) => step,
        UndoOutcome::Empty => {
            return refused_step(requester.id, "empty", None);
        }
        UndoOutcome::Refused(UndoRefusal::ForeignActor { requested }) => {
            log::warn!(
                "refusing undo of {requested}'s operation for {}",
                requester.id
            );
            return refused_step(requester.id, "foreign_actor", None);
        }
        UndoOutcome::Refused(UndoRefusal::Overwritten { cell }) => {
            return refused_step(requester.id, "overwritten", cell.as_ref());
        }
    };

    let mut writes = Vec::with_capacity(step.ops.len());
    let mut blocked = 0usize;
    for op in &step.ops {
        let outcome = commit_cell_write(
            state,
            session,
            sheet_id,
            requester.id,
            op.cell,
            op.value.clone(),
            None,
            CommitSource::Inverse,
        )
        .await;
        match outcome {
            WriteOutcome::Applied(stamp) => writes.push(CommittedWrite {
                cell: op.cell,
                value: op.value.clone(),
                seq: stamp.seq,
            }),
            WriteOutcome::Stale(_) => blocked += 1,
        }
    }
    patch_workbook(session, &writes).await;
    let broadcasts = frames(sheet_id, requester, &writes);

    if writes.is_empty() {
        return refused_step(requester.id, "overwritten", step.skipped.first());
    }
    ControlResult {
        reply: SheetCollabReply::UndoAck {
            ok: true,
            actor: requester.id.to_string(),
            applied: cells(&writes),
            skipped: step.skipped.len() + blocked,
            remaining,
            version: session.latest_seq(),
        },
        broadcasts,
    }
}

fn refused_step(actor: &str, reason: &'static str, cell: Option<&CellKey>) -> ControlResult {
    ControlResult::reply(SheetCollabReply::UndoRefused {
        ok: false,
        actor: actor.to_string(),
        reason,
        cell: cell.map(|cell| WireCell {
            worksheet_index: cell.worksheet,
            row: cell.row,
            col: cell.col,
        }),
    })
}

/// Offline replay: the batch is ranked once by [`merge_replay`] (deterministic
/// in the client's claim, never in arrival order) and every winner is then
/// persisted and broadcast.
async fn offline_step(
    state: &Arc<SheetState>,
    session: &Arc<SheetSession>,
    sheet_id: &str,
    requester: Requester<'_>,
    since: u64,
    ops: &[WireEdit],
) -> ControlResult {
    let replays: Vec<ReplayOp> = ops.iter().map(WireEdit::replay_op).collect();
    let (merged, superseded) = {
        let mut states = collab_states().write().await;
        let collab = states
            .entry(sheet_id.to_string())
            .or_insert_with(SheetCollab::new);
        ensure_loaded(collab, session);
        // The value each touched cell held before the merge, kept for the
        // author's undo history (an offline edit is undoable after reconnect).
        let mut before: HashMap<CellKey, Option<String>> = HashMap::new();
        for op in &replays {
            before
                .entry(op.cell)
                .or_insert_with(|| collab.cells.value(&op.cell).map(str::to_string));
        }
        let merged = merge_replay(&collab.cells, requester.id, since, &replays);
        for op in &merged.applied {
            collab.undo.record(
                requester.id,
                op.cell,
                before.get(&op.cell).cloned().flatten(),
                op.value.clone(),
            );
            collab.undo.observe_clock(op.clock);
        }
        // The ranked batch becomes the authoritative register: the claim the
        // client computed decides the order, not the arrival of this frame.
        let converged = merged.state.clone();
        collab.cells = converged;
        let superseded = merged.superseded;
        (merged, superseded)
    };

    // Keep the sheet counter above every claimed rank so an ordinary edit
    // written after the replay always outranks it.
    let mut writes = Vec::with_capacity(merged.applied.len());
    if let Some(top) = merged.applied.iter().map(|op| op.clock).max() {
        session.observe_seq(top);
    }
    for op in &merged.applied {
        let seq = session.reserve_seq();
        session.log_op(
            seq,
            requester.id,
            "cell_update",
            serde_json::json!({
                "row": op.cell.row,
                "col": op.cell.col,
                "worksheet_index": op.cell.worksheet,
                "value": op.value,
                "clock": op.clock,
                "source": "offline_replay",
            }),
        );
        writes.push(CommittedWrite {
            cell: op.cell,
            value: op.value.clone(),
            seq,
        });
    }
    if !writes.is_empty() {
        session.touch();
        session.schedule_save(state);
    }
    patch_workbook(session, &writes).await;
    let broadcasts = frames(sheet_id, requester, &writes);

    ControlResult {
        reply: SheetCollabReply::OfflineMerged {
            actor: requester.id.to_string(),
            applied: cells(&writes),
            superseded,
            lost: merged.lost,
            version: session.latest_seq(),
        },
        broadcasts,
    }
}

fn cells(writes: &[CommittedWrite]) -> Vec<WireCellValue> {
    writes
        .iter()
        .map(|write| WireCellValue::of(write.cell, write.value.clone(), write.seq))
        .collect()
}

fn frames(
    sheet_id: &str,
    requester: Requester<'_>,
    writes: &[CommittedWrite],
) -> Vec<CollabMessage> {
    writes
        .iter()
        .map(|write| CollabMessage {
            msg_type: "cell_update".to_string(),
            sheet_id: sheet_id.to_string(),
            user_id: requester.id.to_string(),
            user_name: requester.name.to_string(),
            user_color: requester.color.to_string(),
            row: Some(write.cell.row),
            col: Some(write.cell.col),
            value: write.value.clone(),
            content: None,
            worksheet_index: Some(write.cell.worksheet),
            seq: Some(write.seq),
            target_user_id: None,
            timestamp: Utc::now(),
        })
        .collect()
}
