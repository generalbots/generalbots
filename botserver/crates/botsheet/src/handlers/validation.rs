use crate::auth::{resolve_user_id, SheetUser};
use crate::state::SheetState;
use crate::types::{
    AddNoteRequest, CellData, DataValidationRequest, SaveResponse, ValidateCellRequest,
    ValidationResult, ValidationRule,
};
use axum::{
    extract::{Extension, State},
    http::StatusCode,
    Json,
};
use chrono::Utc;
use std::sync::Arc;

pub async fn handle_data_validation(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Json(req): Json<DataValidationRequest>,
) -> Result<Json<SaveResponse>, (StatusCode, Json<serde_json::Value>)> {
    let user_id = resolve_user_id(user.as_deref())?;
    let session = state
        .sessions
        .get_or_load(&state, &user_id, &req.sheet_id)
        .await
        .map_err(|e| {
            (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({ "error": e })),
            )
        })?;

    let mut sheet = session.sheet.write().await;
    if let Err(e) = botsheet_core::state::ensure_write_allowed(&user_id, &sheet) {
        return Err((
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": e })),
        ));
    }
    if req.worksheet_index >= sheet.worksheets.len() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Invalid worksheet index" })),
        ));
    }

    let worksheet = &mut sheet.worksheets[req.worksheet_index];
    let validations = worksheet
        .validations
        .get_or_insert_with(std::collections::HashMap::new);

    let (start_row, start_col, end_row, end_col) = botsheet_core::types::bounds_from_request(
        req.range.as_deref(),
        req.start_row,
        req.start_col,
        req.end_row,
        req.end_col,
    );
    // The toolbar posts `kind` and a comma-separated `values`; the API calls
    // them validation_type and allowed_values.
    let validation_type = if req.validation_type.trim().is_empty() {
        req.kind.clone().unwrap_or_else(|| "any".to_string())
    } else {
        req.validation_type.clone()
    };
    let allowed_values = req.allowed_values.clone().or_else(|| {
        req.values
            .clone()
            .filter(|values| !values.trim().is_empty())
            .map(|values| -> Vec<String> {
                values
                    .split(',')
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .map(str::to_string)
                    .collect()
            })
    });
    for row in start_row..=end_row {
        for col in start_col..=end_col {
            let key = format!("{},{}", row, col);
            validations.insert(
                key,
                ValidationRule {
                    validation_type: validation_type.clone(),
                    operator: req.operator.clone(),
                    value1: req.value1.clone(),
                    value2: req.value2.clone(),
                    allowed_values: allowed_values.clone(),
                    list_source: if validation_type == "list" {
                        Some("literal".to_string())
                    } else {
                        None
                    },
                    list_expression: None,
                    allow_blank: false,
                    error_title: None,
                    error_message: req.error_message.clone(),
                    input_title: None,
                    input_message: None,
                },
            );
        }
    }

    sheet.updated_at = Utc::now();
    state.sessions.record(
        &session,
        &state,
        &user_id,
        "sheet_mutation",
        serde_json::json!({ "sheet_id": req.sheet_id }),
    );

    Ok(Json(SaveResponse {
        id: req.sheet_id,
        success: true,
        message: Some("Data validation applied".to_string()),
    }))
}

pub async fn handle_validate_cell(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Json(req): Json<ValidateCellRequest>,
) -> Result<Json<ValidationResult>, (StatusCode, Json<serde_json::Value>)> {
    let user_id = resolve_user_id(user.as_deref())?;
    let session = state
        .sessions
        .get_or_load(&state, &user_id, &req.sheet_id)
        .await
        .map_err(|e| {
            (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({ "error": e })),
            )
        })?;
    let sheet = session.sheet.read().await.clone();

    if req.worksheet_index >= sheet.worksheets.len() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Invalid worksheet index" })),
        ));
    }

    let worksheet = &sheet.worksheets[req.worksheet_index];
    let key = format!("{},{}", req.row, req.col);

    if let Some(ref validations) = worksheet.validations {
        if let Some(rule) = validations.get(&key) {
            let result = validate_value(&req.value, rule);
            return Ok(Json(result));
        }
    }

    Ok(Json(ValidationResult {
        valid: true,
        error_message: None,
    }))
}

