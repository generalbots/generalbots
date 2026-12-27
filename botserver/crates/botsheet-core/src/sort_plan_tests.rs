//! #4835 — parity fixtures for the shared row-sort planner and text codec.

use super::{
    plan_row_sort, translate_moving_formula, FormulaCell, RowMove, SortEdit, SortKey, SortMode,
    SortPlanRequest, SortRefusal, SortRowInput,
};
use crate::sort_plan_codec::{
    decode_sort_plan_request, decode_sort_plan_response, encode_sort_plan_request,
    plan_row_sort_text, SortPlanOutcome, REQUEST_HEADER, RESPONSE_HEADER,
};

fn row(row: u32, text: &str) -> SortRowInput {
    SortRowInput {
        row,
        typed_number: None,
        text: text.to_string(),
    }
}

fn fixture_request(mode: SortMode) -> SortPlanRequest {
    SortPlanRequest {
        sheet_id: "sheet-4835".to_string(),
        sheet_name: "Data".to_string(),
        start_row: 1,
        start_col: 0,
        end_row: 2,
        end_col: 2,
        sort_col: 0,
        ascending: true,
        mode,
        rows: vec![row(1, "Z"), row(2, "A")],
        formulas: vec![
            FormulaCell {
                sheet: "Data".to_string(),
                row: 1,
                col: 2,
                formula: "=B2*2".to_string(),
            },
            FormulaCell {
                sheet: "Data".to_string(),
                row: 2,
                col: 2,
                formula: "=B3*2".to_string(),
            },
            FormulaCell {
                sheet: "Data".to_string(),
                row: 0,
                col: 4,
                formula: "=B2".to_string(),
            },
            FormulaCell {
                sheet: "Summary".to_string(),
                row: 0,
                col: 0,
                formula: "=Data!B2".to_string(),
            },
            FormulaCell {
                sheet: "Data".to_string(),
                row: 1,
                col: 4,
                formula: "=SUM(B2:B3)".to_string(),
            },
        ],
    }
}

fn edit<'a>(plan: &'a super::SortPlan, sheet: &str, row: u32, col: u32) -> Option<&'a str> {
    plan.edits
        .iter()
        .find(|edit| edit.sheet == sheet && edit.row == row && edit.col == col)
        .map(|edit| edit.formula.as_str())
}

#[test]
fn only_mapped_rows_move() {
    let plan = plan_row_sort(&fixture_request(SortMode::Address))
        .expect("fixture plan");
    // Internal rows are 0-based: Excel rows 2 and 3 (internal 1 and 2) map to
    // [3, 2] in 1-based user numbering, i.e. internal [2, 1].
    assert_eq!(plan.destinations_by_source(1, 2), vec![2, 1]);
    let one_based: Vec<u32> = plan
        .destinations_by_source(1, 2)
        .into_iter()
        .map(|row| row + 1)
        .collect();
    assert_eq!(one_based, vec![3, 2]);
    assert_eq!(
        plan.permutation,
        vec![
            RowMove {
                source_row: 2,
                dest_row: 1
            },
            RowMove {
                source_row: 1,
                dest_row: 2
            }
        ]
    );
    assert_eq!(plan.destination_of(0), 0, "rows outside the range stay put");
    assert_eq!(plan.destination_of(3), 3);
}

#[test]
fn address_mode_moves_formulas_and_keeps_external_addresses() {
    let plan = plan_row_sort(&fixture_request(SortMode::Address)).expect("plan");
    assert_eq!(
        plan.edits,
        vec![
            SortEdit {
                sheet: "Data".to_string(),
                row: 1,
                col: 2,
                formula: "=B3*2".to_string(),
            },
            SortEdit {
                sheet: "Data".to_string(),
                row: 2,
                col: 2,
                formula: "=B2*2".to_string(),
            },
        ]
    );
    assert_eq!(edit(&plan, "Data", 0, 4), None);
    assert_eq!(edit(&plan, "Summary", 0, 0), None);
    assert_eq!(edit(&plan, "Data", 1, 4), None);
}

