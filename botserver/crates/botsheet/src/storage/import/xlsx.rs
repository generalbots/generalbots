use botcore::{ImportSize, WorkClass};
use botsheet_core::engine::from_xlsx_formula;
use botsheet_core::engine::cell_input::normalize_newlines;
use botsheet_core::engine::value::CellValue;
use std::collections::HashMap;
use super::super::xlsx_first_window::{check_full_grid, MAX_IMPORT_CELLS_PER_SHEET};

/// Fail closed once a worksheet reaches the materialisation cap (#2530).
/// Pure helper so the boundary is unit-testable without building a huge workbook.
fn ensure_within_cell_cap(retained: usize, sheet_name: &str) -> Result<(), String> {
    if retained >= MAX_IMPORT_CELLS_PER_SHEET {
        return Err(format!(
            "worksheet '{sheet_name}' exceeds the {MAX_IMPORT_CELLS_PER_SHEET} cell import limit; \
             split the workbook or export a smaller range"
        ));
    }
    Ok(())
}

pub fn parse_xlsx_to_worksheets(
    bytes: &[u8],
    ext: &str,
) -> Result<Vec<crate::types::Worksheet>, String> {
    parse_xlsx_to_worksheets_inner(bytes, ext, false)
}

/// Same parser for callers that already ran the row/cell preflight
/// (`needs_first_window`) and must not repeat the streaming row pass.
pub(crate) fn parse_xlsx_to_worksheets_after_preflight(
    bytes: &[u8],
    ext: &str,
) -> Result<Vec<crate::types::Worksheet>, String> {
    parse_xlsx_to_worksheets_inner(bytes, ext, true)
}

/// Reads `<calcPr fullCalcOnLoad="1">` from the raw package.
fn workbook_requests_full_recalculation(bytes: &[u8]) -> bool {
    match botcore::office_zip::read_part_text(bytes, "xl/workbook.xml") {
        Ok(Some(xml)) => super::super::xlsx_workbook_meta::WorkbookMeta::parse(&xml, None)
            .ok()
            .is_some_and(|meta| meta.full_calc_on_load),
        _ => false,
    }
}

