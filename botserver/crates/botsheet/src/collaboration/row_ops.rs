//! Structural row insert/delete over the collaboration control socket (#3705).
//!
//! Applies the shift to the live workbook, records one author-scoped inverse
//! group in the collaboration register, shifts stable anchors, rebases remote
//! cursors/selections when safe and broadcasts the structural op to peers.

use super::super::anchors::{Axis, StructuralOp};
use super::super::control::SheetCollabReply;
use super::super::merge::CellKey;
use super::super::register::{collab_states, ensure_loaded};
use super::super::{SheetCollab, WriteOutcome};
use super::{ControlResult, Requester};
use self::row_formula::{map_row, shift_range};
use self::row_shift::{
    parse_grid_key, rewrite_worksheet_formulas, shift_named_ranges, shift_worksheet,
};
use crate::state::SheetState;
use crate::types::{Spreadsheet, Worksheet};
use botsheet_core::dependency_graph::{DepGraph, WorkbookDepGraph};
use botsheet_core::sessions::SheetSession;
use chrono::Utc;
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

#[path = "row_formula.rs"]
mod row_formula;
#[path = "row_shift.rs"]
mod row_shift;


pub(super) struct RowRequest {
    pub op: StructuralOp,
    pub worksheet_index: usize,
    pub at: u32,
    pub count: Option<u32>,
    pub control_id: Option<String>,
}

pub(super) async fn row_step(
    state: &Arc<SheetState>,
    session: &Arc<SheetSession>,
    sheet_id: &str,
    requester: Requester<'_>,
    request: RowRequest,
) -> ControlResult {
    let RowRequest {
        op,
        worksheet_index,
        at,
        count,
        control_id,
    } = request;
    let count = count.unwrap_or(1);
    let seq;
    let final_control_id;
    let changed;
    {
        let mut sheet = session.sheet.write().await;
        if worksheet_index >= sheet.worksheets.len() {
            return super::refused(&super::super::ControlError::UnknownWorksheet {
                index: worksheet_index,
            });
        }
        if protected(&sheet.worksheets[worksheet_index], op) {
            return super::refused(&super::super::ControlError::Protected);
        }
        seq = session.reserve_seq();
        final_control_id = control_id.unwrap_or_else(|| {
            format!("{}:{}:{}:{}:{}:{}", requester.id, worksheet_index, op_str(op), at, count, seq)
        });
        let old_texts: Vec<HashMap<(u32, u32), String>> =
            sheet.worksheets.iter().map(raw_texts).collect();
        let target_name = sheet.worksheets[worksheet_index].name.clone();
        shift_worksheet(&mut sheet.worksheets[worksheet_index], &target_name, op, at, count);
        for (idx, ws) in sheet.worksheets.iter_mut().enumerate() {
            if idx != worksheet_index {
                rewrite_worksheet_formulas(ws, &target_name, op, at, count);
            }
        }
        shift_named_ranges(&mut *sheet, worksheet_index, &target_name, op, at, count);
        let changes = diff_texts(&old_texts, &sheet.worksheets);
        changed = changes.len();
        {
            let mut states = collab_states().write().await;
            let collab = states
                .entry(sheet_id.to_string())
                .or_insert_with(SheetCollab::new);
            ensure_loaded(collab, session);
            let mut undo = Vec::with_capacity(changes.len());
            for (cell, before, after) in &changes {
                if let WriteOutcome::Applied(_) =
                    super::super::stage(&mut collab.cells, requester.id, *cell, after.clone(), seq, None)
                {
                    undo.push((*cell, before.clone(), after.clone()));
                }
            }
            collab.undo.observe_clock(seq);
            collab.undo.record_group(requester.id, undo);
            collab.anchors.shift(worksheet_index, Axis::Row, op, at, count);
        }
        recalc_workbook(session, &mut *sheet);
    }
    session.log_op(
        seq,
        requester.id,
        "row_op",
        serde_json::json!({
            "op": op_str(op),
            "worksheet_index": worksheet_index,
            "at": at,
            "count": count,
            "control_id": final_control_id.clone(),
        }),
    );
    session.touch();
    session.schedule_save(state);
    rebase_remote_positions(sheet_id, worksheet_index, op, at, count).await;
    let content = serde_json::json!({
        "op": op_str(op),
        "worksheet_index": worksheet_index,
        "at": at,
        "count": count,
        "control_id": final_control_id.clone(),
        "version": seq,
    })
    .to_string();
    ControlResult {
        reply: SheetCollabReply::RowApplied {
            ok: true,
            control_id: Some(final_control_id),
            op,
            worksheet_index,
            at,
            count,
            changed,
            version: seq,
        },
        broadcasts: vec![crate::types::CollabMessage {
            msg_type: "row_op".to_string(),
            sheet_id: sheet_id.to_string(),
            user_id: requester.id.to_string(),
            user_name: requester.name.to_string(),
            user_color: requester.color.to_string(),
            row: Some(at),
            col: None,
            value: None,
            formula: None,
            display_value: None,
            content: Some(content),
            worksheet_index: Some(worksheet_index),
            seq: Some(seq),
            target_user_id: None,
            timestamp: Utc::now(),
        }],
    }
}

