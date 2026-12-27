//! Issue #4836 end-to-end fixture: B1 formula/format copied to B2.
use super::*;

const B1_SOURCE_HTML: &str = concat!(
    "<table data-gb-paste-special=\"1\" data-gb-source-start-row=\"0\" ",
    "data-gb-source-start-col=\"1\"><tbody><tr>",
    "<td style=\"font-weight: bold\" data-formula=\"=A1*2\">10</td>",
    "</tr></tbody></table>"
);

async fn seed_issue_fixture(
    state: &std::sync::Arc<crate::state::SheetState>,
    sheet_id: &str,
) {
    set_cell(state, sheet_id, 0, 0, "5").await;
    set_cell(state, sheet_id, 0, 1, "=A1*2").await;
    set_cell(state, sheet_id, 1, 0, "9").await;
    set_cell(state, sheet_id, 1, 1, "99").await;
    set_style(
        state,
        sheet_id,
        0,
        1,
        CellStyle {
            font_weight: Some("bold".to_string()),
            ..CellStyle::default()
        },
        None,
    )
    .await;
    set_style(
        state,
        sheet_id,
        1,
        1,
        CellStyle {
            font_style: Some("italic".to_string()),
            ..CellStyle::default()
        },
        None,
    )
    .await;
}

#[tokio::test]
async fn issue_fixture_values_mode_pastes_number_keeps_italic_and_clears_formula() {
    let state = state();
    let sheet_id = new_sheet(&state).await;
    seed_issue_fixture(&state, &sheet_id).await;

    let Json(reply) = handle_paste(
        State(state.clone()),
        Some(Extension(alice())),
        Json(paste(&sheet_id, 1, 1, B1_SOURCE_HTML, "values")),
    )
    .await
    .expect("values paste accepted");
    assert!(reply.success);

    let sheet = load(&state, &sheet_id).await;
    let cell = sheet.worksheets[0].data.get("1,1").expect("B2");
    assert_eq!(cell.value.as_deref(), Some("10"));
    assert!(cell.formula.is_none());
    assert!(
        matches!(cell.typed, Some(botsheet_core::engine::CellValue::Number(n)) if (n - 10.0).abs() < 1e-9),
        "values mode restores a numeric typed value, got {:?}",
        cell.typed
    );
    let style = cell.style.as_ref().expect("destination italic preserved");
    assert_eq!(style.font_style.as_deref(), Some("italic"));
    assert_eq!(style.font_weight, None, "source bold is not applied");

    // A destination formula is cleared, not kept or evaluated, by values mode.
    set_cell(&state, &sheet_id, 1, 1, "=A1+1").await;
    let Json(reply) = handle_paste(
        State(state.clone()),
        Some(Extension(alice())),
        Json(paste(&sheet_id, 1, 1, B1_SOURCE_HTML, "values")),
    )
    .await
    .expect("second values paste accepted");
    assert!(reply.success);
    let sheet = load(&state, &sheet_id).await;
    let cell = sheet.worksheets[0].data.get("1,1").expect("B2");
    assert!(cell.formula.is_none(), "previous destination formula cleared");
    assert_eq!(cell.value.as_deref(), Some("10"));
    assert!(matches!(
        cell.typed,
        Some(botsheet_core::engine::CellValue::Number(n)) if (n - 10.0).abs() < 1e-9
    ));
}

#[tokio::test]
async fn issue_fixture_formats_mode_keeps_value_and_applies_bold() {
    let state = state();
    let sheet_id = new_sheet(&state).await;
    seed_issue_fixture(&state, &sheet_id).await;

    let Json(reply) = handle_paste(
        State(state.clone()),
        Some(Extension(alice())),
        Json(paste(&sheet_id, 1, 1, B1_SOURCE_HTML, "formats")),
    )
    .await
    .expect("formats paste accepted");
    assert!(reply.success);

    let sheet = load(&state, &sheet_id).await;
    let cell = sheet.worksheets[0].data.get("1,1").expect("B2");
    assert_eq!(cell.value.as_deref(), Some("99"));
    assert!(cell.formula.is_none());
    let style = cell.style.as_ref().expect("source style applied");
    assert_eq!(style.font_weight.as_deref(), Some("bold"));
    assert_eq!(style.font_style, None, "formats replaces destination style");
}

#[tokio::test]
async fn issue_fixture_all_mode_translates_formula_and_recalculates() {
    let state = state();
    let sheet_id = new_sheet(&state).await;
    seed_issue_fixture(&state, &sheet_id).await;

    let Json(reply) = handle_paste(
        State(state.clone()),
        Some(Extension(alice())),
        Json(paste(&sheet_id, 1, 1, B1_SOURCE_HTML, "all")),
    )
    .await
    .expect("all paste accepted");
    assert!(reply.success);

    let sheet = load(&state, &sheet_id).await;
    let cell = sheet.worksheets[0].data.get("1,1").expect("B2");
    assert_eq!(cell.formula.as_deref(), Some("=A2*2"));
    assert_eq!(cell.value.as_deref(), Some("18"));
    assert!(matches!(
        cell.typed,
        Some(botsheet_core::engine::CellValue::Number(n)) if (n - 18.0).abs() < 1e-9
    ));
    let style = cell.style.as_ref().expect("source style applied");
    assert_eq!(style.font_weight.as_deref(), Some("bold"));
    assert_eq!(style.font_style, None, "all replaces destination style");
}

#[tokio::test]
async fn issue_fixture_values_mode_keeps_literal_formula_text_as_text() {
    let state = state();
    let sheet_id = new_sheet(&state).await;
    set_cell(&state, &sheet_id, 1, 1, "keep").await;
    set_style(
        &state,
        &sheet_id,
        1,
        1,
        CellStyle {
            font_style: Some("italic".to_string()),
            ..CellStyle::default()
        },
        None,
    )
    .await;

    let Json(reply) = handle_paste(
        State(state.clone()),
        Some(Extension(alice())),
        Json(paste(
            &sheet_id,
            1,
            1,
            "<table><tr><td>=1+1</td></tr></table>",
            "values",
        )),
    )
    .await
    .expect("literal values paste accepted");
    assert!(reply.success);

    let sheet = load(&state, &sheet_id).await;
    let cell = sheet.worksheets[0].data.get("1,1").expect("B2");
    assert_eq!(cell.value.as_deref(), Some("=1+1"));
    assert!(cell.formula.is_none());
    assert!(
        matches!(cell.typed, Some(botsheet_core::engine::CellValue::Text(ref text)) if text == "=1+1"),
        "literal formula-looking text stays text, got {:?}",
        cell.typed
    );
    assert_eq!(
        cell.style.as_ref().and_then(|style| style.font_style.as_deref()),
        Some("italic")
    );
}
