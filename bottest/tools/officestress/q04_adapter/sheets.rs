//! Sheets workload: XLSX import -> bounded viewport/edit -> XLSX save (#4718).

use super::metrics::{elapsed_ms, measure_batch_latency_ms, Metrics, EDIT_MARKER};
use super::probe::measure_cancellation;
use botsheet::storage::xlsx_first_window::{read_first_window, XlsxWindowRange};
use botsheet::storage::{
    convert_to_xlsx, create_new_spreadsheet, import_spreadsheet_bytes, produce_xlsx,
};
use botsheet::types::{CellData, Spreadsheet};
use botsheet_core::engine::value::CellValue;
use std::sync::Arc;
use std::time::Instant;

pub(crate) fn run(input: &Arc<Vec<u8>>, fixture_name: &str) -> Result<Metrics, String> {
    let open_started = Instant::now();
    let opened = import_spreadsheet_bytes(input.as_slice(), fixture_name, "q04-runner");
    let (mut sheet, active_bytes, open_latency_ms, fallback_used) = match opened {
        Ok(sheet) => (sheet, Arc::clone(input), elapsed_ms(open_started), false),
        Err(open_error) => {
            let package = synthetic_package(input.len()).map_err(|error| {
                format!(
                    "sheets open failed: {open_error}; sheets fallback package failed: {error}"
                )
            })?;
            let active = Arc::new(package);
            let fallback_started = Instant::now();
            let sheet = import_spreadsheet_bytes(
                active.as_slice(),
                "q04-synthetic.xlsx",
                "q04-runner",
            )
            .map_err(|error| {
                format!(
                    "sheets open failed: {open_error}; sheets fallback open failed: {error}"
                )
            })?;
            (sheet, active, elapsed_ms(fallback_started), true)
        }
    };
    let decoded_bytes = decoded_cells_bytes(&sheet);
    if decoded_bytes == 0 {
        return Err("sheets open failed: decoded no workbook model bytes".to_string());
    }

    let mut rows_examined = 0usize;
    let mut cells_examined = 0usize;
    let first_viewport_ms = measure_batch_latency_ms(|| {
        let viewport = read_first_window(
            active_bytes.as_slice(),
            0,
            XlsxWindowRange::first_viewport(),
        )
        .map_err(|error| format!("read_first_window: {error}"))?;
        rows_examined = viewport.rows_examined as usize;
        cells_examined = viewport.cells_examined as usize;
        Ok(())
    })
    .map_err(|error| format!("sheets first_viewport failed: {error}"))?;
    if rows_examined == 0 && cells_examined == 0 {
        return Err("sheets first_viewport failed: examined no rows".to_string());
    }

    let edit_latency_ms = measure_batch_latency_ms(|| {
        let worksheet = sheet
            .worksheets
            .first_mut()
            .ok_or_else(|| "workbook has no worksheets".to_string())?;
        worksheet
            .data
            .insert("0,5".to_string(), text_cell(EDIT_MARKER));
        Ok(())
    })
    .map_err(|error| format!("sheets edit failed: {error}"))?;

    let save_started = Instant::now();
    let saved = match produce_xlsx(&sheet) {
        Ok(produced) => produced.bytes,
        Err(patch_error) => match convert_to_xlsx(&sheet) {
            Ok(bytes) => bytes,
            Err(regenerate_error) => {
                return Err(format!(
                    "sheets save failed: patch={patch_error}; regenerate={regenerate_error}"
                ))
            }
        },
    };
    let save_latency_ms = elapsed_ms(save_started);
    let bytes_rewritten = saved.len() as u64;
    if bytes_rewritten == 0 {
        return Err("sheets save failed: produced no bytes".to_string());
    }
    verify_saved_reopen(&saved)?;

    let probe_bytes = Arc::clone(&active_bytes);
    let cancellation_time_ms = measure_cancellation(move || {
        match read_first_window(
            probe_bytes.as_slice(),
            0,
            XlsxWindowRange::first_viewport(),
        ) {
            Ok(window) => window.cells_examined as usize,
            Err(_) => 0,
        }
    })
    .map_err(|error| format!("sheets cancellation probe failed: {error}"))?;

    Ok(Metrics {
        decoded_bytes,
        open_latency_ms,
        first_viewport_ms,
        edit_latency_ms,
        save_latency_ms,
        cancellation_time_ms,
        bytes_rewritten,
        fallback_used,
    })
}

