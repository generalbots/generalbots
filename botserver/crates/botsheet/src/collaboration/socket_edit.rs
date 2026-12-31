//! WebSocket cell-edit commit (#791, #3208, #3210).
//!
//! Split from `websocket.rs` so the connection loop stays focused on framing
//! and presence. The body here is the same commit the REST handler performs:
//! reserve the sheet-wide `seq`, stage the edit against the convergent
//! register, mutate the workbook and answer with the stamped frame — or with a
//! typed conflict addressed to the writer. [`patch_workbook`] is shared with
//! the undo and offline-replay frames, which produce a batch of writes instead
//! of one.

use super::{commit_cell_write, CellDisplay, CellKey, CommitSource, WriteOutcome};
use crate::state::SheetState;
use crate::types::{CellData, CollabMessage};
use botsheet_core::sessions::SheetSession;
use chrono::Utc;
use std::collections::HashMap;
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

/// A cell write that is already committed to the convergent register and now
/// has to reach the workbook.
pub(super) struct CommittedWrite {
    pub cell: CellKey,
    pub value: Option<String>,
    pub seq: u64,
}

/// The evaluated display text and raw formula a committed write resolved to.
#[derive(Debug, Clone, Default)]
pub(super) struct EvaluatedCell {
    pub display_value: Option<String>,
    pub formula: Option<String>,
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
    // #4834 — check protection/policy and enforce cell validation under the
    // worksheet write guard before reserving a sequence, recording history or
    // notifying any peer. The typed proposed value is the same one the
    // workbook patch will write (formula results evaluated against the
    // current workbook).
    let sheet = session.sheet.write().await;
    let max = sheet.worksheets.len().saturating_sub(1);
    let worksheet = edit.worksheet_index.unwrap_or(0).min(max);
    let last_value = sheet
        .worksheets
        .get(worksheet)
        .and_then(|ws| ws.data.get(&format!("{},{}", edit.row, edit.col)))
        .and_then(|cell| cell.value.clone());
    if let Err(error) =
        crate::handlers::write_validation::check_protection_and_policy(
            &sheet,
            edit.user_id,
            worksheet,
            edit.row,
            edit.col,
        )
    {
        let body = error.1 .0;
        return Some(refusal_frame(&edit, worksheet, last_value, body));
    }
    let proposed = if edit.content.starts_with('=') {
        botsheet_core::engine::evaluate_typed_in(
            edit.content,
            &sheet.worksheets,
            worksheet,
        )
    } else {
        botsheet_core::engine::CellValue::parse(edit.content)
    };
    if let Err(refusal) = crate::handlers::write_validation::check_cell(
        &sheet,
        worksheet,
        edit.row,
        edit.col,
        &proposed,
    ) {
        let body = crate::handlers::write_validation::refusal_json(
            &refusal,
            Some(edit.sheet_id),
        );
        return Some(refusal_frame(&edit, worksheet, last_value, body));
    }

    let content_formula = edit
        .content
        .starts_with('=')
        .then(|| edit.content.to_string());
    let content_display = if content_formula.is_some() {
        proposed.display()
    } else {
        edit.content.to_string()
    };
    let display_meta = CellDisplay {
        display_value: Some(content_display),
        formula: content_formula,
    };
    let outcome = commit_cell_write(
        state,
        &session,
        edit.sheet_id,
        edit.user_id,
        CellKey::new(worksheet, edit.row, edit.col),
        Some(edit.content.to_string()),
        edit.cursor,
        CommitSource::UserEdit,
        Some(&display_meta),
    )
    .await;
    drop(sheet);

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

    let writes = [CommittedWrite {
        cell: CellKey::new(worksheet, edit.row, edit.col),
        value: Some(edit.content.to_string()),
        seq: stamp.seq,
    }];
    let evaluated = patch_workbook(&session, &writes).await;
    let cell_key = CellKey::new(worksheet, edit.row, edit.col);
    let resolved = evaluated.get(&cell_key);
    let formula = resolved
        .and_then(|cell| cell.formula.clone())
        .or_else(|| edit.content.starts_with('=').then(|| edit.content.to_string()));
    let display_value = resolved
        .and_then(|cell| cell.display_value.clone())
        .or_else(|| Some(edit.content.to_string()));

