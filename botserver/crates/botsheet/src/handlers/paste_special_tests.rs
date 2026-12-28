//! #4836 — Paste Special keeps values, formulas and formats independent.

use super::validation_test_support::*;
use axum::extract::{Extension, State};
use axum::http::StatusCode;
use axum::Json;
use botsheet_core::types::{CellStyle, DataValidationRequest, FormatRequest, PasteRequest};

use crate::handlers::cell_ops::{handle_format_cells, handle_update_cell};
use crate::handlers::grid_ops::handle_paste;

fn paste(
    sheet_id: &str,
    start_row: u32,
    start_col: u32,
    html: &str,
    mode: &str,
) -> PasteRequest {
    PasteRequest {
        sheet_id: sheet_id.to_string(),
        worksheet_index: 0,
        start_row,
        start_col,
        html: html.to_string(),
        mode: mode.to_string(),
    }
}

async fn set_cell(state: &std::sync::Arc<crate::state::SheetState>, sheet_id: &str, row: u32, col: u32, value: &str) {
    handle_update_cell(
        State(state.clone()),
        Some(Extension(alice())),
        Json(cell(sheet_id, 0, row, col, value)),
    )
    .await
    .expect("cell update");
}

async fn set_style(
    state: &std::sync::Arc<crate::state::SheetState>,
    sheet_id: &str,
    row: u32,
    col: u32,
    style: CellStyle,
    format: Option<&str>,
) {
    let Json(reply) = handle_format_cells(
        State(state.clone()),
        Some(Extension(alice())),
        Json(FormatRequest {
            sheet_id: sheet_id.to_string(),
            worksheet_index: 0,
            start_row: row,
            start_col: col,
            end_row: row,
            end_col: col,
            style,
            range: None,
            format: format.map(str::to_string),
        }),
    )
    .await
    .expect("format update");
    assert!(reply.success);
}

#[tokio::test]
async fn formats_mode_updates_presentation_and_keeps_values_and_formulas() {
    let state = state();
    let sheet_id = new_sheet(&state).await;
    set_cell(&state, &sheet_id, 1, 1, "keep me").await;
    set_cell(&state, &sheet_id, 1, 2, "=1+2").await;

    let html = concat!(
        "<table><tr>",
        "<td style=\"font-weight: bold; background-color: #ff0000; color: #112233\">99</td>",
        "<td style=\"font-style: italic; mso-number-format: &quot;0\\.00&quot;\">ignored</td>",
        "</tr></table>"
    );
    let Json(reply) = handle_paste(
        State(state.clone()),
        Some(Extension(alice())),
        Json(paste(&sheet_id, 1, 1, html, "formats")),
    )
    .await
    .expect("formats paste accepted");
    assert!(reply.success);

    let sheet = load(&state, &sheet_id).await;
    let plain = sheet.worksheets[0].data.get("1,1").expect("B2");
    assert_eq!(plain.value.as_deref(), Some("keep me"), "formats keeps the value");
    assert!(plain.formula.is_none());
    let style = plain.style.as_ref().expect("style copied");
    assert_eq!(style.font_weight.as_deref(), Some("bold"));
    assert_eq!(style.background.as_deref(), Some("#ff0000"));
    assert_eq!(style.color.as_deref(), Some("#112233"));

    let formula = sheet.worksheets[0].data.get("1,2").expect("C2");
    assert_eq!(formula.formula.as_deref(), Some("=1+2"), "formats keeps the formula");
    assert_eq!(formula.value.as_deref(), Some("3"));
    assert_eq!(formula.format.as_deref(), Some("0.00"));
    let formula_style = formula.style.as_ref().expect("formula style copied");
    assert_eq!(formula_style.font_style.as_deref(), Some("italic"));
}

#[tokio::test]
async fn values_mode_drops_formulas_and_preserves_destination_formatting() {
    let state = state();
    let sheet_id = new_sheet(&state).await;
    set_style(
        &state,
        &sheet_id,
        1,
        1,
        CellStyle {
            font_weight: Some("bold".to_string()),
            ..CellStyle::default()
        },
        Some("0.00"),
    )
    .await;

    let html = "<table><tr><td data-formula=\"=1+1\" style=\"color: #ff0000\">2</td></tr></table>";
    let Json(reply) = handle_paste(
        State(state.clone()),
        Some(Extension(alice())),
        Json(paste(&sheet_id, 1, 1, html, "values")),
    )
    .await
    .expect("values paste accepted");
    assert!(reply.success);

    let sheet = load(&state, &sheet_id).await;
    let cell = sheet.worksheets[0].data.get("1,1").expect("B2");
    assert_eq!(cell.value.as_deref(), Some("2"));
    assert!(cell.formula.is_none(), "values mode never writes a formula");
    let style = cell.style.as_ref().expect("destination style preserved");
    assert_eq!(style.font_weight.as_deref(), Some("bold"));
    assert_eq!(style.color, None, "source style was not pasted");
    assert_eq!(cell.format.as_deref(), Some("0.00"));
}

