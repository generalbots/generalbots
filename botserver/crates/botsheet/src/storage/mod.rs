#[cfg(feature = "xlsx")]
pub mod chart_read;
#[cfg(all(test, feature = "xlsx"))]
mod chart_rich_tests;
#[cfg(feature = "xlsx")]
pub mod xlsx_chart_drawing;
#[cfg(feature = "xlsx")]
pub mod xlsx_chart_emit;
#[cfg(feature = "xlsx")]
mod xlsx_chart_series_emit;
#[cfg(feature = "xlsx")]
pub mod xlsx_chart_patch;
#[cfg(all(test, feature = "xlsx"))]
#[path = "xlsx_chart_advanced_tests.rs"]
mod xlsx_chart_advanced_tests;
#[cfg(all(test, feature = "xlsx"))]
mod xlsx_chart_patch_tests;
#[cfg(feature = "xlsx")]
pub mod xlsx_chart_xml;
pub mod drive_ops;
#[cfg(feature = "xlsx")]
pub mod format_codes;
pub mod import;
pub mod import_binary;
pub mod import_ods;
#[cfg(all(test, feature = "xlsx"))]
mod xlsx_acceptance_fixture;
#[cfg(all(test, feature = "xlsx"))]
mod xlsx_acceptance_gap_tests;
#[cfg(all(test, feature = "xlsx"))]
mod xlsx_derived_chart_acceptance_tests;
mod xlsx_calc_guard;
mod xlsx_cell_build;
mod xlsx_cell_cache;
mod xlsx_cell_dimension;
mod xlsx_cell_emit;
mod xlsx_cell_guard;
mod xlsx_cell_match;
#[cfg(test)]
mod xlsx_cell_match_tests;
mod xlsx_cell_patch;
mod xlsx_cell_scan;
mod xlsx_cell_shared;
#[cfg(test)]
mod xlsx_cell_shared_tests;
pub mod xlsx_cell_state;
mod xlsx_chart_cache;
mod xlsx_derived_arrays;
mod xlsx_derived_classify;
mod xlsx_derived_guard;
#[cfg(test)]
mod xlsx_derived_guard_tests;
mod xlsx_derived_refs;
pub mod xlsx_comments;
pub mod xlsx_external_links;
pub mod xlsx_formula;
pub mod xlsx_pivot_refresh;
mod xlsx_pivot_records;
mod xlsx_pivot_source_refresh;
#[cfg(all(test, feature = "xlsx"))]
mod xlsx_pivot_refresh_tests;
#[cfg(test)]
mod xlsx_dirty_patch_tests;
#[cfg(test)]
mod xlsx_dirty_rich_tests;
#[cfg(feature = "xlsx")]
pub mod xlsx_first_window;
pub mod xlsx_layout;
pub mod xlsx_layout_patch;
#[cfg(feature = "xlsx")]
pub mod xlsx_normalize;
pub mod xlsx_passthrough;
#[cfg(all(test, feature = "xlsx"))]
mod xlsx_office_fidelity_4252_calc_tests;
#[cfg(all(test, feature = "xlsx"))]
mod xlsx_office_fidelity_4252_derivatives_tests;
#[cfg(all(test, feature = "xlsx"))]
mod xlsx_office_fidelity_4252_save_tests;
#[cfg(all(test, feature = "xlsx"))]
mod xlsx_office_fidelity_4252_support;
#[cfg(test)]
mod xlsx_passthrough_tests;
#[cfg(all(test, feature = "xlsx"))]
mod xlsx_prefixed_fixture;
#[cfg(all(test, feature = "xlsx"))]
mod xlsx_prefixed_tests;
#[cfg(all(test, feature = "xlsx"))]
mod xlsx_prefixed_patch_tests;
#[cfg(test)]
mod xlsx_structural_guard_tests;
pub(crate) mod xlsx_print_names;
#[cfg(all(test, feature = "xlsx"))]
mod xlsx_pivot_cache_reader;
#[cfg(all(test, feature = "xlsx"))]
mod xlsx_pivot_cache_tests;
#[cfg(feature = "xlsx")]
pub mod xlsx_pivots;
#[cfg(feature = "xlsx")]
pub mod xlsx_pivots_emit;
#[cfg(all(test, feature = "xlsx"))]
mod xlsx_pivots_native_fixture;
#[cfg(all(test, feature = "xlsx"))]
mod xlsx_pivots_native_tests;
#[cfg(all(test, feature = "xlsx"))]
mod xlsx_pivots_tests;
#[cfg(feature = "xlsx")]
pub mod xlsx_pivots_write;
#[cfg(feature = "xlsx")]
pub mod xlsx_pivots_xml;
pub mod xlsx_read;
pub mod xlsx_rename;
pub(crate) mod xlsx_rename_model;
#[cfg(all(test, feature = "xlsx"))]
mod xlsx_rename_model_tests;
#[cfg(all(test, feature = "xlsx"))]
mod xlsx_rename_roundtrip_tests;
pub mod xlsx_rich_text;
pub mod xlsx_rules;
pub mod xlsx_rules_context;
pub mod xlsx_rules_eval;
pub mod xlsx_rules_eval_ast;
pub mod xlsx_rules_eval_parse;
pub mod xlsx_rules_tables;
#[cfg(all(test, feature = "xlsx"))]
mod xlsx_rules_test_fixture;
#[cfg(all(test, feature = "xlsx"))]
mod xlsx_rules_tests;
pub mod xlsx_shared_strings;
pub mod xlsx_source;
pub mod xlsx_workbook;
pub mod xlsx_workbook_meta;
pub mod xlsx_workbook_patch;
pub mod xlsx_write;
mod xlsx_write_formula;
pub mod xlsx_write_charts;
pub mod xlsx_xml;
pub mod xlsx_zip_preserve;
#[cfg(test)]
mod xlsx_zip_preserve_tests;

