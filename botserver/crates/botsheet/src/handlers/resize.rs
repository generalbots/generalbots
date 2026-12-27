//! Row/column resize handler (#786), split from [`super::grid_ops`] so both
//! files stay small and the paste path can be read on its own.

use crate::auth::{resolve_user_id, SheetUser};
use crate::state::SheetState;
use crate::types::{ResizeRequest, SaveResponse, Worksheet};
use axum::{
    extract::{Extension, State},
    http::StatusCode,
    Json,
};
use chrono::Utc;
use std::collections::HashMap;
use std::sync::Arc;

fn sheet_error(e: String) -> (StatusCode, Json<serde_json::Value>) {
    (
        StatusCode::NOT_FOUND,
        Json(serde_json::json!({ "error": e })),
    )
}

fn bad_request(msg: &str) -> (StatusCode, Json<serde_json::Value>) {
    (
        StatusCode::BAD_REQUEST,
        Json(serde_json::json!({ "error": msg })),
    )
}

fn unhide_axis(
    worksheet: &mut Worksheet,
    req: &ResizeRequest,
) -> Result<(), (StatusCode, Json<serde_json::Value>)> {
    let (is_row, index) = match (req.row, req.col, req.height, req.width) {
        (Some(row), None, None, None) if row < crate::handlers::cell_ops::MAX_ROWS => (true, row),
        (None, Some(col), None, None) if col < crate::handlers::cell_ops::MAX_COLS => (false, col),
        _ => {
            return Err(bad_request(
                "Expected one valid row or column without a size",
            ))
        }
    };
    if worksheet.protection.as_ref().is_some_and(|p| {
        p.protected
            && !(if is_row {
                p.allow_format_rows
            } else {
                p.allow_format_columns
            })
    }) {
        return Err((
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": "Worksheet is protected" })),
        ));
    }
    if is_row && botsheet_core::filter::compute_hidden_rows(worksheet).contains(&index) {
        return Err(bad_request("Row is hidden by a filter"));
    }
    let hidden = if is_row {
        &mut worksheet.hidden_rows
    } else {
        &mut worksheet.hidden_columns
    };
    if let Some(items) = hidden {
        items.retain(|item| *item != index);
        if items.is_empty() {
            *hidden = None;
        }
    }
    Ok(())
}

/// Sets a row height or column width on a worksheet (#786). Both may be sent
/// in one request; bounds are Excel's grid limits.
pub async fn handle_resize(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Json(req): Json<ResizeRequest>,
) -> Result<Json<SaveResponse>, (StatusCode, Json<serde_json::Value>)> {
    let user_id = resolve_user_id(user.as_deref())?;

    let session = state
        .sessions
        .get_or_load(&state, &user_id, &req.sheet_id)
        .await
        .map_err(sheet_error)?;

    let mut sheet = session.sheet.write().await;
    if let Err(e) = botsheet_core::state::ensure_write_allowed(&user_id, &sheet) {
        return Err((
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": e })),
        ));
    }

    if req.worksheet_index >= sheet.worksheets.len() {
        return Err(bad_request("Invalid worksheet index"));
    }

    let worksheet = &mut sheet.worksheets[req.worksheet_index];
    if req.unhide {
        unhide_axis(worksheet, &req)?;
    }

    if let (Some(row), Some(height)) = (req.row, req.height) {
        if row >= crate::handlers::cell_ops::MAX_ROWS {
            return Err(bad_request("Row out of grid bounds"));
        }
        let heights = worksheet.row_heights.get_or_insert_with(HashMap::new);
        if height == 0 {
            heights.remove(&row);
        } else {
            heights.insert(row, height);
        }
    }

    if let (Some(col), Some(width)) = (req.col, req.width) {
        if col >= crate::handlers::cell_ops::MAX_COLS {
            return Err(bad_request("Column out of grid bounds"));
        }
        let widths = worksheet.column_widths.get_or_insert_with(HashMap::new);
        if width == 0 {
            widths.remove(&col);
        } else {
            widths.insert(col, width);
        }
    }

    sheet.updated_at = Utc::now();
    state.sessions.record(
        &session,
        &state,
        &user_id,
        "resize",
        serde_json::json!({
            "sheet_id": req.sheet_id,
            "worksheet_index": req.worksheet_index,
            "row": req.row,
            "col": req.col,
            "height": req.height,
            "width": req.width,
            "unhide": req.unhide,
        }),
    );

    Ok(Json(SaveResponse {
        id: req.sheet_id,
        success: true,
        message: Some("Size updated".to_string()),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> ResizeRequest {
        ResizeRequest {
            sheet_id: "test".to_owned(),
            worksheet_index: 1,
            row: Some(3),
            col: None,
            height: None,
            width: None,
            unhide: true,
        }
    }

    #[test]
    fn xlsb_unhide_d4_preserves_data_sizes_and_other_hidden_axes() {
        let mut ws = Worksheet::default();
        ws.hidden_rows = Some(vec![3, 7]);
        ws.hidden_columns = Some(vec![3]);
        ws.column_widths = Some(HashMap::from([(3, 20)]));
        ws.row_heights = Some(HashMap::from([(3, 30)]));
        ws.data.entry("3,3".to_owned()).or_default().value = Some("4839".to_owned());
        let mut req = request();
        assert!(unhide_axis(&mut ws, &req).is_ok());
        assert_eq!(ws.hidden_rows, Some(vec![7]));
        assert_eq!(ws.hidden_columns, Some(vec![3]));
        req.row = None;
        req.col = Some(3);
        assert!(unhide_axis(&mut ws, &req).is_ok());
        assert_eq!(ws.hidden_columns, None);
        assert_eq!(ws.column_widths, Some(HashMap::from([(3, 20)])));
        assert_eq!(ws.row_heights, Some(HashMap::from([(3, 30)])));
        assert_eq!(ws.data["3,3"].value.as_deref(), Some("4839"));
    }

    #[test]
    fn xlsb_unhide_refuses_mixed_or_protected_changes() {
        let mut ws = Worksheet::default();
        ws.hidden_rows = Some(vec![3]);
        let mut req = request();
        req.width = Some(16);
        assert!(unhide_axis(&mut ws, &req).is_err());
        req.width = None;
        ws.protection = Some(crate::types::SheetProtection {
            protected: true,
            allow_format_rows: false,
            ..Default::default()
        });
        assert!(matches!(
            unhide_axis(&mut ws, &req),
            Err((StatusCode::FORBIDDEN, _))
        ));
        assert_eq!(ws.hidden_rows, Some(vec![3]));
    }
}
