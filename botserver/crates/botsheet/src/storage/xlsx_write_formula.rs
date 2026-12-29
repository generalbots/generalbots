//! Cached formula results for the regenerated XLSX writer (#4214).
//!
//! A formula cell must keep both `<f>` and its last computed `<v>`; writing
//! only the formula left formula-dependent chart series and readers without a
//! cache (the regenerated Cost point rendered blank despite model value 300).

use crate::types::CellData;
use botsheet_core::engine::value::CellValue;

pub(super) fn apply_formula_cache(
    cell: &mut umya_spreadsheet::Cell,
    cell_data: &CellData,
) {
    if let Some(typed) = cell_data.typed.as_ref() {
        match typed {
            CellValue::Number(number) if number.is_finite() => {
                cell.cell_value_mut().set_formula_result_number(*number);
            }
            CellValue::Number(_) => {
                cell.cell_value_mut().set_formula_result_blank();
            }
            CellValue::Bool(flag) => {
                cell.cell_value_mut().set_formula_result_bool(*flag);
            }
            CellValue::Text(text) => {
                cell.cell_value_mut().set_formula_result_string(text.clone());
            }
            CellValue::Error(error) => {
                match error.parse::<umya_spreadsheet::CellErrorType>() {
                    Ok(kind) => {
                        cell.cell_value_mut().set_formula_result_error(kind);
                    }
                    Err(_) => {
                        cell.cell_value_mut().set_formula_result_string(error.clone());
                    }
                }
            }
            CellValue::Empty => {
                cell.cell_value_mut().set_formula_result_blank();
            }
        }
        return;
    }
    if let Some(value) = cell_data.value.as_deref() {
        cell.cell_value_mut().set_formula_result_default(value);
    }
}