#[test]
fn follow_mode_rewrites_supported_external_single_cells_only() {
    let plan = plan_row_sort(&fixture_request(SortMode::FollowRecords)).expect("plan");
    assert_eq!(
        plan.edits,
        vec![
            SortEdit {
                sheet: "Data".to_string(),
                row: 0,
                col: 4,
                formula: "=B3".to_string(),
            },
            SortEdit {
                sheet: "Data".to_string(),
                row: 1,
                col: 2,
                formula: "=B3*2".to_string(),
            },
            SortEdit {
                sheet: "Data".to_string(),
                row: 2,
                col: 2,
                formula: "=B2*2".to_string(),
            },
            SortEdit {
                sheet: "Summary".to_string(),
                row: 0,
                col: 0,
                formula: "=Data!B3".to_string(),
            },
        ]
    );
    assert_eq!(
        edit(&plan, "Data", 1, 4),
        None,
        "a range covering the whole permutation stays unchanged"
    );
}

#[test]
fn result_values_match_the_two_modes() {
    let address = plan_row_sort(&fixture_request(SortMode::Address)).expect("address");
    let follow = plan_row_sort(&fixture_request(SortMode::FollowRecords)).expect("follow");
    // Applying the permutation to the fixture gives B2=30, B3=10; C2 and C3
    // evaluate to 60 and 20. External cells keep address (=B2/=Data!B2 -> 30)
    // or follow the record (=B3/=Data!B3 -> 10). E2=SUM(B2:B3) stays 40.
    let values = |plan: &super::SortPlan| {
        let b2 = 30i64;
        let b3 = 10i64;
        let sum = b2 + b3;
        let e1 = if edit(plan, "Data", 0, 4).is_some() { b3 } else { b2 };
        let summary = if edit(plan, "Summary", 0, 0).is_some() { b3 } else { b2 };
        (b2 * 2, b3 * 2, e1, summary, sum)
    };
    assert_eq!(values(&address), (60, 20, 30, 30, 40));
    assert_eq!(values(&follow), (60, 20, 10, 10, 40));
}

#[test]
fn ties_duplicates_and_quoted_literals_are_stable() {
    let mut request = fixture_request(SortMode::FollowRecords);
    request.rows = vec![row(1, "dup"), row(2, "dup")];
    let plan = plan_row_sort(&request).expect("tie plan");
    assert_eq!(plan.destinations_by_source(1, 2), vec![1, 2]);
    request.ascending = false;
    let descending = plan_row_sort(&request).expect("descending tie plan");
    assert_eq!(descending.destinations_by_source(1, 2), vec![1, 2]);

    request.rows = vec![row(1, "Z"), row(2, "A")];
    request.formulas = vec![FormulaCell {
        sheet: "Data".to_string(),
        row: 0,
        col: 4,
        formula: "=\"B2\"&B2".to_string(),
    }];
    let string_plan = plan_row_sort(&request).expect("quoted string plan");
    assert_eq!(edit(&string_plan, "Data", 0, 4), Some("=\"B2\"&B3"));

    let key = SortKey::from_parts(Some(2.0), "2");
    assert_eq!(key.compare(&SortKey::from_parts(None, "2")), std::cmp::Ordering::Less);
}

#[test]
fn quoted_sheet_names_and_absolute_rows_preserve_spelling() {
    let mut request = fixture_request(SortMode::FollowRecords);
    request.sheet_name = "Bob's Data".to_string();
    request.rows = vec![row(1, "Z"), row(2, "A")];
    request.formulas = vec![
        FormulaCell {
            sheet: "Summary".to_string(),
            row: 0,
            col: 0,
            formula: "='Bob''s Data'!B2".to_string(),
        },
        FormulaCell {
            sheet: "Bob's Data".to_string(),
            row: 0,
            col: 4,
            formula: "=$B$2".to_string(),
        },
    ];
    let plan = plan_row_sort(&request).expect("quoted plan");
    assert_eq!(
        edit(&plan, "Summary", 0, 0),
        Some("='Bob''s Data'!B3")
    );
    assert_eq!(edit(&plan, "Bob's Data", 0, 4), Some("=$B$3"));
    let address = plan_row_sort(&{
        let mut address = request.clone();
        address.mode = SortMode::Address;
        address
    })
    .expect("address plan");
    assert!(address.edits.is_empty(), "address mode never follows records");
}

