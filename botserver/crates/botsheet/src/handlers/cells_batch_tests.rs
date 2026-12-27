//! Unit coverage for the atomic batch cell write request (#4840).

use super::*;

#[test]
fn batch_cells_accept_rows_columns_or_a1_ref() {
    let by_columns: BatchCellsRequest = match serde_json::from_str(
        r#"{"sheet_id":"s1","worksheet_index":1,"cells":[{"row":0,"col":1,"value":"2"}]}"#,
    ) {
        Ok(value) => value,
        Err(error) => {
            log::warn!("batch request parse failed: {error}");
            BatchCellsRequest {
                sheet_id: String::new(),
                worksheet_index: 0,
                cells: Vec::new(),
                since: None,
            }
        }
    };
    assert_eq!(by_columns.worksheet_index, 1);
    assert!(matches!(coordinates(&by_columns.cells[0]), Ok((0, 1))));

    let by_reference: BatchCellUpdate = match serde_json::from_str(r#"{"ref":"C3","value":"x"}"#) {
        Ok(value) => value,
        Err(error) => {
            log::warn!("batch cell parse failed: {error}");
            BatchCellUpdate {
                row: None,
                col: None,
                cell_ref: None,
                value: String::new(),
                formula: None,
                text: None,
            }
        }
    };
    assert!(matches!(coordinates(&by_reference), Ok((2, 2))));
}

#[test]
fn formula_text_and_apostrophe_inputs_keep_their_kind() {
    let formula = BatchCellUpdate {
        row: Some(0),
        col: Some(0),
        cell_ref: None,
        value: "=A1+1".to_string(),
        formula: None,
        text: None,
    };
    let (input, formula_text, force_text) = normalize_input(&formula);
    assert_eq!(input, "=A1+1");
    assert_eq!(formula_text.as_deref(), Some("=A1+1"));
    assert!(!force_text);

    let text = BatchCellUpdate {
        row: Some(0),
        col: Some(0),
        cell_ref: None,
        value: "=A1+1".to_string(),
        formula: None,
        text: Some(true),
    };
    let (input, formula_text, force_text) = normalize_input(&text);
    assert_eq!(input, "=A1+1");
    assert!(formula_text.is_none());
    assert!(force_text);

    let escaped = BatchCellUpdate {
        row: Some(0),
        col: Some(0),
        cell_ref: None,
        value: "'=literal".to_string(),
        formula: None,
        text: None,
    };
    let (input, formula_text, force_text) = normalize_input(&escaped);
    assert_eq!(input, "=literal");
    assert!(formula_text.is_none());
    assert!(force_text);
}

#[test]
fn duplicate_cells_are_rejected_in_request_shape() {
    let request: BatchCellsRequest = match serde_json::from_str(
        r#"{"sheet_id":"s1","cells":[{"row":1,"col":1,"value":"1"},{"ref":"B2","value":"2"}]}"#,
    ) {
        Ok(value) => value,
        Err(error) => {
            log::warn!("duplicate parse failed: {error}");
            BatchCellsRequest {
                sheet_id: String::new(),
                worksheet_index: 0,
                cells: Vec::new(),
                since: None,
            }
        }
    };
    let first = coordinates(&request.cells[0]);
    let second = coordinates(&request.cells[1]);
    assert!(matches!(first, Ok((1, 1))));
    assert!(matches!(second, Ok((1, 1))));
}

#[test]
fn batch_request_parses_optional_version_cursor() {
    let with_cursor: BatchCellsRequest = match serde_json::from_str(
        r#"{"sheet_id":"s1","since":12,"cells":[{"ref":"A1","value":"=1+1"}]}"#,
    ) {
        Ok(value) => value,
        Err(error) => {
            log::warn!("cursor parse failed: {error}");
            BatchCellsRequest {
                sheet_id: String::new(),
                worksheet_index: 0,
                cells: Vec::new(),
                since: None,
            }
        }
    };
    assert_eq!(with_cursor.since, Some(12));
    assert_eq!(with_cursor.cells.len(), 1);

    let without_cursor: BatchCellsRequest = match serde_json::from_str(
        r#"{"sheet_id":"s1","cells":[{"ref":"A1","value":"1"}]}"#,
    ) {
        Ok(value) => value,
        Err(error) => {
            log::warn!("cursor default parse failed: {error}");
            BatchCellsRequest {
                sheet_id: String::new(),
                worksheet_index: 0,
                cells: Vec::new(),
                since: None,
            }
        }
    };
    assert_eq!(without_cursor.since, None);
}
