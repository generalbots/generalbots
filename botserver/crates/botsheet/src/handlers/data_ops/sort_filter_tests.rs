//! #4835 — offline regression for sheet sort dependents, reference following,
//! protection, recalculation, undo and the shared sort key order.

use std::collections::HashMap;
use std::sync::Arc;

use axum::extract::{Extension, State};
use axum::http::StatusCode;
use axum::Json;
use botsheet_core::dependency_graph::DepGraph;
use botsheet_core::engine::CellValue;
use botsheet_core::sort_plan::{SortKey, SortMode};
use botsheet_core::types::requests::SortRequest;
use botsheet_core::types::{CellData, SheetProtection, Spreadsheet, Worksheet};
use chrono::Utc;

use super::handle_sort_range;
use crate::auth::SheetUser;
use crate::collaboration::undo_sheet_for_test;
use crate::handlers::cascade::recalc_after_edit;
use crate::state::SheetState;
use botsheet_core::sessions::SessionStore;

fn text_cell(value: &str) -> CellData {
    CellData {
        value: Some(value.to_string()),
        typed: Some(CellValue::parse(value)),
        formula: None,
        style: None,
        format: None,
        note: None,
        locked: None,
        has_comment: None,
        array_formula_id: None,
    }
}

fn formula_cell(formula: &str) -> CellData {
    CellData {
        value: None,
        typed: None,
        formula: Some(formula.to_string()),
        style: None,
        format: None,
        note: None,
        locked: None,
        has_comment: None,
        array_formula_id: None,
    }
}

fn worksheet(name: &str, cells: &[(&str, CellData)]) -> Worksheet {
    let mut data = HashMap::new();
    for (key, cell) in cells {
        data.insert((*key).to_string(), cell.clone());
    }
    Worksheet {
        name: name.to_string(),
        data,
        ..Worksheet::default()
    }
}

fn fixture_sheet(id: &str) -> Spreadsheet {
    let now = Utc::now();
    Spreadsheet {
        id: id.to_string(),
        name: "4835 fixture".to_string(),
        owner_id: "u-owner".to_string(),
        worksheets: vec![
            worksheet(
                "Data",
                &[
                    ("1,0", text_cell("Z")),
                    ("1,1", text_cell("10")),
                    ("1,2", formula_cell("=B2*2")),
                    ("2,0", text_cell("A")),
                    ("2,1", text_cell("30")),
                    ("2,2", formula_cell("=B3*2")),
                    ("0,4", formula_cell("=B2")),
                    ("1,4", formula_cell("=SUM(B2:B3)")),
                ],
            ),
            worksheet("Summary", &[("0,0", formula_cell("=Data!B2"))]),
        ],
        created_at: now,
        updated_at: now,
        named_ranges: None,
        external_links: None,
        source_bucket: None,
        source_path: None,
        source_bytes: None,
        acl: HashMap::new(),
    }
}

fn owner() -> SheetUser {
    SheetUser::verified("u-owner", "Owner")
}

fn state_with(sheet: Spreadsheet) -> Arc<SheetState> {
    let id = sheet.id.clone();
    let state = Arc::new(SheetState {
        drive: None,
        on_save: None,
        sessions: SessionStore::default(),
        metrics_collector: Arc::new(botcore::shared::analytics::MetricsCollector::new()),
    });
    state.sessions.insert("u-owner", &id, sheet);
    state
}

fn request(sheet_id: &str, follow_references: bool) -> SortRequest {
    SortRequest {
        sheet_id: sheet_id.to_string(),
        worksheet_index: 0,
        start_row: 1,
        start_col: 0,
        end_row: 2,
        end_col: 2,
        sort_col: 0,
        ascending: true,
        follow_references,
    }
}

async fn sort_only(state: &Arc<SheetState>, follow: bool) {
    let response = handle_sort_range(
        State(Arc::clone(state)),
        Some(Extension(owner())),
        Json(request("sheet-4835", follow)),
    )
    .await
    .expect("sort succeeds");
    assert!(response.0.success);
}

async fn sort_and_read(state: &Arc<SheetState>, follow: bool) -> Spreadsheet {
    sort_only(state, follow).await;
    let session = state
        .sessions
        .get_or_load(state.as_ref(), "u-owner", "sheet-4835")
        .await
        .expect("session loads");
    let sheet = session.sheet.read().await.clone();
    sheet
}

fn cell_text(sheet: &Spreadsheet, ws: usize, row: u32, col: u32) -> (Option<String>, Option<String>) {
    let key = format!("{row},{col}");
    let cell = sheet.worksheets[ws].data.get(&key);
    (
        cell.and_then(|cell| cell.value.clone()),
        cell.and_then(|cell| cell.formula.clone()),
    )
}