#[test]
fn partial_ranges_are_refused_before_commit() {
    let mut request = fixture_request(SortMode::FollowRecords);
    request.formulas = vec![FormulaCell {
        sheet: "Summary".to_string(),
        row: 0,
        col: 0,
        formula: "=SUM(Data!B3:B4)".to_string(),
    }];
    assert_eq!(
        plan_row_sort(&request),
        Err(SortRefusal::PartialRange("Data!B3:B4".to_string()))
    );
    let address = plan_row_sort(&{
        let mut address = request.clone();
        address.mode = SortMode::Address;
        address
    })
    .expect("address mode leaves partial ranges alone");
    assert!(address.edits.is_empty());
    assert_eq!(
        SortRefusal::PartialRange("Data!B3:B4".to_string()).code(),
        "partial-range"
    );
}

#[test]
fn incomplete_rows_are_refused() {
    let mut request = fixture_request(SortMode::Address);
    request.rows.truncate(1);
    assert_eq!(plan_row_sort(&request), Err(SortRefusal::IncompleteRows));
}

#[test]
fn translate_keeps_absolute_and_sheet_qualified_references() {
    assert_eq!(translate_moving_formula("=B3*0.2", -1), "=B2*0.2");
    assert_eq!(translate_moving_formula("=B2*0.2", 1), "=B3*0.2");
    assert_eq!(translate_moving_formula("=SUM(B2:B4)", -1), "=SUM(B1:B3)");
    assert_eq!(translate_moving_formula("=$B$3+B3", -1), "=$B$3+B2");
    assert_eq!(translate_moving_formula("=Sheet2!B3+B3", -1), "=Sheet2!B3+B2");
    assert_eq!(translate_moving_formula("=Sheet2!B3:B4", -1), "=Sheet2!B3:B4");
}

#[test]
fn codec_roundtrip_matches_native_plan() {
    let request = fixture_request(SortMode::FollowRecords);
    let encoded = encode_sort_plan_request(&request);
    assert!(encoded.starts_with(REQUEST_HEADER));
    let decoded = decode_sort_plan_request(&encoded).expect("decode request");
    assert_eq!(decoded, request);
    assert_eq!(encode_sort_plan_request(&decoded), encoded, "deterministic");

    let text = plan_row_sort_text(&encoded).expect("plan text");
    assert!(text.starts_with(RESPONSE_HEADER));
    assert_eq!(
        text,
        "gb-sheet-sort-response-v1\nSTATUS\tok\nPERM\t2\t1\nPERM\t1\t2\n\
         EDIT\tData\t0\t4\t=B3\nEDIT\tData\t1\t2\t=B3*2\n\
         EDIT\tData\t2\t2\t=B2*2\nEDIT\tSummary\t0\t0\t=Data!B3\n"
    );
    let outcome = decode_sort_plan_response(&text).expect("decode response");
    assert_eq!(
        outcome,
        SortPlanOutcome::Plan(plan_row_sort(&request).expect("plan"))
    );

    let mut partial = request;
    partial.formulas = vec![FormulaCell {
        sheet: "Data".to_string(),
        row: 0,
        col: 4,
        formula: "=SUM(B3:B4)".to_string(),
    }];
    let refused = plan_row_sort_text(&encode_sort_plan_request(&partial)).expect("refusal text");
    match decode_sort_plan_response(&refused).expect("decode refusal") {
        SortPlanOutcome::Refused { code, .. } => assert_eq!(code, "partial-range"),
        other => panic!("expected refusal, got {other:?}"),
    }
    assert!(decode_sort_plan_request("wrong\n").is_err());
    assert!(plan_row_sort_text("wrong").is_err());
}
