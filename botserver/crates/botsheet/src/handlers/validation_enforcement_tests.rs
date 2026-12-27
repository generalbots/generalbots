//! #4834 — authoritative cell-validation enforcement on HTTP, paste and
//! preflight endpoints. Exercises the real handlers over an in-memory Drive.

use super::validation_test_support::*;
use axum::extract::{Extension, State};
use axum::http::StatusCode;
use axum::Json;
use botsheet_core::types::{DataValidationRequest, PasteRequest, ValidateCellRequest};

use crate::handlers::cell_ops::handle_update_cell;
use crate::handlers::grid_ops::handle_paste;
use crate::handlers::validation::handle_validate_cell;

#[tokio::test]
async fn http_cell_refuses_invalid_list_value_without_mutating() {
    let state = state();
    let sheet_id = new_sheet(&state).await;
    add_second_sheet(&state, &sheet_id).await;
    apply_validation(
        &state,
        DataValidationRequest {
            sheet_id: sheet_id.clone(),
            ..list_rule("B2:B3")
        },
    )
    .await
    .expect("list rule applied");

    let (seq_before, ops_before) = sequence_and_ops(&state, &sheet_id).await;
    let (status, body) = expect_refusal(
        handle_update_cell(
            State(state.clone()),
            Some(Extension(alice())),
            Json(cell(&sheet_id, 1, 1, 1, "Pending")),
        )
        .await,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["code"], "sheet_validation_failed");
    assert_eq!(body["reason"], "not_in_list");
    assert_eq!(body["worksheet"], "Rules");
    assert_eq!(body["address"], "B2");
    assert_eq!(body["worksheet_index"], 1);
    let (seq_after, ops_after) = sequence_and_ops(&state, &sheet_id).await;
    assert_eq!((seq_before, ops_before), (seq_after, ops_after));
    let sheet = load(&state, &sheet_id).await;
    assert!(sheet.worksheets[1].data.get("1,1").is_none());

    // Accepted list values and endpoints still commit.
    let accepted = handle_update_cell(
        State(state.clone()),
        Some(Extension(alice())),
        Json(cell(&sheet_id, 1, 1, 1, "Open")),
    )
    .await
    .expect("Open accepted");
    assert!(accepted.0.success);
    assert!(accepted.0.seq.is_some());
}

#[tokio::test]
async fn numeric_rule_enforces_bounds_formula_result_and_endpoints() {
    let state = state();
    let sheet_id = new_sheet(&state).await;
    add_second_sheet(&state, &sheet_id).await;
    apply_validation(
        &state,
        DataValidationRequest {
            sheet_id: sheet_id.clone(),
            ..number_rule("C2")
        },
    )
    .await
    .expect("number rule applied");
    for value in ["1", "10"] {
        handle_update_cell(
            State(state.clone()),
            Some(Extension(alice())),
            Json(cell(&sheet_id, 1, 1, 2, value)),
        )
        .await
        .expect("boundary accepted");
    }
    let (status, body) = expect_refusal(
        handle_update_cell(
            State(state.clone()),
            Some(Extension(alice())),
            Json(cell(&sheet_id, 1, 1, 2, "11")),
        )
        .await,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["address"], "C2");
    assert_eq!(body["reason"], "out_of_range");

    let (seq_before, ops_before) = sequence_and_ops(&state, &sheet_id).await;
    let mut formula = cell(&sheet_id, 1, 1, 2, "=5+6");
    formula.formula = Some("=5+6".to_string());
    let (status, body) = expect_refusal(
        handle_update_cell(
            State(state.clone()),
            Some(Extension(alice())),
            Json(formula),
        )
        .await,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["reason"], "out_of_range");
    assert_eq!(body["address"], "C2");
    let (seq_after, ops_after) = sequence_and_ops(&state, &sheet_id).await;
    assert_eq!((seq_before, ops_before), (seq_after, ops_after));
    let sheet = load(&state, &sheet_id).await;
    assert_eq!(
        sheet.worksheets[1].data.get("1,2").and_then(|cell| cell.value.as_deref()),
        Some("10")
    );
    let accepted = handle_update_cell(
        State(state.clone()),
        Some(Extension(alice())),
        Json(cell(&sheet_id, 1, 1, 2, "=1+0")),
    )
    .await
    .expect("formula result inside bounds accepted");
    assert!(accepted.0.success);
}