pub use import::*;
pub use xlsx_read::load_xlsx_from_bytes;
pub use xlsx_source::{
    passthrough_report, plan_for, produce_xlsx, retains_snapshot, save_back_message,
    save_back_target, save_message, save_outcome_message, RegenerateReason, SaveBackTarget,
    XlsxPlan,
};
pub use xlsx_write::{
    apply_umya_style, convert_to_xlsx, extract_cell_style, get_col_letter, merge_into_original,
};

use botsheet_core::state::SheetState;
use botsheet_core::types::Spreadsheet;

/// GHSA-7g4m-qrx4-c49j — a public Drive link resolves bytes by `(bucket, key)`,
/// never by content, so every save that overwrites the key must revoke the
/// workbook's live links first. Fail closed: with no pool, or when revocation
/// fails, the write is refused instead of publishing new bytes to an old link.
fn revoke_public_links(bucket: &str, key: &str) -> Result<(), String> {
    let pool = botcore::shared::utils::pool().map_err(|(_, message)| {
        log::warn!("sheet save-back: public link revocation unavailable: {message}");
        "Failed to revoke public links for the changed workbook".to_string()
    })?;
    botdrive::drive_handlers::revoke_links_for_pool(pool, bucket, key)
}

pub async fn save_sheet_as_xlsx(
    state: &SheetState,
    user_id: &str,
    sheet: &Spreadsheet,
) -> Result<Vec<u8>, String> {
    let xlsx_bytes = convert_to_xlsx(sheet)?;

    let drive = state
        .drive
        .as_ref()
        .ok_or_else(|| "Drive not available".to_string())?;

    let path = format!(
        "{}/{}.xlsx",
        crate::state::get_user_sheets_path(user_id),
        sheet.id
    );

    revoke_public_links(crate::tenant_access::SHEET_BUCKET, &path)?;
    drive
        .put_object(
            crate::tenant_access::SHEET_BUCKET,
            &path,
            xlsx_bytes.clone(),
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        )
        .await?;

    Ok(xlsx_bytes)
}

pub async fn load_xlsx_from_drive(
    state: &SheetState,
    user_id: &str,
    file_path: &str,
) -> Result<(Spreadsheet, umya_spreadsheet::Workbook), String> {
    let drive = state
        .drive
        .as_ref()
        .ok_or_else(|| "Drive not available".to_string())?;

    // The bucket is fixed to the sheet instance, but the path is caller-named:
    // keep it inside the caller's own namespace (#3174).
    crate::tenant_access::ensure_owner_path(user_id, file_path).map_err(|_| {
        "Access denied: this file is outside the caller's Drive namespace".to_string()
    })?;

    let bytes = drive
        .get_object(crate::tenant_access::SHEET_BUCKET, file_path)
        .await?;

    load_xlsx_from_bytes(&bytes, user_id, file_path)
}

