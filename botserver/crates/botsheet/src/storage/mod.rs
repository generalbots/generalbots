#[cfg(feature = "xlsx")]
pub mod chart_read;
#[cfg(all(test, feature = "xlsx"))]
mod chart_rich_tests;
pub mod drive_ops;
#[cfg(feature = "xlsx")]
pub mod format_codes;
pub mod import;
pub mod import_binary;
pub mod import_ods;
mod xlsx_cell_emit;
mod xlsx_cell_patch;
pub mod xlsx_comments;
#[cfg(test)]
mod xlsx_dirty_patch_tests;
#[cfg(test)]
mod xlsx_dirty_rich_tests;
pub mod xlsx_external_links;
pub mod xlsx_layout;
pub mod xlsx_layout_patch;
#[cfg(feature = "xlsx")]
pub mod xlsx_normalize;
pub mod xlsx_passthrough;
#[cfg(test)]
mod xlsx_passthrough_tests;
#[cfg(feature = "xlsx")]
pub mod xlsx_pivots;
#[cfg(all(test, feature = "xlsx"))]
mod xlsx_pivots_tests;
#[cfg(feature = "xlsx")]
pub mod xlsx_pivots_xml;
pub mod xlsx_read;
pub mod xlsx_rename;
pub mod xlsx_rich_text;
pub mod xlsx_rules;
pub mod xlsx_shared_strings;
pub mod xlsx_source;
pub mod xlsx_workbook;
pub mod xlsx_workbook_patch;
pub mod xlsx_write;
pub mod xlsx_write_charts;

pub use import::*;
pub use xlsx_read::load_xlsx_from_bytes;
pub use xlsx_source::{
    passthrough_report, plan_for, produce_xlsx, retains_snapshot, save_back_message,
    save_back_target, save_message, RegenerateReason, SaveBackTarget, XlsxPlan,
};
pub use xlsx_write::{
    apply_umya_style, convert_to_xlsx, extract_cell_style, get_col_letter, merge_into_original,
};

use botsheet_core::state::{DriveOps, SheetSaveHook, SheetState};
use botsheet_core::types::{SheetSaveOutcome, Spreadsheet};
use std::sync::Arc;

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
        .or_else(|| source_path.strip_suffix(".xls"))
        .or_else(|| source_path.strip_suffix(".ods"))
        .unwrap_or(source_path);
    format!("{base}.gbsheet.xlsx")
}

/// Creates a post-save hook that writes the edited workbook back to Drive.
///
/// #2043 — the destination follows the source snapshot:
/// * an OOXML package that can be patched is written back to the **opened
///   file** (`source_path`); the zip-level passthrough copies every part it
///   does not model, so charts, comments, conditional formats and images
///   survive;
/// * anything else (`.ods`/`.xls` snapshot, or no snapshot at all) goes to the
///   `<name>.gbsheet.xlsx` sibling so a rebuilt workbook never replaces the
///   original — [`save_back_message`] names that file for the user.
///
/// A failed patch returns the error instead of silently regenerating: the
/// original stays untouched and the caller reports it (#2043).
///
/// The source coordinates persisted in the working copy are re-authorised
/// against the owner's tenant on every save (#3173): a foreign or stale source
/// is refused and the working copy is left intact. The write itself runs
/// asynchronously via tokio::spawn (fire-and-forget) so the sync closure never
/// blocks the tokio runtime on the upload.
pub fn create_save_back_hook(drive: Arc<dyn DriveOps>) -> SheetSaveHook {
    Arc::new(move |sheet: &Spreadsheet| {
        let Some(target) = save_back_target(sheet) else {
            return Ok(SheetSaveOutcome::default());
        };

        // #3173 — the working copy carries the source coordinates, which are
        // request data and carry no authority. Re-authorise them against the
        // owner's tenant on every save so a stale or foreign source can never
        // be overwritten; a refusal leaves the working copy and the source
        // untouched.
        let bucket = crate::tenant_access::ensure_source_writable(
            &sheet.owner_id,
            &target.bucket,
            &target.path,
        )
        .map_err(|_| {
            log::warn!(
                "sheet save-back: refused write to {}/{} for owner {}",
                target.bucket,
                target.path,
                sheet.owner_id
            );
            "Access denied: the source workbook is not writable by this tenant".to_string()
        })?;

        // Bytes are produced synchronously so a patch failure surfaces here
        // rather than turning into a silent, lossy rebuild.
        let produced = produce_xlsx(sheet)?;
        if let Some(reason) = produced.plan.regenerate_reason() {
            log::warn!(
                "sheet save-back regenerated {} from the model: {}",
                target.path,
                reason.description()
            );
            // #3192 — a rebuilt package carries no pivot parts; name the loss
            // instead of dropping the pivots silently.
            if let Some(report) =
                botsheet_core::types::PivotReport::from_worksheets(&sheet.worksheets)
            {
                log::warn!(
                    "sheet save-back lost {} pivot table(s) on regenerate: {}",
                    report.pivots,
                    report.summary()
                );
            }
        }
        // #3265 — a degraded passthrough names the parts it could not keep; the
        // save still succeeds and the response carries the same report.
        if produced.report.is_degraded() {
            log::warn!(
                "sheet save-back of {} degraded: {} ({})",
                target.path,
                produced.report.summary(),
                produced.report.warning_codes()
            );
        }
        let outcome = if produced.plan == XlsxPlan::Preserve {
            SheetSaveOutcome::preserved(produced.report)
        } else {
            // A rebuilt workbook writes every cell; there is no passthrough
            // report to name.
            SheetSaveOutcome::default()
        };

        let d = drive.clone();
        let dest_path = target.path.clone();
        let xlsx_bytes = produced.bytes;
        // GHSA-7g4m-qrx4-c49j — the workbook bytes replace whatever a live
        // public link resolves for this key, so the link is revoked before the
        // upload starts. Fail closed: a failed revocation aborts the save-back.
        revoke_public_links(&bucket, &dest_path)?;
        tokio::spawn(async move {
            if let Err(e) = d
                .put_object(
                    &bucket,
                    &dest_path,
                    xlsx_bytes,
                    "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
                )
                .await
            {
                log::error!("Failed to save xlsx back to Drive ({dest_path}): {e}");
            }
        });

        Ok(outcome)
    })
}