    Some(CollabMessage {
        msg_type: "cell_update".to_string(),
        sheet_id: edit.sheet_id.to_string(),
        user_id: edit.user_id.to_string(),
        user_name: edit.user_name.to_string(),
        user_color: edit.user_color.to_string(),
        row: Some(edit.row),
        col: Some(edit.col),
        value: Some(edit.content.to_string()),
        formula,
        display_value,
        content: None,
        worksheet_index: Some(worksheet),
        seq: Some(stamp.seq),
        target_user_id: None,
        timestamp: Utc::now(),
    })
}

/// Writes already-committed cell values into the workbook and recalculates
/// their dependents, once per worksheet (#784, #3203). Used by the single-edit
/// path and by the undo / offline-replay batches, which would otherwise repeat
/// the same cell-and-cascade logic per write.
pub(super) async fn patch_workbook(
    session: &Arc<SheetSession>,
    writes: &[CommittedWrite],
) -> HashMap<CellKey, EvaluatedCell> {
    let mut evaluated = HashMap::with_capacity(writes.len());
    if writes.is_empty() {
        return evaluated;
    }
    let mut per_sheet: HashMap<usize, Vec<(u32, u32)>> = HashMap::new();
    {
        let mut sheet = session.sheet.write().await;
        let last = sheet.worksheets.len().saturating_sub(1);
        for write in writes {
            let index = write.cell.worksheet.min(last);
            let text = write.value.clone().unwrap_or_default();
            let (value, formula, typed) = if text.starts_with('=') {
                let result =
                    botsheet_core::engine::evaluate_typed_in(&text, &sheet.worksheets, index);
                (result.display(), Some(text.clone()), Some(result))
            } else {
                (
                    text.clone(),
                    None,
                    Some(botsheet_core::engine::CellValue::parse(&text)),
                )
            };
            let key = format!("{},{}", write.cell.row, write.cell.col);
            let entry = sheet.worksheets[index]
                .data
                .entry(key)
                .or_insert_with(new_cell);
            evaluated.insert(
                write.cell,
                EvaluatedCell {
                    display_value: Some(value.clone()),
                    formula: formula.clone(),
                },
            );
            entry.value = Some(value);
            entry.formula = formula;
            entry.typed = typed;
            per_sheet
                .entry(index)
                .or_default()
                .push((write.cell.row, write.cell.col));
        }
        sheet.updated_at = Utc::now();
    }

    let mut indexes: Vec<usize> = per_sheet.keys().copied().collect();
    indexes.sort_unstable();
    for index in indexes {
        let Some(cells) = per_sheet.get(&index) else {
            continue;
        };
        // #3210 — this runs inside the async socket/reply task, so the
        // workbook lock must be awaited. `blocking_write()` panicked with
        // "Cannot block the current thread from within a runtime", which
        // killed the task before the undo/offline ack was sent. Take the
        // std dep-graph mutex after the await so no non-Send guard is
        // alive across a suspension point.
        let mut sheet = session.sheet.write().await;
        let mut graphs = match session.dep_graphs.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        // The single-edit, undo and offline-replay paths all land here. Use
        // the cached workbook topology so an external write refreshes its
        // cross-sheet dependents and leaves the cache current (#3704).
        let mut workbook = session.lock_workbook_graph(&sheet.worksheets);
        let outcome = super::super::handlers::cascade::recalc_after_edit(
            &mut sheet.worksheets,
            &mut graphs,
            index,
            cells,
            botsheet_core::limits::max_recalc_cells(),
            workbook.as_mut(),
        );
        log_partial_recalc(&outcome);
    }
    evaluated
}

