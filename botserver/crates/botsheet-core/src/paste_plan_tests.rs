//! #4836 — shared paste decoder/planner regressions (native side).

use crate::paste_formula::translate_formula;
use crate::paste_plan::{
    cell_address, plan_rectangular_paste, FieldPlan, PasteCell, PasteMode, PastePlanRequest,
    PasteRefusal, MAX_PASTE_CELLS, MAX_TABULAR_TEXT_BYTES,
};
use crate::paste_plan_codec::{
    decode_decode_response, decode_plan_response, encode_decode_request, encode_plan_request,
    process_paste_text, DecodeOutcome, PlanOutcome,
};
use crate::paste_text::decode_tabular_text;

#[test]
fn independent_fields() {
    let fields = |mode: PasteMode| {
        let f = mode.fields();
        (f.value, f.formula, f.style)
    };
    assert_eq!(fields(PasteMode::Values), (true, false, false));
    assert_eq!(fields(PasteMode::ValuesFormats), (true, false, true));
    assert_eq!(fields(PasteMode::Formulas), (true, true, false));
    assert_eq!(fields(PasteMode::FormulasFormats), (true, true, true));
    assert_eq!(fields(PasteMode::Formats), (false, false, true));
    assert_eq!(fields(PasteMode::All), (true, true, true));
}

#[test]
fn decoder_preserves_empty_middle_trailing_tab_and_crlf() {
    let grid = decode_tabular_text("a\t\tb\r\nc\t").expect("decode");
    assert_eq!(grid.rows, vec![vec!["a", "", "b"], vec!["c", ""]]);
    assert_eq!(grid.row_widths(), vec![3, 2]);
    assert_eq!(grid.row_count(), 2);
    assert_eq!(grid.col_count(), 3);

    let trailing_line = decode_tabular_text("x\ty\n").expect("decode");
    assert_eq!(trailing_line.rows, vec![vec!["x", "y"]]);

    let quoted = decode_tabular_text("\"a\tb\"\tc").expect("decode");
    assert_eq!(quoted.rows, vec![vec!["a\tb", "c"]]);

    let csv = decode_tabular_text("a,,b\r\nc,").expect("decode");
    assert_eq!(csv.rows, vec![vec!["a", "", "b"], vec!["c", ""]]);
}

#[test]
fn plan_fixture_modes_select_fields_independently() {
    let cell = PasteCell {
        row_offset: 0,
        col_offset: 0,
        value: "10".to_string(),
        formula: Some("=A1*2".to_string()),
        style: Some("{\"font_weight\":\"bold\"}".to_string()),
    };
    let base = |mode| PastePlanRequest {
        mode,
        source_start_row: 0,
        source_start_col: 1,
        dest_start_row: 1,
        dest_start_col: 1,
        rows: 1,
        cols: 1,
        cells: vec![cell.clone()],
    };

    let values = plan_rectangular_paste(&base(PasteMode::Values)).expect("values");
    assert_eq!(values.cells[0].address, "B2");
    assert_eq!(values.cells[0].value, FieldPlan::Replace("10".to_string()));
    assert_eq!(values.cells[0].formula, FieldPlan::Clear);
    assert_eq!(values.cells[0].style, FieldPlan::Keep);

    let formats = plan_rectangular_paste(&base(PasteMode::Formats)).expect("formats");
    assert_eq!(formats.cells[0].value, FieldPlan::Keep);
    assert_eq!(formats.cells[0].formula, FieldPlan::Keep);
    assert_eq!(
        formats.cells[0].style,
        FieldPlan::Replace("{\"font_weight\":\"bold\"}".to_string())
    );

    let formulas = plan_rectangular_paste(&base(PasteMode::Formulas)).expect("formulas");
    assert_eq!(formulas.cells[0].value, FieldPlan::Replace("10".to_string()));
    assert_eq!(
        formulas.cells[0].formula,
        FieldPlan::Replace("=A2*2".to_string())
    );
    assert_eq!(formulas.cells[0].style, FieldPlan::Keep);

    let all = plan_rectangular_paste(&base(PasteMode::All)).expect("all");
    assert_eq!(all.cells[0].value, FieldPlan::Replace("10".to_string()));
    assert_eq!(
        all.cells[0].formula,
        FieldPlan::Replace("=A2*2".to_string())
    );
    assert_eq!(
        all.cells[0].style,
        FieldPlan::Replace("{\"font_weight\":\"bold\"}".to_string())
    );
}

#[test]
fn literal_formula_text_is_never_inferred_in_values_mode() {
    let request = PastePlanRequest {
        mode: PasteMode::Values,
        source_start_row: 0,
        source_start_col: 0,
        dest_start_row: 2,
        dest_start_col: 0,
        rows: 1,
        cols: 1,
        cells: vec![PasteCell {
            row_offset: 0,
            col_offset: 0,
            value: "=1+1".to_string(),
            formula: None,
            style: None,
        }],
    };
    let plan = plan_rectangular_paste(&request).expect("plan");
    assert_eq!(plan.cells[0].value, FieldPlan::Replace("=1+1".to_string()));
    assert_eq!(plan.cells[0].formula, FieldPlan::Clear);
    assert_eq!(plan.cells[0].style, FieldPlan::Keep);
}

