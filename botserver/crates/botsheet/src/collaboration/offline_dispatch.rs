//! Offline replay control frame (#3210, #4834).
//!
//! The ranked batch is validated against the current worksheet rules under the
//! write guard before undo history, the register, sequence/log, cells or peers
//! are touched.

use super::control::{SheetCollabReply, WireEdit};
use super::control_dispatch::{cells, frames, ControlResult, Requester};
use super::merge::{CellKey, CellOp};
use super::offline::{merge_replay, ReplayOp};
use super::register::{collab_states, ensure_loaded};
use super::socket_edit::{patch_workbook, CommittedWrite};
use super::SheetCollab;
use botsheet_core::sessions::SheetSession;
use crate::state::SheetState;
use std::collections::HashMap;
use std::sync::Arc;

/// Offline replay: the batch is ranked once by [`merge_replay`] (deterministic
/// in the client's claim, never in arrival order), validated against the
/// current worksheet rules before any register/history/sequence mutation, and
/// then persisted and broadcast.
pub(super) async fn offline_step(
    state: &Arc<SheetState>,
    session: &Arc<SheetSession>,
    sheet_id: &str,
    requester: Requester<'_>,
    since: u64,
    ops: &[WireEdit],
) -> ControlResult {
    let replays: Vec<ReplayOp> = ops.iter().map(WireEdit::replay_op).collect();
    let (merged, superseded) = {
        let sheet = session.sheet.write().await;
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
        // #4834 — validate every winning candidate under the write guard
        // before touching undo history, the register, sequence/log or cells.
        if let Err(refused) = validate_replayed_ops(&sheet, requester.id, &merged.applied) {
            return refused;
        }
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
    let evaluated = patch_workbook(session, &writes).await;
    let broadcasts = frames(sheet_id, requester, &writes, &evaluated);

    ControlResult {
        reply: SheetCollabReply::OfflineMerged {
            actor: requester.id.to_string(),
            applied: cells(&writes, &evaluated),
            superseded,
            lost: merged.lost,
            version: session.latest_seq(),
        },
        broadcasts,
    }
}

fn validate_replayed_ops(
    sheet: &botsheet_core::types::Spreadsheet,
    actor: &str,
    ops: &[CellOp],
) -> Result<(), ControlResult> {
    if ops.is_empty() {
        return Ok(());
    }
    let last_index = sheet.worksheets.len().saturating_sub(1);
    let mut per_sheet: HashMap<usize, Vec<(u32, u32, String, bool)>> = HashMap::new();
    for op in ops {
        let index = op.cell.worksheet.min(last_index);
        let worksheet_name = sheet
            .worksheets
            .get(index)
            .map(|worksheet| worksheet.name.clone())
            .unwrap_or_default();
        let current_value = sheet
            .worksheets
            .get(index)
            .and_then(|worksheet| {
                worksheet
                    .data
                    .get(&format!("{},{}", op.cell.row, op.cell.col))
            })
            .and_then(|cell| cell.value.clone());
        if let Err(error) = crate::handlers::write_validation::check_protection_and_policy(
            sheet, actor, index, op.cell.row, op.cell.col,
        ) {
            let body = error.1 .0;
            return Err(refused_from_http(
                body,
                &worksheet_name,
                index,
                op.cell.row,
                op.cell.col,
                current_value,
            ));
        }
        per_sheet.entry(index).or_default().push((
            op.cell.row,
            op.cell.col,
            op.value.clone().unwrap_or_default(),
            false,
        ));
    }
    let mut indexes: Vec<usize> = per_sheet.keys().copied().collect();
    indexes.sort_unstable();
    for index in indexes {
        let Some(inputs) = per_sheet.get(&index) else {
            continue;
        };
        let proposed = crate::handlers::write_validation::propose_batch_values(
            &sheet.worksheets,
            index,
            inputs,
        );
        let candidates: Vec<(u32, u32, botsheet_core::engine::CellValue)> = inputs
            .iter()
            .zip(proposed.iter().cloned())
            .map(|((row, col, _, _), value)| (*row, *col, value))
            .collect();
        if let Err(refusal) =
            crate::handlers::write_validation::check_cells(sheet, index, &candidates)
        {
            let current_value = sheet
                .worksheets
                .get(refusal.worksheet_index)
                .and_then(|worksheet| {
                    worksheet.data.get(&format!("{},{}", refusal.row, refusal.col))
                })
                .and_then(|cell| cell.value.clone());
            return Err(refused_validation(&refusal, current_value));
        }
    }
    Ok(())
}

fn refused_validation(
    refusal: &crate::handlers::write_validation::ValidationRefusal,
    current_value: Option<String>,
) -> ControlResult {
    ControlResult::reply(SheetCollabReply::Refused {
        code: refusal.code,
        message: refusal.message.clone(),
        worksheet: Some(refusal.worksheet.clone()),
        worksheet_index: Some(refusal.worksheet_index),
        row: Some(refusal.row),
        col: Some(refusal.col),
        address: Some(refusal.address.clone()),
        reason: Some(refusal.reason.to_string()),
        current_value,
    })
}

fn refused_from_http(
    body: serde_json::Value,
    worksheet: &str,
    worksheet_index: usize,
    row: u32,
    col: u32,
    current_value: Option<String>,
) -> ControlResult {
    let raw_code = body
        .get("code")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("write_refused");
    let code: &'static str = match raw_code {
        "worksheet_protected" => "worksheet_protected",
        "policy_range_protected" => "policy_range_protected",
        "policy_range_role_denied" => "policy_range_role_denied",
        _ => "write_refused",
    };
    let message = body
        .get("error")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("The write is not permitted")
        .to_string();
    let address = botsheet_core::formulas::cell_to_a1(row, col)
        .unwrap_or_else(|| format!("{row},{col}"));
    ControlResult::reply(SheetCollabReply::Refused {
        code,
        message,
        worksheet: Some(worksheet.to_string()),
        worksheet_index: Some(worksheet_index),
        row: Some(row),
        col: Some(col),
        address: Some(address),
        reason: Some(raw_code.to_string()),
        current_value,
    })
}