fn assert_number(sheet: &Spreadsheet, ws: usize, row: u32, col: u32, expected: &str) {
    let (value, _) = cell_text(sheet, ws, row, col);
    let parsed = value
        .as_deref()
        .and_then(|value| value.parse::<f64>().ok())
        .unwrap_or(f64::NAN);
    let expected = expected.parse::<f64>().unwrap_or(f64::NAN);
    assert!(
        (parsed - expected).abs() < 1e-9,
        "cell {ws}:{row},{col} expected {expected}, got {value:?}"
    );
}

#[tokio::test]
async fn sort_recalculates_moved_formulas_and_external_dependents() {
    let state = state_with(fixture_sheet("sheet-4835"));
    let sorted = sort_and_read(&state, false).await;
    assert_eq!(cell_text(&sorted, 0, 1, 0).0.as_deref(), Some("A"));
    assert_eq!(cell_text(&sorted, 0, 2, 0).0.as_deref(), Some("Z"));
    assert_eq!(cell_text(&sorted, 0, 1, 2).1.as_deref(), Some("=B2*2"));
    assert_eq!(cell_text(&sorted, 0, 2, 2).1.as_deref(), Some("=B3*2"));
    assert_number(&sorted, 0, 1, 2, "60");
    assert_number(&sorted, 0, 2, 2, "20");
    assert_eq!(cell_text(&sorted, 0, 0, 4).1.as_deref(), Some("=B2"));
    assert_eq!(cell_text(&sorted, 1, 0, 0).1.as_deref(), Some("=Data!B2"));
    assert_eq!(
        cell_text(&sorted, 0, 1, 4).1.as_deref(),
        Some("=SUM(B2:B3)")
    );
    assert_number(&sorted, 0, 0, 4, "30");
    assert_number(&sorted, 1, 0, 0, "30");
    assert_number(&sorted, 0, 1, 4, "40");
}

#[tokio::test]
async fn sort_follow_mode_rewrites_external_references_to_moved_records() {
    let state = state_with(fixture_sheet("sheet-4835"));
    let sorted = sort_and_read(&state, true).await;
    assert_eq!(cell_text(&sorted, 0, 1, 2).1.as_deref(), Some("=B2*2"));
    assert_eq!(cell_text(&sorted, 0, 2, 2).1.as_deref(), Some("=B3*2"));
    assert_number(&sorted, 0, 1, 2, "60");
    assert_number(&sorted, 0, 2, 2, "20");
    assert_eq!(cell_text(&sorted, 0, 0, 4).1.as_deref(), Some("=B3"));
    assert_eq!(cell_text(&sorted, 1, 0, 0).1.as_deref(), Some("=Data!B3"));
    assert_eq!(
        cell_text(&sorted, 0, 1, 4).1.as_deref(),
        Some("=SUM(B2:B3)")
    );
    assert_number(&sorted, 0, 0, 4, "10");
    assert_number(&sorted, 1, 0, 0, "10");
    assert_number(&sorted, 0, 1, 4, "40");
}

#[tokio::test]
async fn editing_b3_after_sort_recalculates_correct_consumers() {
    let state = state_with(fixture_sheet("sheet-4835"));
    sort_only(&state, true).await;
    let session = state
        .sessions
        .get_or_load(state.as_ref(), "u-owner", "sheet-4835")
        .await
        .expect("session loads");
    {
        let mut sheet = session.sheet.write().await;
        let cell = sheet.worksheets[0]
            .data
            .entry("2,1".to_string())
            .or_default();
        cell.value = Some("15".to_string());
        cell.typed = Some(CellValue::parse("15"));
        cell.formula = None;
        let mut graphs = match session.dep_graphs.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        if graphs.len() != sheet.worksheets.len() {
            *graphs = sheet.worksheets.iter().map(DepGraph::build).collect();
        }
        let mut workbook = session.lock_workbook_graph(&sheet.worksheets);
        recalc_after_edit(
            &mut sheet.worksheets,
            &mut graphs,
            0,
            &[(2, 1)],
            100,
            workbook.as_mut(),
        );
    }
    let sheet = session.sheet.read().await;
    assert_number(&sheet, 0, 2, 2, "30");
    assert_number(&sheet, 0, 1, 4, "45");
    assert_number(&sheet, 0, 0, 4, "10");
    assert_number(&sheet, 1, 0, 0, "10");
}

#[tokio::test]
async fn sort_follow_mode_refuses_partial_ranges_without_mutating() {
    let mut sheet = fixture_sheet("sheet-4835");
    sheet.worksheets[1].data.insert(
        "0,0".to_string(),
        formula_cell("=SUM(Data!B3:B4)"),
    );
    let state = state_with(sheet);
    let error = handle_sort_range(
        State(Arc::clone(&state)),
        Some(Extension(owner())),
        Json(request("sheet-4835", true)),
    )
    .await
    .expect_err("partial range refused");
    assert_eq!(error.0, StatusCode::BAD_REQUEST);
    assert_eq!(error.1.0["code"].as_str(), Some("partial-range"));
    let session = state
        .sessions
        .get_or_load(state.as_ref(), "u-owner", "sheet-4835")
        .await
        .expect("session loads");
    let current = session.sheet.read().await;
    assert_eq!(cell_text(&current, 0, 1, 0).0.as_deref(), Some("Z"));
    assert_eq!(cell_text(&current, 0, 2, 0).0.as_deref(), Some("A"));
}