#[test]
fn mixed_anchors_translate_relative_components_only() {
    assert_eq!(
        translate_formula("=$A1+A$1+$A$1+SUM(A1:B2)", 1, 1),
        "=$A2+B$1+$A$1+SUM(B2:C3)"
    );
    assert_eq!(translate_formula("=\"A1\"&A1", 2, 1), "=\"A1\"&B3");
    assert_eq!(translate_formula("=LOG10(A1)", 1, 0), "=LOG10(A2)");
}

#[test]
fn unknown_mode_over_budget_and_bounds_are_refused() {
    let refusal = PasteMode::parse("bogus").expect_err("unknown mode");
    assert_eq!(refusal.code(), "unknown-mode");
    assert_eq!(PasteMode::parse("").expect("default"), PasteMode::All);
    assert_eq!(PasteMode::parse("formulas").expect("formulas"), PasteMode::Formulas);
    assert_eq!(
        PasteMode::parse("values+formats").expect("values+formats"),
        PasteMode::ValuesFormats
    );
    assert_eq!(
        PasteMode::parse("formulas+formats").expect("formulas+formats"),
        PasteMode::FormulasFormats
    );

    let over = PastePlanRequest {
        mode: PasteMode::Values,
        source_start_row: 0,
        source_start_col: 0,
        dest_start_row: 0,
        dest_start_col: 0,
        rows: 101,
        cols: 100,
        cells: Vec::new(),
    };
    let refusal = plan_rectangular_paste(&over).expect_err("over budget");
    assert_eq!(refusal.code(), "over-budget");
    assert!(matches!(
        refusal,
        PasteRefusal::OverBudget { cells, maximum } if cells == 10_100 && maximum == MAX_PASTE_CELLS
    ));

    let out = PastePlanRequest {
        mode: PasteMode::All,
        source_start_row: 0,
        source_start_col: 0,
        dest_start_row: crate::paste_plan::MAX_GRID_ROWS,
        dest_start_col: 0,
        rows: 1,
        cols: 1,
        cells: Vec::new(),
    };
    assert_eq!(
        plan_rectangular_paste(&out).expect_err("bounds").code(),
        "out-of-bounds"
    );
    assert_eq!(cell_address(1, 1), "B2");

    let huge = "a".repeat(MAX_TABULAR_TEXT_BYTES + 1);
    assert_eq!(
        decode_tabular_text(&huge).expect_err("too large").code(),
        "too-large"
    );
}

#[test]
fn codec_round_trip_matches_native_plan_and_decode() {
    let request = PastePlanRequest {
        mode: PasteMode::All,
        source_start_row: 0,
        source_start_col: 1,
        dest_start_row: 1,
        dest_start_col: 1,
        rows: 2,
        cols: 2,
        cells: vec![
            PasteCell {
                row_offset: 0,
                col_offset: 0,
                value: "10".to_string(),
                formula: Some("=A1*2".to_string()),
                style: Some("{\"font_weight\":\"bold\"}".to_string()),
            },
            PasteCell {
                row_offset: 1,
                col_offset: 1,
                value: "=1+1".to_string(),
                formula: None,
                style: None,
            },
        ],
    };
    let expected = plan_rectangular_paste(&request).expect("native plan");
    let encoded = encode_plan_request(&request);
    let response = process_paste_text(&encoded).expect("process");
    assert_eq!(response, process_paste_text(&encoded).expect("deterministic"));
    let outcome = decode_plan_response(&response).expect("decode response");
    assert_eq!(outcome, PlanOutcome::Plan(expected));

    let text = "a\t\tb\r\nc\t";
    let expected_grid = decode_tabular_text(text).expect("native decode");
    let encoded_text = encode_decode_request(text);
    let response = process_paste_text(&encoded_text).expect("process decode");
    let outcome = decode_decode_response(&response).expect("decode response");
    assert_eq!(outcome, DecodeOutcome::Grid(expected_grid));

    let bogus = encoded.replace("META\tall", "META\tbogus");
    match decode_plan_response(&process_paste_text(&bogus).expect("process bogus")) {
        Ok(PlanOutcome::Refused { code, .. }) => assert_eq!(code, "unknown-mode"),
        other => panic!("expected unknown-mode refusal, got {other:?}"),
    }
    let over = encode_plan_request(&PastePlanRequest {
        mode: PasteMode::Values,
        source_start_row: 0,
        source_start_col: 0,
        dest_start_row: 0,
        dest_start_col: 0,
        rows: 101,
        cols: 100,
        cells: Vec::new(),
    });
    match decode_plan_response(&process_paste_text(&over).expect("process over")) {
        Ok(PlanOutcome::Refused { code, .. }) => assert_eq!(code, "over-budget"),
        other => panic!("expected over-budget refusal, got {other:?}"),
    }
}