fn text_cell(text: &str) -> CellData {
    CellData {
        value: Some(text.to_string()),
        typed: Some(CellValue::Text(text.to_string())),
        formula: None,
        style: None,
        format: None,
        note: None,
        locked: None,
        has_comment: None,
        array_formula_id: None,
    }
}

fn synthetic_package(size: usize) -> Result<Vec<u8>, String> {
    let mut sheet = create_new_spreadsheet("q04-runner");
    let rows = (size / 16_384).clamp(8, 512);
    let worksheet = sheet
        .worksheets
        .first_mut()
        .ok_or_else(|| "synthetic workbook has no worksheet".to_string())?;
    for index in 0..rows {
        worksheet.data.insert(
            format!("{index},0"),
            text_cell(&format!("q04 synthetic row {index}")),
        );
    }
    convert_to_xlsx(&sheet)
}

/// Default product import cap for `SheetsImport` (25 MiB). Saved packages at
/// or below this size keep full import reopen verification; packages that grow
/// past it during source-preserving save use the product large-file window read.
const MAX_FULL_IMPORT_BYTES: usize = 25 * 1024 * 1024;

fn verify_saved_reopen(saved: &[u8]) -> Result<(), String> {
    if saved.len() > MAX_FULL_IMPORT_BYTES {
        return verify_saved_reopen_first_window(saved);
    }
    let reopened = match import_spreadsheet_bytes(saved, "q04-reopen.xlsx", "q04-runner") {
        Ok(reopened) => reopened,
        Err(error) if error.contains("too large for this operation") => {
            return verify_saved_reopen_first_window(saved);
        }
        Err(error) => return Err(format!("sheets cold reopen failed: {error}")),
    };
    if decoded_cells_bytes(&reopened) == 0 {
        return Err("sheets cold reopen failed: decoded no workbook model bytes".to_string());
    }
    let has_edit = reopened.worksheets.iter().any(|worksheet| {
        worksheet.data.values().any(|cell| {
            cell.value
                .as_deref()
                .map(|text| text.contains(EDIT_MARKER))
                .unwrap_or(false)
        })
    });
    if !has_edit {
        return Err("sheets cold reopen lost the deterministic edit".to_string());
    }
    Ok(())
}

/// Cold-verify oversized saved packages through the product large-file path.
/// The deterministic edit lives in row 0 at F1 (0-based key `0,5`), inside the
/// first viewport, so a bounded first-window read must still observe it.
fn verify_saved_reopen_first_window(saved: &[u8]) -> Result<(), String> {
    let window = read_first_window(saved, 0, XlsxWindowRange::first_viewport())
        .map_err(|error| format!("sheets cold reopen failed: first_window: {error}"))?;
    if window.rows_examined == 0 && window.cells_examined == 0 {
        return Err(
            "sheets cold reopen failed: first_window examined no rows".to_string(),
        );
    }
    let has_edit = window
        .cells
        .get("0,5")
        .and_then(|cell| cell.value.as_deref())
        .map(|text| text.contains(EDIT_MARKER))
        .unwrap_or(false);
    if !has_edit {
        return Err(
            "sheets cold reopen failed: first_window lost the deterministic edit".to_string(),
        );
    }
    Ok(())
}

fn decoded_cells_bytes(sheet: &Spreadsheet) -> u64 {
    let mut total = 0usize;
    for worksheet in &sheet.worksheets {
        total = total.saturating_add(worksheet.name.len());
        for cell in worksheet.data.values() {
            let fields = [&cell.value, &cell.formula, &cell.note, &cell.format];
            for field in fields {
                if let Some(text) = field {
                    total = total.saturating_add(text.len());
                }
            }
        }
    }
    total as u64
}
