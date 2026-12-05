//! WebSocket cell-edit commit (#791, #3208).
//!
//! Split from `websocket.rs` so the connection loop stays focused on framing
//! and presence. The body here is the same commit the REST handler performs:
//! reserve the sheet-wide `seq`, stage the edit against the convergent
//! register, mutate the workbook and answer with the stamped frame — or with a
//! typed conflict addressed to the writer.

use super::{commit_cell_write, CellKey, WriteOutcome};
use crate::state::SheetState;
use crate::types::{CellData, CollabMessage};
use chrono::Utc;
use std::sync::Arc;

/// One inbound edit frame, already validated and identity-overwritten by the
/// connection handler.
pub(super) struct SocketEdit<'a> {
    pub sheet_id: &'a str,
    pub user_id: &'a str,
    pub user_name: &'a str,
    pub user_color: &'a str,
    pub row: u32,
    pub col: u32,
    pub worksheet_index: Option<usize>,
    pub content: &'a str,
    /// The writer's version cursor (`seq` on the inbound frame).
    pub cursor: Option<u64>,
}

/// Applies an edit and returns the frame to broadcast: a stamped `cell_update`
/// on success, or a `cell_conflict` targeted at the writer. `None` means the
/// write was refused (unknown sheet, view-only grant) and nothing is sent.
pub(super) async fn apply_socket_edit(
    state: &Arc<SheetState>,
    edit: SocketEdit<'_>,
) -> Option<CollabMessage> {
    let session = match state
        .sessions
        .get_or_load(state, edit.user_id, edit.sheet_id)
        .await
    {
        Ok(session) => session,
        Err(e) => {
            log::warn!("collab edit on unknown sheet {}: {e}", edit.sheet_id);
            return None;
        }
    };
    // A live edit is a write: a view-only grant must not be able to mutate
    // cells over the socket (#3053).
    let allowed = {
        let sheet = session.sheet.read().await;
        crate::auth::acl_allows_edit(&sheet.owner_id, &sheet.acl, edit.user_id, edit.user_name)
    };
    if !allowed {
        log::warn!(
            "refusing sheet edit {},{ } from {}: grant does not allow editing",
            edit.row,
            edit.col,
            edit.user_id
        );
        return None;
    }
    let worksheet = {
        let sheet = session.sheet.read().await;
        let max = sheet.worksheets.len().saturating_sub(1);
        edit.worksheet_index.unwrap_or(0).min(max)
    };

    let outcome = commit_cell_write(
        state,
        &session,
        edit.sheet_id,
        edit.user_id,
        CellKey::new(worksheet, edit.row, edit.col),
        Some(edit.content.to_string()),
        edit.cursor,
    )
    .await;

    let stamp = match outcome {
        WriteOutcome::Applied(stamp) => stamp,
        WriteOutcome::Stale(stale) => {
            // Never drop an edit silently: the writer gets the version it
            // missed and resolves it in the UI.
            log::debug!(
                "stale sheet edit {},{}@{} from {} (base {} < {})",
                edit.row,
                edit.col,
                worksheet,
                edit.user_id,
                stale.base_seq,
                stale.current_seq
            );
            return Some(conflict_frame(&edit, worksheet, &stale));
        }
    };

    {
        let mut sheet = session.sheet.write().await;
        let entry = sheet.worksheets[worksheet]
            .data
            .entry(format!("{},{}", edit.row, edit.col))
            .or_insert_with(new_cell);
        entry.value = Some(edit.content.to_string());
        entry.typed = Some(botsheet_core::engine::CellValue::parse(edit.content));
        sheet.updated_at = Utc::now();
    }

    // Recalculate dependents (#784) under one short blocking guard — no awaits
    // keeps the future Send.
    {
        let mut graphs = match session.dep_graphs.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let index = edit
            .worksheet_index
            .unwrap_or(0)
            .min(graphs.len().saturating_sub(1));
        let mut sheet = session.sheet.blocking_write();
        let worksheet = &mut sheet.worksheets[index];
        graphs[index].on_edit(worksheet, &[(edit.row, edit.col)]);
        let cascade = graphs[index].recalc_cascade_typed(
            worksheet,
            (edit.row, edit.col),
            botsheet_core::limits::max_recalc_cells(),
        );
        if !cascade.is_complete() {
            // Peers have no status panel yet: at least make the partial pass
            // explicit.
            log::warn!(
                "collaboration recalc of sheet {} left {} cells stale \
                 ({} over cap, {} cyclic)",
                edit.sheet_id,
                cascade.skipped_total(),
                cascade.skipped_by_cap.len(),
                cascade.skipped_cycles.len()
            );
        }
    }

    Some(CollabMessage {
        msg_type: "cell_update".to_string(),
        sheet_id: edit.sheet_id.to_string(),
        user_id: edit.user_id.to_string(),
        user_name: edit.user_name.to_string(),
        user_color: edit.user_color.to_string(),
        row: Some(edit.row),
        col: Some(edit.col),
        value: Some(edit.content.to_string()),
        content: None,
        worksheet_index: Some(worksheet),
        seq: Some(stamp.seq),
        target_user_id: None,
        timestamp: Utc::now(),
    })
}

fn new_cell() -> CellData {
    CellData {
        value: None,
        typed: None,
        formula: None,
        style: None,
        format: None,
        note: None,
        locked: None,
        has_comment: None,
        array_formula_id: None,
    }
}

fn conflict_frame(
    edit: &SocketEdit<'_>,
    worksheet: usize,
    stale: &super::StaleWrite,
) -> CollabMessage {
    CollabMessage {
        msg_type: "cell_conflict".to_string(),
        sheet_id: edit.sheet_id.to_string(),
        user_id: edit.user_id.to_string(),
        user_name: edit.user_name.to_string(),
        user_color: edit.user_color.to_string(),
        row: Some(edit.row),
        col: Some(edit.col),
        value: stale.current_value.clone(),
        content: None,
        worksheet_index: Some(worksheet),
        seq: Some(stale.current_seq),
        target_user_id: Some(edit.user_id.to_string()),
        timestamp: Utc::now(),
    }
}