#[tokio::test]
async fn sort_refuses_protected_targets_without_mutating() {
    let mut sheet = fixture_sheet("sheet-4835");
    sheet.worksheets[0].protection = Some(SheetProtection {
        protected: true,
        ..SheetProtection::default()
    });
    let state = state_with(sheet);
    let error = handle_sort_range(
        State(Arc::clone(&state)),
        Some(Extension(owner())),
        Json(request("sheet-4835", false)),
    )
    .await
    .expect_err("protected target refused");
    assert_eq!(error.0, StatusCode::FORBIDDEN);
    let session = state
        .sessions
        .get_or_load(state.as_ref(), "u-owner", "sheet-4835")
        .await
        .expect("session loads");
    let current = session.sheet.read().await;
    assert_eq!(cell_text(&current, 0, 1, 0).0.as_deref(), Some("Z"));
}

#[tokio::test]
async fn sort_is_one_undoable_change() {
    let state = state_with(fixture_sheet("sheet-4835"));
    sort_only(&state, true).await;
    let broadcasts = undo_sheet_for_test(&state, "sheet-4835", "u-owner").await;
    assert!(!broadcasts.is_empty(), "undo must write the inverse cells");
    let session = state
        .sessions
        .get_or_load(state.as_ref(), "u-owner", "sheet-4835")
        .await
        .expect("session loads");
    let restored = session.sheet.read().await;
    assert_eq!(cell_text(&restored, 0, 1, 0).0.as_deref(), Some("Z"));
    assert_eq!(cell_text(&restored, 0, 2, 0).0.as_deref(), Some("A"));
    assert_eq!(cell_text(&restored, 0, 1, 1).0.as_deref(), Some("10"));
    assert_eq!(cell_text(&restored, 0, 2, 1).0.as_deref(), Some("30"));
    assert_eq!(cell_text(&restored, 0, 1, 2).1.as_deref(), Some("=B2*2"));
    assert_eq!(cell_text(&restored, 0, 2, 2).1.as_deref(), Some("=B3*2"));
    assert_eq!(cell_text(&restored, 0, 0, 4).1.as_deref(), Some("=B2"));
    assert_eq!(cell_text(&restored, 1, 0, 0).1.as_deref(), Some("=Data!B2"));
    assert_number(&restored, 0, 1, 2, "20");
    assert_number(&restored, 0, 2, 2, "60");
    assert_number(&restored, 0, 0, 4, "10");
    assert_number(&restored, 1, 0, 0, "10");
    assert_number(&restored, 0, 1, 4, "40");
}

#[test]
fn mixed_numbers_and_text_follow_one_total_order() {
    let rows = vec![
        ("10", Some(10.0)),
        ("2", None),
        ("2", Some(2.0)),
        ("10", None),
        ("007", None),
        ("apple", None),
        ("1", Some(1.0)),
        ("2", None),
        ("banana", None),
        ("", None),
        ("10", Some(10.0)),
        ("010", None),
        ("2", Some(2.0)),
    ];
    let mut sorted = rows.clone();
    sorted.sort_by(|a, b| {
        SortKey::from_parts(a.1, a.0).compare(&SortKey::from_parts(b.1, b.0))
    });
    let values: Vec<&str> = sorted.iter().map(|(text, _)| *text).collect();
    assert_eq!(
        values,
        vec![
            "1", "2", "2", "10", "10", "2", "2", "007", "010", "10", "apple", "banana", ""
        ]
    );
    let mut descending = sorted.clone();
    descending.reverse();
    let mut reverse_sorted = rows;
    reverse_sorted.sort_by(|a, b| {
        SortKey::from_parts(b.1, b.0).compare(&SortKey::from_parts(a.1, a.0))
    });
    let reverse_values: Vec<&str> = reverse_sorted.iter().map(|(text, _)| *text).collect();
    let descending_values: Vec<&str> = descending.iter().map(|(text, _)| *text).collect();
    assert_eq!(reverse_values, descending_values);
}

#[test]
fn mode_and_key_parsing_are_explicit() {
    assert_eq!(SortMode::parse("address"), Some(SortMode::Address));
    assert_eq!(SortMode::parse("follow"), Some(SortMode::FollowRecords));
    assert_eq!(SortMode::parse("other"), None);
    assert_eq!(SortMode::FollowRecords.as_str(), "follow");
}
