//! #3194 — legacy binary imports keep layout and report what they drop.
//!
//! The fixture is a real BIFF8 file produced with `xlwt` (structure written by
//! an independent implementation, not by our own writer):
//!
//! ```text
//! sheet "Styled"      A1  "Quarterly Report"  bold + italic + red font (12 pt),
//!                                              solid yellow fill, centred,
//!                                              number format #,##0.00
//!                     A2  1234.5               number format $#,##0.00
//!                     B2  "plain"              no explicit style
//!                     A4  "Merged Block"       merged A4:B5 (rows 3-4, cols 0-1)
//!                     column A width 30, row 2 height 30 pt, panes frozen at B2
//! sheet "HiddenData"  hidden, A1 "secret"
//! ```

use super::limits::BinaryLimits;
use super::{parse_binary_with_limits, DROPPED_BIFF8, DROPPED_XLSB};
use botsheet_core::types::{DropReason, ImportFeature};

const STYLED_XLS: &[u8] = include_bytes!("fixtures/styles.xls");

fn import_styled() -> super::BinaryImport {
    match parse_binary_with_limits(STYLED_XLS, "xls", &BinaryLimits::for_tests()) {
        Ok(import) => import,
        Err(error) => panic!("fixture import failed: {error}"),
    }
}

fn styled_sheet(import: &super::BinaryImport) -> &botsheet_core::types::Worksheet {
    match import
        .worksheets
        .iter()
        .find(|sheet| sheet.name == "Styled")
    {
        Some(sheet) => sheet,
        None => panic!("fixture must contain the Styled sheet"),
    }
}

#[test]
fn a_styled_legacy_workbook_round_trips_into_the_model() {
    let import = import_styled();
    let sheet = styled_sheet(&import);

    let title = match sheet.data.get("0,0") {
        Some(cell) => cell,
        None => panic!("A1 must be imported"),
    };
    let style = match title.style.as_ref() {
        Some(style) => style,
        None => panic!("A1 must carry the bold/filled style, got {title:?}"),
    };
    assert_eq!(style.font_weight.as_deref(), Some("bold"));
    assert_eq!(style.font_style.as_deref(), Some("italic"));
    assert_eq!(style.color.as_deref(), Some("#FF0000"), "red font");
    assert_eq!(style.background.as_deref(), Some("#FFFF00"), "yellow fill");
    assert_eq!(style.text_align.as_deref(), Some("center"));
    assert_eq!(style.font_size, Some(12));
    assert_eq!(
        title.format.as_deref(),
        Some("#,##0.00"),
        "the XF number format must survive"
    );

    let money = match sheet.data.get("1,0") {
        Some(cell) => cell,
        None => panic!("A2 must be imported"),
    };
    assert_eq!(money.format.as_deref(), Some("$#,##0.00"));

    assert_eq!(
        sheet.merged_cells.as_ref().map(|merges| merges.len()),
        Some(1),
        "the merged range must survive"
    );
    let merged = match sheet
        .merged_cells
        .as_ref()
        .and_then(|merges| merges.first())
    {
        Some(merged) => merged,
        None => panic!("A4:B5 must be merged"),
    };
    assert_eq!(
        (
            merged.start_row,
            merged.start_col,
            merged.end_row,
            merged.end_col
        ),
        (3, 0, 4, 1)
    );
    assert_eq!(
        sheet
            .column_widths
            .as_ref()
            .and_then(|widths| widths.get(&0)),
        Some(&30),
        "column A is 30 characters wide"
    );
    assert_eq!(
        sheet
            .row_heights
            .as_ref()
            .and_then(|heights| heights.get(&1)),
        Some(&30),
        "row 2 is 30 points tall"
    );
    assert_eq!(sheet.frozen_rows, Some(1));
    assert_eq!(sheet.frozen_cols, Some(1));
}

#[test]
fn sheet_metadata_survives_the_import() {
    let import = import_styled();
    let hidden = match import
        .worksheets
        .iter()
        .find(|sheet| sheet.name == "HiddenData")
    {
        Some(sheet) => sheet,
        None => panic!("the hidden sheet must be imported too"),
    };
    assert_eq!(
        hidden.sheet_state.as_deref(),
        Some("hidden"),
        "BOUNDSHEET visibility must reach the model"
    );
    assert!(hidden.data.contains_key("0,0"), "its values stay readable");
}

#[test]
fn default_formatting_degrades_to_no_style() {
    let import = import_styled();
    let sheet = styled_sheet(&import);
    let plain = match sheet.data.get("1,1") {
        Some(cell) => cell,
        None => panic!("B2 must be imported"),
    };
    assert!(
        plain.style.is_none(),
        "a cell without explicit formatting stays unstyled, got {:?}",
        plain.style
    );
    assert!(
        plain.format.is_none(),
        "a General cell carries no format code"
    );
    assert_eq!(plain.value.as_deref(), Some("plain"));
}