fn parse_xlsx_to_worksheets_inner(
    bytes: &[u8],
    ext: &str,
    preflight_done: bool,
) -> Result<Vec<crate::types::Worksheet>, String> {
    if ext == "ods" {
        // #2463 — route the drive-open path through the hardened ODF parser
        // too. The legacy `storage/import_ods.rs` ignores repeated
        // columns/rows, has no mimetype check and no embedded-object/XXE
        // refusal; the UI import path already uses this hardened parser.
        return super::odf::parse_ods_to_worksheets(bytes);
    }

    if ext == "xlsx" || ext == "xlsm" || ext == "xls" {
        // Check the upload and grid dimensions before normalising the package
        // or building its workbook DOM.
        let budget = crate::handlers::admission::import_budget(WorkClass::SheetsImport);
        if !preflight_done {
            if let Err(error) = budget.check(ImportSize {
                bytes: bytes.len() as u64,
                ..ImportSize::default()
            }) {
                return Err(error.message());
            }
            check_full_grid(bytes, budget.max_rows)?;
        }

        // Repair the OOXML forms the reader cannot parse (self-closing
        // `<mergeCell/>`, emitted by our own export) and never let a library
        // panic escape into a request handler (#2152).
        // #4249 — legacy reader matches unprefixed SpreadsheetML tags; supply
        // it a read-only view with equivalent prefixed names normalised.
        let package = match super::super::xlsx_normalize::normalise_spreadsheetml_namespaces(bytes)
        {
            Ok(Some(normalised)) => normalised,
            Ok(None) => bytes.to_vec(),
            Err(error) => {
                log::warn!("xlsx namespace normalisation skipped: {error}");
                bytes.to_vec()
            }
        };
        let package = match super::super::xlsx_normalize::normalise_merge_cells(&package) {
            Ok(patched) => patched,
            Err(error) => {
                log::warn!("xlsx normalisation skipped: {error}");
                package
            }
        };
        let parsed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            umya_spreadsheet::reader::xlsx::read_reader(std::io::Cursor::new(package), true)
        }))
        .map_err(|_| log::error!("xlsx reader panicked on this package; treating it as unreadable"))
        .ok();
        if let Some(Ok(workbook)) = parsed {
            let mut worksheets = Vec::new();
            // Chart/dialog/macro sheets are not grid worksheets: umya adds
            // every <sheet> entry to its collection, so filter by the raw
            // workbook relationship type (#4254).
            let worksheet_names = super::super::xlsx_workbook::worksheet_sheet_names(bytes);

            for sheet in workbook.sheet_collection() {
                if let Some(names) = &worksheet_names {
                    if !names.iter().any(|name| name == sheet.name()) {
                        continue;
                    }
                }
                let mut data: HashMap<String, crate::types::CellData> = HashMap::new();

                // Iterate actual cells (umya's map), not the 1..=max bounding box.
                // umya keys the map `(row, col)` (1-based) — destructuring it as
                // `(col, row)` transposed every imported workbook, so formulas
                // referenced mirrored cells and pivots summed the wrong columns
                // (#2152).
                for ((row, col), cell) in sheet.collection_to_hashmap() {
                    let cell = cell.as_ref();
                    let value = normalize_newlines(&cell.value());
                    let formula = if cell.formula().is_empty() {
                        None
                    } else {
                        Some(from_xlsx_formula(&format!("={}", cell.formula())))
                    };

                    if value.is_empty() && formula.is_none() {
                        continue;
                    }
                    // #2530 — fail closed before the per-cell allocations push
                    // RSS past the admission ceiling. Count only cells that
                    // are actually retained (the empty/no-formula check above).
                    ensure_within_cell_cap(data.len(), sheet.name())?;

                    let key = format!("{},{}", row - 1, col - 1);
                    let style = super::super::xlsx_write::extract_cell_style(cell);

                    // Format code (e.g. "$#,##0.00") so the type survives round-trip.
                    let number_format = cell
                        .style()
                        .number_format()
                        .map(|nf| nf.format_code().to_string())
                        .filter(|c| c != "General" && !c.is_empty());

                    // Typed value (#781/#785): keeps the real cell type for
                    // format rendering, sort and filter. A text cell whose
                    // content is numeric-looking (`0123`, a phone number, a
                    // zip code) must stay `Text` — parsing it back from the
                    // display string would turn it into a number and drop a
                    // leading zero.
                    let typed = match cell.raw_value() {
                        umya_spreadsheet::structs::CellRawValue::Numeric(n) => {
                            CellValue::Number(*n)
                        }
                        umya_spreadsheet::structs::CellRawValue::Bool(b) => CellValue::Bool(*b),
                        umya_spreadsheet::structs::CellRawValue::Error(_) => {
                            CellValue::Error(value.clone())
                        }
                        umya_spreadsheet::structs::CellRawValue::String(s) => {
                            CellValue::Text(s.to_string())
                        }
                        umya_spreadsheet::structs::CellRawValue::RichText(_) => {
                            CellValue::Text(value.clone())
                        }
                        umya_spreadsheet::structs::CellRawValue::Empty => CellValue::Empty,
                        umya_spreadsheet::structs::CellRawValue::Lazy(_) => {
                            CellValue::parse(&value)
                        }
                    };

                    data.insert(
                        key,
                        crate::types::CellData {
                            value: if value.is_empty() { None } else { Some(value) },
                            typed: Some(typed),
                            formula,
                            style,
                            format: number_format,
                            note: None,
                            locked: None,
                            has_comment: None,
                            array_formula_id: None,
                        },
                    );
                }
                let layout = super::super::xlsx_layout::extract_layout(sheet);
                let hyperlinks = super::super::xlsx_layout::extract_hyperlinks(sheet);
                let structures = super::super::xlsx_layout::extract_structures(sheet);
                worksheets.push(crate::types::Worksheet {
                    name: sheet.name().to_string(),
                    data,
                    column_widths: layout.column_widths,
                    row_heights: layout.row_heights,
                    frozen_rows: layout.frozen_rows,
                    frozen_cols: layout.frozen_cols,
                    merged_cells: layout.merged_cells,
                    filters: None,
                    hidden_rows: layout.hidden_rows,
                    validations: super::super::xlsx_rules::extract_validations(sheet),
                    conditional_formats: super::super::xlsx_rules::extract_conditional_formats(
                        sheet,
                    ),
                    charts: None,
                    comments: None,
                    protection: None,
                    array_formulas: None,
                    tables: structures.tables,
                    hidden_columns: layout.hidden_columns,
                    sheet_state: super::sheet_visibility(sheet),
                    hyperlinks,
                    print_setup: super::super::xlsx_layout::extract_print_setup(sheet),
                    autofilter: structures.autofilter,
                    row_page_breaks: structures.row_page_breaks,
                    column_page_breaks: structures.column_page_breaks,
                    images: super::super::xlsx_layout::extract_images(sheet),
                    print_areas: None,
                    rich_text: None,
                    pivots: None,
                });
            }

            if !worksheets.is_empty() {
                // The reader can silently drop an otherwise valid empty merge.
                // The package relationship identifies the owning worksheet.
                let raw_merges = super::super::xlsx_layout::import_merge_ranges(bytes);
                for worksheet in &mut worksheets {
                    if let Some(ranges) = raw_merges.get(&worksheet.name) {
                        worksheet.merged_cells = Some(ranges.clone());
                    }
                }
                // Generated packages store formulas without cached results, so
                // the workbook must be calculated before charts resolve their
                // ranges — otherwise every series comes back empty and the
                // dashboard shows blank boxes (#2152).
                // #4252/#4247 — a workbook declaring `fullCalcOnLoad="1"` asks
                // readers to recompute every formula on open. Do that before
                // resolving charts so injected/stale cached results (cells and
                // chart numCache) never survive import or get exported back.
                let recalculated = if workbook_requests_full_recalculation(bytes) {
                    botsheet_core::recalc::recalculate_workbook(&mut worksheets)
                } else {
                    botsheet_core::recalc::recalculate_if_needed(&mut worksheets)
                };
                if recalculated > 0 {
                    log::info!("xlsx import recalculated {recalculated} formula cells");
                }

                #[cfg(feature = "xlsx")]
                if let Ok(format_map) = super::super::format_codes::extract_cell_format_codes(bytes)
                {
                    super::super::format_codes::apply_format_codes(&mut worksheets, &format_map);
                }

                // umya drops charts on read; extract from the raw package.
                #[cfg(feature = "xlsx")]
                match super::super::chart_read::extract_charts(bytes, &worksheets) {
                    Ok(charts_by_ws) => {
                        for (ws_index, charts) in charts_by_ws.into_iter().enumerate() {
                            if !charts.is_empty() {
                                if let Some(ws) = worksheets.get_mut(ws_index) {
                                    ws.charts = Some(charts);
                                }
                            }
                        }
                    }
                    Err(e) => log::warn!("chart extraction skipped: {e}"),
                }

                // Print areas + titles live in workbook defined names (#788 E11).
                // Read the raw workbook.xml because local names are attached to
                // worksheets by umya and a comma in a quoted sheet name must not
                // split the range union (#4264).
                match botcore::office_zip::read_part_text(bytes, "xl/workbook.xml") {
                    Ok(Some(xml)) => {
                        super::super::xlsx_layout::apply_print_definitions_from_xml(
                            &xml,
                            &mut worksheets,
                        );
                    }
                    Ok(None) => {}
                    Err(error) => {
                        log::warn!("xlsx print definition extraction skipped: {error}");
                    }
                }

                // Rich-text runs (E6): umya flattens them, so recover from the
                // raw sharedStrings.xml + sheet parts.
                let rich_text_by_sheet = super::super::xlsx_rich_text::extract_rich_text_all(bytes);
                for (sheet_index, rich_text) in rich_text_by_sheet {
                    if let Some(ws) = worksheets.get_mut(sheet_index) {
                        ws.rich_text = Some(rich_text);
                    }
                }

                // Cell comments / notes (gap 27): recover from xl/commentsN.xml.
                let comments_by_sheet = super::super::xlsx_comments::extract_comments(bytes);
                for (sheet_index, comments) in comments_by_sheet {
                    if let Some(ws) = worksheets.get_mut(sheet_index) {
                        for key in comments.keys() {
                            if let Some(cell) = ws.data.get_mut(key) {
                                cell.has_comment = Some(true);
                            }
                        }
                        ws.comments = Some(comments);
                    }
                }

                // Pivot tables (#3192): umya drops `xl/pivotTables/*` and
                // `xl/pivotCache/*` on read, so parse them from the raw package
                // and attach each definition to the sheet that owns it.
                #[cfg(feature = "xlsx")]
                super::super::xlsx_pivots::attach_pivots(bytes, &mut worksheets);

                return Ok(worksheets);
            }
        }
    }

    Err("Failed to parse spreadsheet".to_string())
}