fn validate_value(value: &str, rule: &ValidationRule) -> ValidationResult {
    if value.is_empty() && rule.allow_blank {
        return ValidationResult {
            valid: true,
            error_message: None,
        };
    }
    let valid = match rule.validation_type.as_str() {
        "number" => value
            .parse::<f64>()
            .map(|number| {
                let min = rule.value1.as_ref().and_then(|v| v.parse::<f64>().ok());
                let max = rule.value2.as_ref().and_then(|v| v.parse::<f64>().ok());
                min.map_or(true, |limit| number >= limit)
                    && max.map_or(true, |limit| number <= limit)
            })
            .unwrap_or(false),
        "integer" => value.parse::<i64>().is_ok(),
        "list" => rule
            .allowed_values
            .as_ref()
            .map(|v| v.contains(&value.to_string()))
            .unwrap_or(true),
        "date" => chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d")
            .map(|date| {
                let min = rule
                    .value1
                    .as_ref()
                    .and_then(|v| chrono::NaiveDate::parse_from_str(v, "%Y-%m-%d").ok());
                let max = rule
                    .value2
                    .as_ref()
                    .and_then(|v| chrono::NaiveDate::parse_from_str(v, "%Y-%m-%d").ok());
                min.map_or(true, |limit| date >= limit) && max.map_or(true, |limit| date <= limit)
            })
            .unwrap_or(false),
        "text_length" => {
            // Length is what the user sees: characters, not UTF-8 bytes.
            let len = value.chars().count();
            let min = rule
                .value1
                .as_ref()
                .and_then(|v| v.parse::<usize>().ok())
                .unwrap_or(0);
            let max = rule
                .value2
                .as_ref()
                .and_then(|v| v.parse::<usize>().ok())
                .unwrap_or(usize::MAX);
            len >= min && len <= max
        }
        _ => true,
    };

    ValidationResult {
        valid,
        error_message: if valid {
            None
        } else {
            rule.error_message
                .clone()
                .or_else(|| Some("Invalid value".to_string()))
        },
    }
}

pub async fn handle_add_note(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Json(req): Json<AddNoteRequest>,
) -> Result<Json<SaveResponse>, (StatusCode, Json<serde_json::Value>)> {
    let user_id = resolve_user_id(user.as_deref())?;
    let session = state
        .sessions
        .get_or_load(&state, &user_id, &req.sheet_id)
        .await
        .map_err(|e| {
            (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({ "error": e })),
            )
        })?;

    let mut sheet = session.sheet.write().await;
    if let Err(e) = botsheet_core::state::ensure_write_allowed(&user_id, &sheet) {
        return Err((
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": e })),
        ));
    }
    if req.worksheet_index >= sheet.worksheets.len() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Invalid worksheet index" })),
        ));
    }

    let worksheet = &mut sheet.worksheets[req.worksheet_index];
    let key = format!("{},{}", req.row, req.col);

    let cell = worksheet.data.entry(key).or_insert_with(|| CellData {
        value: None,
        typed: None,
        formula: None,
        style: None,
        format: None,
        note: None,
        locked: None,
        has_comment: None,
        array_formula_id: None,
    });
    cell.note = Some(req.note);

    sheet.updated_at = Utc::now();
    state.sessions.record(
        &session,
        &state,
        &user_id,
        "sheet_mutation",
        serde_json::json!({ "sheet_id": req.sheet_id }),
    );

    Ok(Json(SaveResponse {
        id: req.sheet_id,
        success: true,
        message: Some("Note added".to_string()),
    }))
}

#[cfg(test)]
#[path = "validation_tests.rs"]
mod tests;