#[tokio::test]
async fn formulas_mode_keeps_formulas_and_preserves_destination_formatting() {
    let state = state();
    let sheet_id = new_sheet(&state).await;
    set_style(
        &state,
        &sheet_id,
        1,
        1,
        CellStyle {
            font_weight: Some("bold".to_string()),
            ..CellStyle::default()
        },
        None,
    )
    .await;
    set_style(
        &state,
        &sheet_id,
        1,
        2,
        CellStyle {
            font_style: Some("italic".to_string()),
            ..CellStyle::default()
        },
        None,
    )
    .await;

    let html = concat!(
        "<table><tr>",
        "<td data-formula=\"=1+1\" style=\"background-color: #ff0000\">2</td>",
        "<td>7</td>",
        "</tr></table>"
    );
    let Json(reply) = handle_paste(
        State(state.clone()),
        Some(Extension(alice())),
        Json(paste(&sheet_id, 1, 1, html, "formulas")),
    )
    .await
    .expect("formulas paste accepted");
    assert!(reply.success);

    let sheet = load(&state, &sheet_id).await;
    let formula = sheet.worksheets[0].data.get("1,1").expect("B2");
    assert_eq!(formula.formula.as_deref(), Some("=1+1"));
    assert_eq!(formula.value.as_deref(), Some("2"));
    let style = formula.style.as_ref().expect("destination style preserved");
    assert_eq!(style.font_weight.as_deref(), Some("bold"));
    assert_eq!(style.background, None, "formulas mode drops source formatting");

    let literal = sheet.worksheets[0].data.get("1,2").expect("C2");
    assert_eq!(literal.value.as_deref(), Some("7"));
    assert!(literal.formula.is_none());
    assert_eq!(
        literal.style.as_ref().and_then(|style| style.font_style.as_deref()),
        Some("italic")
    );
}

#[tokio::test]
async fn formats_mode_validates_nothing_but_values_and_formulas_modes_still_validate() {
    let state = state();
    let sheet_id = new_sheet(&state).await;
    set_cell(&state, &sheet_id, 1, 1, "Open").await;
    apply_validation(
        &state,
        DataValidationRequest {
            sheet_id: sheet_id.clone(),
            ..list_rule("B2")
        },
    )
    .await
    .expect("list rule");

    let formatted = handle_paste(
        State(state.clone()),
        Some(Extension(alice())),
        Json(paste(
            &sheet_id,
            1,
            1,
            "<table><tr><td style=\"font-weight: bold\">Pending</td></tr></table>",
            "formats",
        )),
    )
    .await
    .expect("formats paste skips value validation");
    assert!(formatted.0.success);
    let sheet = load(&state, &sheet_id).await;
    let cell = sheet.worksheets[0].data.get("1,1").expect("B2");
    assert_eq!(cell.value.as_deref(), Some("Open"));
    assert_eq!(
        cell.style.as_ref().and_then(|style| style.font_weight.as_deref()),
        Some("bold")
    );

    for mode in ["values", "formulas", "all"] {
        let refused = handle_paste(
            State(state.clone()),
            Some(Extension(alice())),
            Json(paste(
                &sheet_id,
                1,
                1,
                "<table><tr><td>Pending</td></tr></table>",
                mode,
            )),
        )
        .await;
        let Err((status, Json(body))) = refused else {
            panic!("{mode} paste must enforce validation");
        };
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["code"], "sheet_validation_failed");
        assert_eq!(body["reason"], "not_in_list");
    }
}

#[tokio::test]
async fn unsupported_mode_is_refused_without_writing() {
    let state = state();
    let sheet_id = new_sheet(&state).await;
    let Err((status, Json(body))) = handle_paste(
        State(state.clone()),
        Some(Extension(alice())),
        Json(paste(
            &sheet_id,
            0,
            0,
            "<table><tr><td>x</td></tr></table>",
            "mystery",
        )),
    )
    .await
    else {
        panic!("unknown mode must be refused");
    };
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body["error"].as_str().unwrap_or("").contains("Unsupported paste mode"));
    let sheet = load(&state, &sheet_id).await;
    assert!(sheet.worksheets[0].data.get("0,0").is_none());
}

#[path = "paste_special_fixture_tests.rs"]
mod fixture_tests;
