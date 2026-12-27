mod csv;
mod odf;
mod xlsx;

pub use csv::parse_csv_to_worksheets;
pub use odf::{is_odf_spreadsheet, parse_ods_to_worksheets};
pub use xlsx::parse_xlsx_to_worksheets;
pub(crate) use xlsx::parse_xlsx_to_worksheets_after_preflight;

use crate::types::Spreadsheet;
use botcore::{ImportSize, WorkClass};
use botsheet_core::types::{ChartReport, ImportReport, PivotReport, RichTextReport};

use chrono::Utc;
use std::collections::HashMap;
use uuid::Uuid;

/// Maps umya sheet state to the model visibility string (`None` = visible).
fn sheet_visibility(sheet: &umya_spreadsheet::Worksheet) -> Option<String> {
    use umya_spreadsheet::structs::SheetStateValues;
    match sheet.state() {
        SheetStateValues::Hidden => Some("hidden".to_string()),
        SheetStateValues::VeryHidden => Some("veryHidden".to_string()),
        SheetStateValues::Visible => None,
    }
}

pub fn create_new_spreadsheet(owner_id: &str) -> Spreadsheet {
    Spreadsheet {
        id: Uuid::new_v4().to_string(),
        name: "Untitled Spreadsheet".to_string(),
        owner_id: owner_id.to_string(),
        worksheets: vec![crate::types::Worksheet {
            name: "Sheet1".to_string(),
            data: HashMap::new(),
            column_widths: None,
            row_heights: None,
            frozen_rows: None,
            frozen_cols: None,
            merged_cells: None,
            filters: None,
            hidden_rows: None,
            validations: None,
            conditional_formats: None,
            charts: None,
            comments: None,
            protection: None,
            array_formulas: None,
            tables: None,
            hidden_columns: None,
            sheet_state: None,
            hyperlinks: None,
            print_setup: None,
            autofilter: None,
            row_page_breaks: None,
            column_page_breaks: None,
            images: None,
            print_areas: None,
            rich_text: None,
            pivots: None,
        }],
        created_at: Utc::now(),
        updated_at: Utc::now(),
        named_ranges: None,
        external_links: None,
        source_bucket: None,
        source_path: None,
        source_bytes: None,
        acl: HashMap::new(),
    }
}

/// Member order is arbitrary. A narrow byte search avoids copying ordinary
/// XLSX/ODS packages. A match is only a hint until the bounded directory
/// reader confirms a real workbook member without inflating any payload.
fn has_binary_workbook(bytes: &[u8]) -> bool {
    const MEMBER: &str = "xl/workbook.bin";
    let limits = botooxml::Limits::default();
    if limits.check_input_len(bytes.len()).is_err()
        || !bytes.windows(MEMBER.len()).any(|chunk| chunk == MEMBER.as_bytes())
    {
        return false;
    }
    botooxml::ZipArchive::parse(bytes.to_vec(), &limits)
        .is_ok_and(|zip| zip.find_normalized(MEMBER).is_some())
}

pub fn detect_spreadsheet_format(bytes: &[u8]) -> &'static str {
    if bytes.len() >= 4 {
        if &bytes[0..4] == b"PK\x03\x04" {
            if has_binary_workbook(bytes) {
                return "xlsb";
            }
            let content_str = String::from_utf8_lossy(&bytes[0..4096.min(bytes.len())]);
            if content_str.contains("xl/") || content_str.contains("[Content_Types].xml") {
                return "xlsx";
            }
            if content_str.contains("content.xml") || content_str.contains("mimetype") {
                return "ods";
            }
            return "zip";
        }
        if bytes[0] == 0xD0 && bytes[1] == 0xCF {
            return "xls";
        }
    }

    let text = String::from_utf8_lossy(&bytes[0..100.min(bytes.len())]);
    if text.contains('\t') && text.lines().count() > 1 {
        return "tsv";
    }
    if text.contains(',') && text.lines().count() > 1 {
        return "csv";
    }

    "unknown"
}

pub fn import_spreadsheet_bytes(
    bytes: &[u8],
    filename: &str,
    owner_id: &str,
) -> Result<Spreadsheet, String> {
    import_spreadsheet_bytes_with_report(bytes, filename, owner_id).map(|(sheet, _)| sheet)
}