#[test]
fn a_dangling_style_reference_is_ignored_not_guessed() {
    // An XF index past the workbook's table is real-world corruption; the
    // importer must keep the value and skip the style.
    let mut worksheet = botsheet_core::types::Worksheet {
        name: "Data".to_string(),
        ..botsheet_core::types::Worksheet::default()
    };
    worksheet.data.insert("0,0".to_string(), Default::default());
    let mut layout = super::biff8::SheetLayout::default();
    layout.cell_xfs.insert((0, 0), u16::MAX);
    let counts = super::calamine_cells::apply_layout(
        &mut worksheet,
        &layout,
        &super::biff8_style::StyleTable::default(),
    );
    assert_eq!(counts.styled, 0);
    assert_eq!(counts.formatted, 0);
    let cell = match worksheet.data.get("0,0") {
        Some(cell) => cell,
        None => panic!("the cell must be retained"),
    };
    assert!(cell.style.is_none());
}

#[test]
fn the_report_names_every_dropped_feature() {
    let import = import_styled();
    let report = &import.report;
    assert_eq!(report.format, "xls");
    assert!(
        report.kept_count(ImportFeature::CellStyles) > 0,
        "bold + fill + format must be reported as kept"
    );
    assert_eq!(
        report.kept_count(ImportFeature::MergedCells),
        1,
        "the merged range is reported as kept"
    );
    assert_eq!(report.kept_count(ImportFeature::ColumnWidths), 1);
    assert_eq!(report.kept_count(ImportFeature::RowHeights), 1);
    assert_eq!(report.kept_count(ImportFeature::FrozenPanes), 1);
    assert_eq!(report.kept_count(ImportFeature::SheetNames), 2);
    assert_eq!(report.kept_count(ImportFeature::SheetVisibility), 1);
    assert_eq!(
        report.kept_count(ImportFeature::Values),
        5,
        "four cells on Styled plus the hidden sheet's cell"
    );
    assert_eq!(report.kept_count(ImportFeature::Formulas), 0);
    assert_eq!(
        report.kept_count(ImportFeature::CellStyles),
        5,
        "A1, the merged block and its three blank cells carry the bold style"
    );
    assert!(
        report.kept_count(ImportFeature::NumberFormats) >= 2,
        "A1 (#,##0.00) and A2 ($#,##0.00) must be counted"
    );
    assert_eq!(
        report.drop_reason(ImportFeature::Charts),
        Some(DropReason::NotModelled),
        "a legacy chart is named, never silently discarded"
    );
    assert_eq!(
        report.drop_reason(ImportFeature::PivotTables),
        Some(DropReason::NotModelled)
    );
    assert_eq!(
        report.drop_reason(ImportFeature::Tables),
        Some(DropReason::NotInFormat)
    );
    let summary = report.summary();
    assert!(summary.contains("charts(not_modelled)"), "{summary}");
    assert!(summary.contains("merged_cells=1"), "{summary}");

    // Every dropped feature must come with a reason, and the `.xlsb` table must
    // name the stylesheets the reader cannot expose.
    assert!(DROPPED_BIFF8
        .iter()
        .all(|(_, reason)| *reason != DropReason::OverLimit));
    assert!(DROPPED_XLSB
        .iter()
        .any(|(feature, reason)| *feature == ImportFeature::CellStyles
            && *reason == DropReason::NotInFormat));
}

#[test]
fn an_oversized_workbook_is_refused_with_a_typed_error() {
    let mut limits = BinaryLimits::for_tests();
    limits.max_bytes = 16;
    match parse_binary_with_limits(STYLED_XLS, "xls", &limits) {
        Err(error) => {
            assert_eq!(error.code(), "error-file-too-large");
            assert!(error.message().contains("import limit"), "{error}");
        }
        Ok(_) => panic!("an over-size upload must be refused"),
    }
}

#[test]
fn an_over_cell_workbook_is_refused_with_a_typed_error() {
    let mut limits = BinaryLimits::for_tests();
    limits.max_cells_per_sheet = 1;
    match parse_binary_with_limits(STYLED_XLS, "xls", &limits) {
        Err(error) => {
            assert_eq!(error.code(), "error-file-import-limit");
            let message = error.message();
            assert!(message.contains("Styled"), "names the sheet: {message}");
            assert!(message.contains("cell import limit"), "{message}");
        }
        Ok(_) => panic!("an over-cell worksheet must be refused"),
    }
}

#[test]
fn a_corrupt_xlsb_is_a_typed_error_not_a_panic() {
    match parse_binary_with_limits(b"PK\x03\x04 not really a package", "xlsb", &limits()) {
        Err(error) => assert!(
            matches!(
                error.code(),
                "error-file-unreadable" | "error-file-import-limit"
            ),
            "unexpected code {}",
            error.code()
        ),
        Ok(_) => panic!("a corrupt package must not import"),
    }
}

fn limits() -> BinaryLimits {
    BinaryLimits::for_tests()
}