/// A cascade that hit the cap or a cycle leaves cells stale; peers have no
/// status panel yet, so at least make it explicit in the log (#3202).
fn log_partial_recalc(outcome: &super::super::handlers::cascade::CascadeOutcome) {
    use super::super::handlers::cascade::CascadeOutcome;
    let (total, over_cap, cyclic) = match outcome {
        CascadeOutcome::Sheet(inner) => (
            inner.skipped_total(),
            inner.skipped_by_cap.len(),
            inner.skipped_cycles.len(),
        ),
        CascadeOutcome::Workbook(inner) => (
            inner.skipped_total(),
            inner.skipped_by_cap.len(),
            inner.skipped_cycles.len(),
        ),
    };
    if total == 0 {
        return;
    }
    log::warn!(
        "collaboration recalc left {total} cells stale ({over_cap} over cap, {cyclic} cyclic)"
    );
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

/// Structured refusal addressed to the writer; no mutation, sequence or peer
/// update happened.
fn refusal_frame(
    edit: &SocketEdit<'_>,
    worksheet: usize,
    last_value: Option<String>,
    body: serde_json::Value,
) -> CollabMessage {
    let mut content = body;
    if let Some(object) = content.as_object_mut() {
        object
            .entry("worksheet_index".to_string())
            .or_insert_with(|| serde_json::json!(worksheet));
        object
            .entry("row".to_string())
            .or_insert_with(|| serde_json::json!(edit.row));
        object
            .entry("col".to_string())
            .or_insert_with(|| serde_json::json!(edit.col));
        object
            .entry("address".to_string())
            .or_insert_with(|| {
                serde_json::json!(botsheet_core::formulas::cell_to_a1(edit.row, edit.col)
                    .unwrap_or_else(|| format!("{},{}", edit.row, edit.col)))
            });
    }
    CollabMessage {
        msg_type: "cell_refusal".to_string(),
        sheet_id: edit.sheet_id.to_string(),
        user_id: edit.user_id.to_string(),
        user_name: edit.user_name.to_string(),
        user_color: edit.user_color.to_string(),
        row: Some(edit.row),
        col: Some(edit.col),
        value: last_value,
        formula: None,
        display_value: None,
        content: Some(content.to_string()),
        worksheet_index: Some(worksheet),
        seq: None,
        target_user_id: Some(edit.user_id.to_string()),
        timestamp: Utc::now(),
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
        formula: None,
        display_value: None,
        content: None,
        worksheet_index: Some(worksheet),
        seq: Some(stale.current_seq),
        target_user_id: Some(edit.user_id.to_string()),
        timestamp: Utc::now(),
    }
}

/// #3208 — an edit frame carries the writer's version cursor, so a write that
/// arrived after someone else already advanced the cell is answered with the
/// version it missed instead of overwriting it.
#[cfg(test)]
mod tests {
    use super::super::merge::{CellKey, CellState};
    use super::super::{stage, WriteOutcome};

    #[test]
    fn a_socket_edit_under_an_old_cursor_is_reported_stale() {
        let cell = CellKey::new(0, 1, 2);
        let mut state = CellState::new();
        assert!(stage(&mut state, "alice", cell, Some("v".into()), 9, Some(0)).is_applied());
        match stage(&mut state, "bob", cell, Some("stale".into()), 10, Some(3)) {
            WriteOutcome::Stale(stale) => {
                assert_eq!(stale.current_seq, 9);
                assert_eq!(stale.current_actor, "alice");
                assert_eq!(stale.current_value.as_deref(), Some("v"));
            }
            WriteOutcome::Applied(_) => panic!("an edit under an old cursor must be rejected"),
        }
        // Re-sending the exact revision must not win twice either.
        match stage(&mut state, "alice", cell, Some("v".into()), 9, Some(9)) {
            WriteOutcome::Stale(_) => {}
            WriteOutcome::Applied(_) => panic!("the same revision must not win twice"),
        }
    }
}