fn op_str(op: StructuralOp) -> &'static str {
    match op {
        StructuralOp::Insert => "insert",
        StructuralOp::Delete => "delete",
    }
}

fn protected(worksheet: &Worksheet, op: StructuralOp) -> bool {
    worksheet.protection.as_ref().is_some_and(|p| {
        p.protected
            && match op {
                StructuralOp::Insert => !p.allow_insert_rows,
                StructuralOp::Delete => !p.allow_delete_rows,
            }
    })
}

fn raw_texts(ws: &Worksheet) -> HashMap<(u32, u32), String> {
    let mut out = HashMap::with_capacity(ws.data.len());
    for (key, cell) in &ws.data {
        if let Some(pos) = parse_grid_key(key) {
            let text = cell
                .formula
                .clone()
                .or_else(|| cell.value.clone())
                .unwrap_or_default();
            out.insert(pos, text);
        }
    }
    out
}

fn diff_texts(
    old: &[HashMap<(u32, u32), String>],
    worksheets: &[Worksheet],
) -> Vec<(CellKey, Option<String>, Option<String>)> {
    let mut changes = Vec::new();
    for (idx, ws) in worksheets.iter().enumerate() {
        let new = raw_texts(ws);
        let old = old.get(idx);
        let mut keys = BTreeSet::new();
        if let Some(old) = old {
            keys.extend(old.keys().copied());
        }
        keys.extend(new.keys().copied());
        for (row, col) in keys {
            let before = old.and_then(|m| m.get(&(row, col)).cloned());
            let after = new.get(&(row, col)).cloned();
            if before != after {
                changes.push((CellKey::new(idx, row, col), before, after));
            }
        }
    }
    changes
}

fn recalc_workbook(session: &SheetSession, sheet: &mut Spreadsheet) {
    let mut roots: Vec<(usize, Vec<(u32, u32)>)> = Vec::new();
    for (idx, ws) in sheet.worksheets.iter().enumerate() {
        let mut cells: Vec<(u32, u32)> = ws
            .data
            .iter()
            .filter_map(|(key, cell)| {
                cell.formula.as_ref()?;
                parse_grid_key(key)
            })
            .collect();
        if !cells.is_empty() {
            cells.sort_unstable();
            roots.push((idx, cells));
        }
    }
    let mut graphs = match session.dep_graphs.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    *graphs = sheet.worksheets.iter().map(DepGraph::build).collect();
    let mut workbook = match session.workbook_graph.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    *workbook = if sheet.worksheets.len() > 1 {
        Some(WorkbookDepGraph::build(&sheet.worksheets))
    } else {
        None
    };
    let max = botsheet_core::limits::max_recalc_cells();
    for (idx, cells) in roots {
        crate::handlers::cascade::recalc_after_edit(
            &mut sheet.worksheets,
            &mut graphs,
            idx,
            &cells,
            max,
            workbook.as_mut(),
        );
    }
    sheet.updated_at = Utc::now();
}

async fn rebase_remote_positions(
    sheet_id: &str,
    worksheet_index: usize,
    op: StructuralOp,
    at: u32,
    count: u32,
) {
    {
        let mut selections = super::super::get_selections().write().await;
        if let Some(list) = selections.get_mut(sheet_id) {
            list.retain_mut(|sel| {
                if sel.worksheet_index != worksheet_index {
                    return true;
                }
                match shift_range((sel.start_row, sel.end_row), op, at, count) {
                    Some((start, end)) => {
                        sel.start_row = start;
                        sel.end_row = end;
                        true
                    }
                    None => false,
                }
            });
        }
    }
    {
        let mut presence = super::super::get_presence().write().await;
        if let Some(users) = presence.get_mut(sheet_id) {
            for user in users {
                if user.current_worksheet.is_some_and(|ws| ws != worksheet_index) {
                    continue;
                }
                let Some(cell) = user.current_cell.clone() else { continue };
                let Some((row, col)) = botsheet_core::formulas::parse_cell_ref(&cell) else {
                    continue;
                };
                user.current_cell = map_row(row, op, at, count)
                    .and_then(|r| botsheet_core::formulas::cell_to_a1(r, col));
            }
        }
    }
}

#[cfg(test)]
#[path = "row_ops_tests.rs"]
mod tests;