#[tokio::test]
async fn stale_rule_change_different_sheet_and_blank_policy_are_enforced() {
    let state = state();
    let sheet_id = new_sheet(&state).await;
    add_second_sheet(&state, &sheet_id).await;
    apply_validation(
        &state,
        DataValidationRequest {
            sheet_id: sheet_id.clone(),
            ..list_rule("B2")
        },
    )
    .await
    .expect("initial rule");
    let Json(preflight) = handle_validate_cell(
        State(state.clone()),
        Some(Extension(alice())),
        Json(ValidateCellRequest {
            sheet_id: sheet_id.clone(),
            worksheet_index: 1,
            row: 1,
            col: 1,
            value: "Open".to_string(),
        }),
    )
    .await
    .expect("preflight");
    assert!(preflight.valid);
    assert_eq!(preflight.status.as_deref(), Some("accepted"));

    // The rule changes server-side after the client's preflight; the write
    // must be judged against the current rule, not the stale assertion.
    let mut narrowed = list_rule("B2");
    narrowed.allowed_values = Some(vec!["Closed".to_string()]);
    apply_validation(&state, DataValidationRequest { sheet_id: sheet_id.clone(), ..narrowed })
        .await
        .expect("rule updated");
    let (status, body) = expect_refusal(
        handle_update_cell(
            State(state.clone()),
            Some(Extension(alice())),
            Json(cell(&sheet_id, 1, 1, 1, "Open")),
        )
        .await,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["reason"], "not_in_list");

    // Same coordinates on a different worksheet are not governed by ws 1.
    handle_update_cell(
        State(state.clone()),
        Some(Extension(alice())),
        Json(cell(&sheet_id, 0, 1, 1, "Open")),
    )
    .await
    .expect("rule is worksheet-scoped");

    // Blank policy: forbidden by default, allowed after an explicit change.
    let mut blank_forbidden = list_rule("B2");
    blank_forbidden.allow_blank = Some(false);
    apply_validation(&state, DataValidationRequest { sheet_id: sheet_id.clone(), ..blank_forbidden })
        .await
        .expect("blank forbidden rule");
    let (_, body) = expect_refusal(
        handle_update_cell(
            State(state.clone()),
            Some(Extension(alice())),
            Json(cell(&sheet_id, 1, 1, 1, "")),
        )
        .await,
    )
    .await;
    assert_eq!(body["reason"], "blank_not_allowed");
    let mut blank_allowed = list_rule("B2");
    blank_allowed.allow_blank = Some(true);
    apply_validation(&state, DataValidationRequest { sheet_id: sheet_id.clone(), ..blank_allowed })
        .await
        .expect("blank allowed rule");
    handle_update_cell(
        State(state.clone()),
        Some(Extension(alice())),
        Json(cell(&sheet_id, 1, 1, 1, "")),
    )
    .await
    .expect("blank allowed");
}

