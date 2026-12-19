//! Pivot worksheet deletion with rollback-safe persistence (#4216).

use super::commit::{outcome_from_sheet, persist_commit, CommitOutcome};
use super::commit_support::{failure, find_pivot_destination, parse_destination};
use super::resolve::PivotFailure;
use crate::state::SheetState;
use crate::types::{
    PivotRequest, PivotSource, PivotSourceStatus, PivotTable, Spreadsheet,
};
use botsheet_core::sessions::SheetSession;
use axum::http::StatusCode;
use chrono::Utc;
use std::sync::Arc;

fn find_delete_target(sheet: &Spreadsheet, req: &PivotRequest) -> Option<usize> {
    let destination = parse_destination(req);
    if let Some(index) = find_pivot_destination(sheet, req, &destination) {
        return Some(index);
    }
    if let Some(index) = req.worksheet_index {
        if index < sheet.worksheets.len() {
            let name_ok = req
                .worksheet_name
                .as_deref()
                .map(|name| {
                    name.trim().is_empty()
                        || sheet.worksheets[index].name.eq_ignore_ascii_case(name.trim())
                })
                .unwrap_or(true);
            if name_ok {
                return Some(index);
            }
        }
    }
    let wanted = req.name.as_deref().unwrap_or("").trim();
    if !wanted.is_empty() {
        if let Some(index) = sheet
            .worksheets
            .iter()
            .position(|worksheet| worksheet.name.eq_ignore_ascii_case(wanted))
        {
            return Some(index);
        }
        if let Some(index) = sheet.worksheets.iter().position(|worksheet| {
            worksheet
                .pivots
                .as_ref()
                .map(|pivots| pivots.iter().any(|pivot| pivot.name == wanted))
                .unwrap_or(false)
        }) {
            return Some(index);
        }
    }
    None
}

fn detached_pivot(name: &str, index: usize) -> PivotTable {
    PivotTable {
        name: name.to_string(),
        worksheet_index: Some(index),
        worksheet_name: Some(name.to_string()),
        location: None,
        source: PivotSource {
            cache_id: None,
            sheet: None,
            range: None,
            status: PivotSourceStatus::MissingRange,
            cache_definition: false,
            cache_records: false,
            grouped: false,
        },
        fields: Vec::new(),
        parts: Vec::new(),
    }
}

pub(super) async fn delete_pivot(
    state: &Arc<SheetState>,
    user_id: &str,
    session: &Arc<SheetSession>,
    req: &PivotRequest,
) -> Result<CommitOutcome, PivotFailure> {
    let mut sheet_w = session.sheet.write().await;
    let original = sheet_w.clone();
    let target = find_delete_target(&sheet_w, req).ok_or_else(|| {
        failure(
            StatusCode::NOT_FOUND,
            "pivot_destination_missing",
            "The pivot worksheet is no longer available".to_string(),
        )
    })?;
    if sheet_w.worksheets.len() <= 1 {
        return Err(failure(
            StatusCode::CONFLICT,
            "pivot_delete_last_sheet",
            "Cannot delete the only worksheet in the workbook".to_string(),
        ));
    }
    // Deleting a sheet must not invalidate a source that was reordered between
    // the dialog read and this commit.
    if let Some(source_index) = req
        .source
        .as_ref()
        .and_then(|source| source.get("worksheet_index"))
        .and_then(serde_json::Value::as_u64)
        .map(|value| value as usize)
    {
        if source_index == target && !req.pivot_id.trim().is_empty() {
            *sheet_w = original;
            return Err(failure(
                StatusCode::CONFLICT,
                "pivot_source_changed",
                "The selected worksheet is the pivot source".to_string(),
            ));
        }
    }
    let removed = sheet_w.worksheets.remove(target);
    let pivot = removed
        .pivots
        .as_ref()
        .and_then(|pivots| pivots.first().cloned())
        .unwrap_or_else(|| detached_pivot(&removed.name, target));
    let worksheet_name = removed.name.clone();
    sheet_w.updated_at = Utc::now();
    let snapshot = sheet_w.clone();
    drop(sheet_w);
    persist_commit(state, user_id, session, original, snapshot.clone()).await?;
    Ok(outcome_from_sheet(
        &req.pivot_id,
        snapshot,
        target,
        worksheet_name,
        pivot.location.clone().unwrap_or_else(|| "A1".to_string()),
        pivot,
        true,
    ))
}