#[cfg(test)]
#[cfg(feature = "xlsx")]
mod orientation_tests {
    use super::parse_xlsx_to_worksheets;

    /// Builds a three-cell workbook whose shape is asymmetric, so a transposed
    /// import cannot pass: A1 = "Year", B1 = "GDP", A2 = 2024, B2 = 10.5.
    fn sample_workbook() -> Vec<u8> {
        let mut workbook = rust_xlsxwriter::Workbook::new();
        let worksheet = workbook.add_worksheet();
        worksheet.set_name("Data").expect("sheet name");
        worksheet.write_string(0, 0, "Year").expect("A1");
        worksheet.write_string(0, 1, "GDP").expect("B1");
        worksheet.write_number(1, 0, 2024.0).expect("A2");
        worksheet.write_number(1, 1, 10.5).expect("B2");
        // A merged pair: rust_xlsxwriter emits `<mergeCell .../>`, the form the
        // reader used to panic on.
        worksheet
            .merge_range(3, 0, 3, 1, "Header", &rust_xlsxwriter::Format::new())
            .expect("merge");
        workbook.save_to_buffer().expect("xlsx bytes")
    }

    #[test]
    fn multiline_text_round_trip() {
        let mut sheet = crate::storage::create_new_spreadsheet("owner");
        sheet.worksheets = parse_xlsx_to_worksheets(&sample_workbook(), "xlsx").expect("parse");
        let cell = sheet.worksheets[0].data.get_mut("0,0").expect("A1");
        cell.value = Some("first\r\nsecond".into());
        cell.typed = Some(botsheet_core::engine::CellValue::Text("first\r\nsecond".into()));
        let bytes = crate::storage::convert_to_xlsx(&sheet).expect("export");
        let reloaded = parse_xlsx_to_worksheets(&bytes, "xlsx").expect("reopen");
        assert_eq!(reloaded[0].data["0,0"].value.as_deref(), Some("first\nsecond"));
    }