#[tokio::test]
async fn unsupported_rule_kinds_and_advisory_rules_are_distinct() {
    let state = state();
    let sheet_id = new_sheet(&state).await;
    add_second_sheet(&state, &sheet_id).await;
    let mut custom = validation_request(&sheet_id, 1, "D2", "custom");
    custom.operator = None;
    apply_validation(&state, custom).await.expect("custom rule stored");
    let (status, body) = expect_refusal(
        handle_update_cell(
            State(state.clone()),
            Some(Extension(alice())),
            Json(cell(&sheet_id, 1, 1, 3, "anything")),
        )
        .await,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["code"], "sheet_validation_unresolved");
    assert_eq!(body["reason"], "unsupported_rule_kind");
    assert_eq!(body["address"], "D2");

    let mut advisory = list_rule("B2");
    advisory.advisory = Some(true);
    apply_validation(&state, DataValidationRequest { sheet_id: sheet_id.clone(), ..advisory })
        .await
        .expect("advisory rule");
    let accepted = handle_update_cell(
        State(state.clone()),
        Some(Extension(alice())),
        Json(cell(&sheet_id, 1, 1, 1, "Pending")),
    )
    .await
    .expect("advisory rule does not block");
    assert!(accepted.0.success);
    let Json(checked) = handle_validate_cell(
        State(state.clone()),
        Some(Extension(alice())),
        Json(ValidateCellRequest {
            sheet_id: sheet_id.clone(),
            worksheet_index: 1,
            row: 1,
            col: 1,
            value: "Pending".to_string(),
        }),
    )
    .await
    .expect("validate-cell");
    assert!(!checked.valid, "advisory violation is still reported");
    assert!(checked.advisory);
}

#[tokio::test]
async fn partial_paste_refuses_all_cells_and_valid_paste_writes_in_one_pass() {
    let state = state();
    let sheet_id = new_sheet(&state).await;
    add_second_sheet(&state, &sheet_id).await;
    apply_validation(&state, DataValidationRequest { sheet_id: sheet_id.clone(), ..list_rule("B2:B3") })
        .await
        .expect("list rule");
    apply_validation(&state, DataValidationRequest { sheet_id: sheet_id.clone(), ..number_rule("C2") })
        .await
        .expect("number rule");

    let (seq_before, ops_before) = sequence_and_ops(&state, &sheet_id).await;
    let bad = PasteRequest {
        sheet_id: sheet_id.clone(),
        worksheet_index: 1,
        start_row: 1,
        start_col: 1,
        html: "<table><tr><td>Open</td><td>Pending</td></tr></table>".to_string(),
        mode: "all".to_string(),
    };
    let Err((status, Json(body))) = handle_paste(
        State(state.clone()),
        Some(Extension(alice())),
        Json(bad),
    )
    .await
    else {
        panic!("invalid paste must be refused");
    };
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["code"], "sheet_validation_failed");
    assert_eq!(body["address"], "C2");
    assert_eq!(body["worksheet"], "Rules");
    let (seq_after, ops_after) = sequence_and_ops(&state, &sheet_id).await;
    assert_eq!((seq_before, ops_before), (seq_after, ops_after));
    let sheet = load(&state, &sheet_id).await;
    assert!(sheet.worksheets[1].data.get("1,1").is_none(), "B2 unchanged");
    assert!(sheet.worksheets[1].data.get("1,2").is_none(), "C2 unchanged");

    let good = PasteRequest {
        sheet_id: sheet_id.clone(),
        worksheet_index: 1,
        start_row: 1,
        start_col: 1,
        html: "<table><tr><td>Open</td></tr><tr><td>Closed</td></tr></table>".to_string(),
        mode: "all".to_string(),
    };
    let Json(reply) = handle_paste(
        State(state.clone()),
        Some(Extension(alice())),
        Json(good),
    )
    .await
    .expect("valid paste accepted");
    assert!(reply.success);
    let sheet = load(&state, &sheet_id).await;
    assert_eq!(
        sheet.worksheets[1].data.get("1,1").and_then(|cell| cell.value.as_deref()),
        Some("Open")
    );
    assert_eq!(
        sheet.worksheets[1].data.get("2,1").and_then(|cell| cell.value.as_deref()),
        Some("Closed")
    );
    let (seq_final, ops_final) = sequence_and_ops(&state, &sheet_id).await;
    assert_eq!(seq_final, seq_before + 1, "valid paste advances one sequence");
    assert_eq!(ops_final, ops_before + 1, "valid paste records one operation");
}