pub async fn update_xlsx_cell(
    workbook: &mut umya_spreadsheet::Workbook,
    sheet_name: &str,
    row: u32,
    col: u32,
    value: Option<&str>,
    formula: Option<&str>,
    style: Option<&crate::types::CellStyle>,
) -> Result<(), String> {
    let sheet = workbook
        .sheet_by_name_mut(sheet_name)
        .map_err(|_| format!("Sheet '{sheet_name}' not found"))?;

    let cell = sheet.cell_mut((col + 1, row + 1));

    if let Some(f) = formula {
        let formula_str = if let Some(stripped) = f.strip_prefix('=') {
            stripped
        } else {
            f
        };
        cell.set_formula(formula_str);
    } else if let Some(v) = value {
        if let Ok(num) = v.parse::<f64>() {
            cell.set_value_number(num);
        } else if v.eq_ignore_ascii_case("true") || v.eq_ignore_ascii_case("false") {
            cell.set_value_bool(v.eq_ignore_ascii_case("true"));
        } else {
            cell.set_value_string(v);
        }
    } else {
        cell.set_value_string("");
    }

    if let Some(s) = style {
        apply_umya_style(cell, s);
    }

    Ok(())
}

pub async fn save_workbook_to_drive(
    state: &SheetState,
    user_id: &str,
    sheet_id: &str,
    workbook: &umya_spreadsheet::Workbook,
) -> Result<(), String> {
    let drive = state
        .drive
        .as_ref()
        .ok_or_else(|| "Drive not available".to_string())?;

    let path = format!(
        "{}/{}.xlsx",
        crate::state::get_user_sheets_path(user_id),
        sheet_id
    );

    let mut buf = std::io::Cursor::new(Vec::new());
    umya_spreadsheet::writer::xlsx::write_writer(workbook, &mut buf)
        .map_err(|e| format!("Failed to write xlsx: {e}"))?;

    revoke_public_links(crate::tenant_access::SHEET_BUCKET, &path)?;
    drive
        .put_object(
            crate::tenant_access::SHEET_BUCKET,
            &path,
            buf.into_inner(),
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        )
        .await?;

    Ok(())
}

/// Sibling destination for a workbook that cannot be patched in place:
/// `report.xlsx` -> `report.gbsheet.xlsx` (#2043).
pub fn sibling_xlsx_path(source_path: &str) -> String {
    let base = source_path
        .strip_suffix(".xlsx")
        .or_else(|| source_path.strip_suffix(".xlsm"))
        .or_else(|| source_path.strip_suffix(".xlsb"))
        .or_else(|| source_path.strip_suffix(".xls"))
        .or_else(|| source_path.strip_suffix(".ods"))
        .unwrap_or(source_path);
    format!("{base}.gbsheet.xlsx")
}

/// Post-save hook that writes the edited workbook back to the Drive file the
/// user opened (#2043, #3272).
///
/// The destination follows the source snapshot: a patchable OOXML package is
/// written back to the opened file (charts, comments and images survive the
/// zip-level passthrough), anything else lands in the `<name>.gbsheet.xlsx`
/// sibling so a rebuilt workbook never replaces the original. The source
/// coordinates are re-authorised on every attempt (#3173).
///
/// The upload is awaited with a bounded timeout; a failure keeps the persisted
/// model, records a pending-write marker and schedules a bounded retry. The
/// typed outcome is part of the save result — never a detached task that only
/// logs its error.
#[cfg(all(test, feature = "xlsx"))]
mod save_back_identity_tests;
#[cfg(all(test, feature = "xlsx"))]
mod save_back_replay_tests;
#[cfg(all(test, feature = "xlsx"))]
mod save_back_converted_source_tests;
#[cfg(all(test, feature = "xlsx"))]
mod save_back_handler_status_tests;
#[cfg(all(test, feature = "xlsx"))]
mod save_copy_tests;
pub mod save_copy;
pub(crate) mod save_back;
pub use save_back::create_save_back_hook;