/// Import with the fidelity report of the container format (#3194, #3192, #3193).
///
/// Legacy binary workbooks cannot carry every feature into the model; the typed
/// [`ImportReport`] says which ones made it and which ones were dropped, so the
/// caller can surface that instead of discarding it silently. OOXML imports
/// attach the pivot, chart and rich-text fidelity reports when the workbook
/// carries those features. ODS/CSV imports return `None`: they keep their own
/// fidelity guarantees.
pub fn import_spreadsheet_bytes_with_report(
    bytes: &[u8],
    filename: &str,
    owner_id: &str,
) -> Result<(Spreadsheet, Option<ImportReport>), String> {
    // #2530 — shared pure budget gate, applied before any parser builds its
    // in-memory workbook/grid. The row dimension is re-checked by the
    // streaming pre-scan in `xlsx.rs` and by the CSV parser once known.
    let budget = crate::handlers::admission::import_budget(WorkClass::SheetsImport);
    if let Err(error) = budget.check(ImportSize {
        bytes: bytes.len() as u64,
        ..ImportSize::default()
    }) {
        return Err(error.message());
    }

    let ext = filename.rsplit('.').next().unwrap_or("").to_lowercase();
    let detected = detect_spreadsheet_format(bytes);

    let mut import_report = None;
    let mut worksheets = match detected {
        "xlsx" | "xlsm" => {
            let mut worksheets = parse_xlsx_to_worksheets(bytes, "xlsx")?;
            super::xlsx_rules_context::resolve_workbook_rules(bytes, &mut worksheets);
            // #3192/#3193 — pivots, charts and rich text are modelled now. The
            // response names which features reached the model and which survive
            // only as passthrough bytes.
            let mut report = ImportReport::new("xlsx");
            let mut has_fidelity = false;
            if let Some(pivot_report) = PivotReport::from_worksheets(&worksheets) {
                log::info!("xlsx pivot fidelity: {}", pivot_report.summary());
                report = report.with_pivots(pivot_report);
                has_fidelity = true;
            }
            if let Some(chart_report) = ChartReport::from_worksheets(&worksheets) {
                log::info!("xlsx chart fidelity: {}", chart_report.summary());
                report = report.with_charts(chart_report);
                has_fidelity = true;
            }
            if let Some(mut rich_text_report) = RichTextReport::from_worksheets(&worksheets) {
                if super::xlsx_rich_text::has_phonetic_runs(bytes) {
                    rich_text_report = rich_text_report.with_phonetic(true);
                }
                log::info!("xlsx rich-text fidelity: {}", rich_text_report.summary());
                report = report.with_rich_text(rich_text_report);
                has_fidelity = true;
            }
            if has_fidelity {
                import_report = Some(report);
            }
            worksheets
        }
        "xls" | "xlsb" => {
            let import = super::import_binary::parse_binary_with_report(bytes, detected)
                .map_err(|error| error.message())?;
            log::info!("binary import: {}", import.report.summary());
            import_report = Some(import.report);
            import.worksheets
        }
        "ods" => odf::parse_ods_to_worksheets(bytes)?,
        "csv" => parse_csv_to_worksheets(bytes, b',', "Sheet1")?,
        "tsv" => parse_csv_to_worksheets(bytes, b'\t', "Sheet1")?,
        _ => {
            if ext == "csv" {
                parse_csv_to_worksheets(bytes, b',', "Sheet1")?
            } else if ext == "tsv" || ext == "txt" {
                parse_csv_to_worksheets(bytes, b'\t', "Sheet1")?
            } else if ext == "ods" {
                odf::parse_ods_to_worksheets(bytes)?
            } else {
                return Err(format!("Unsupported format: {detected}"));
            }
        }
    };

    let raw_filename = filename.rsplit('/').next().unwrap_or(filename);
    let suffix = format!(".{ext}");
    let name = raw_filename
        .strip_suffix(&suffix)
        .unwrap_or(raw_filename)
        .to_string();

    // A generated package carries formulas without cached results; without
    // this pass the grid shows labels and empty cells (#2152 follow-up).
    let recalculated = botsheet_core::recalc::recalculate_if_needed(&mut worksheets);
    if recalculated > 0 {
        log::info!("import recalculated {recalculated} formula cells");
    }
    let refreshed = botsheet_core::chart_data::refresh_chart_data(&mut worksheets);
    if refreshed > 0 {
        log::info!("import refreshed {refreshed} chart series");
    }

    Ok((
        Spreadsheet {
            id: Uuid::new_v4().to_string(),
            name,
            owner_id: owner_id.to_string(),
            worksheets,
            created_at: Utc::now(),
            updated_at: Utc::now(),
            named_ranges: None,
            external_links: super::xlsx_external_links::extract_external_links(bytes),
            source_bucket: None,
            source_path: None,
            // #2043 — retain the uploaded package so a later save patches the
            // original (charts, comments, conditional formats, images survive)
            // instead of rebuilding the workbook from the model. `csv`/`tsv` are
            // plain text with no package to patch.
            source_bytes: if super::xlsx_source::retains_snapshot(detected) {
                Some(bytes.to_vec())
            } else {
                None
            },
            acl: HashMap::new(),
        },
        import_report,
    ))
}