    #[test]
    fn keeps_row_column_orientation() {
        let worksheets = parse_xlsx_to_worksheets(&sample_workbook(), "xlsx").expect("parse");
        assert_eq!(worksheets.len(), 1);
        let data = &worksheets[0].data;
        assert_eq!(
            data.get("0,0").and_then(|cell| cell.value.clone()),
            Some("Year".to_string()),
            "A1 must stay at row 0 col 0"
        );
        assert_eq!(
            data.get("0,1").and_then(|cell| cell.value.clone()),
            Some("GDP".to_string()),
            "B1 must stay at row 0 col 1"
        );
        assert_eq!(
            data.get("1,0").and_then(|cell| cell.value.clone()),
            Some("2024".to_string()),
            "A2 must stay at row 1 col 0"
        );
        assert_eq!(
            data.get("1,1").and_then(|cell| cell.value.clone()),
            Some("10.5".to_string()),
            "B2 must stay at row 1 col 1"
        );
    }

    #[test]
    fn import_cell_cap_fails_closed_at_the_boundary() {
        use super::{ensure_within_cell_cap, MAX_IMPORT_CELLS_PER_SHEET};
        // Just under the cap is admitted; at and above it are refused with an
        // actionable message naming the sheet and the limit (#2530).
        assert!(ensure_within_cell_cap(MAX_IMPORT_CELLS_PER_SHEET - 1, "Data").is_ok());
        let at = ensure_within_cell_cap(MAX_IMPORT_CELLS_PER_SHEET, "Data").expect_err("at cap");
        assert!(at.contains("Data"));
        assert!(at.contains("250000"));
        assert!(at.contains("split the workbook"));
        assert!(ensure_within_cell_cap(MAX_IMPORT_CELLS_PER_SHEET + 1, "Data").is_err());
    }

    #[test]
    fn direct_import_rejects_a_dense_namespaced_worksheet_before_parsing() {
        use std::io::{Cursor, Write};

        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file("xl/worksheets/sheet1.xml", zip::write::SimpleFileOptions::default())
            .expect("worksheet part");
        zip.write_all(b"<m:worksheet><m:row>").expect("row start");
        let cells = "<m:c/>".repeat(super::MAX_IMPORT_CELLS_PER_SHEET + 1);
        zip.write_all(cells.as_bytes()).expect("dense grid");
        zip.write_all(b"</m:row></m:worksheet>").expect("row end");
        let bytes = zip.finish().expect("workbook fixture").into_inner();
        let outcome = crate::storage::import::import_spreadsheet_bytes(&bytes, "dense.xlsx", "fixture");
        assert!(matches!(outcome, Err(message) if message.contains("250000 cell-per-worksheet")));
    }

    #[test]
    fn reads_merged_ranges_without_panicking() {
        // rust_xlsxwriter emits self-closing `<mergeCell/>`; the reader used to
        // panic on it before the package normalisation step (#2152).
        let worksheets = parse_xlsx_to_worksheets(&sample_workbook(), "xlsx").expect("parse");
        assert!(!worksheets.is_empty());
        assert!(worksheets[0].data.contains_key("0,0"));
    }
}
