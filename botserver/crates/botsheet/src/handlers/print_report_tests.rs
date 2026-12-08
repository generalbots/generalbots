//! Contract expectations for `POST /api/sheet/print-report` (#3200, #3304):
//! typed refusals, page-setup resolution, the download headers and a whole
//! sheet rendering to a readable PDF.

use super::*;
use crate::types::{PrintSetup, PrintTitles};
use botsheet_core::types::CellData;
use chrono::Utc;
use std::collections::HashMap;

fn sheet(name: &str) -> Spreadsheet {
    Spreadsheet {
        id: "sheet-1".to_string(),
        name: name.to_string(),
        owner_id: "owner".to_string(),
        worksheets: Vec::new(),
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

#[test]
fn an_invalid_range_refuses_with_422_and_a_stable_code() {
    let (status, Json(body)) = unprocessable(ReportError::InvalidRange);
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["code"], "invalid_range");
    assert!(body["error"].as_str().is_some_and(|text| text.contains("A1")));

    let (status, Json(body)) = unprocessable(ReportError::InvalidWorksheet);
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["code"], "invalid_worksheet");
}

#[test]
fn an_unknown_workbook_refuses_with_404() {
    let (status, Json(body)) = not_found("The workbook could not be loaded");
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["code"], "sheet_not_found");
}

#[test]
fn repeated_title_rows_parse_only_forward_one_based_spans() {
    assert_eq!(parse_row_span("1:3"), Some((0, 2)));
    assert_eq!(parse_row_span("2"), Some((1, 1)));
    assert_eq!(parse_row_span(" 1 : 2 "), Some((0, 1)));
    assert_eq!(parse_row_span("0:2"), None);
    assert_eq!(parse_row_span("5:2"), None);
    assert_eq!(parse_row_span("1:200"), None);
    assert_eq!(parse_row_span(""), None);
    assert_eq!(parse_row_span("rows"), None);
}

#[test]
fn the_download_name_is_ascii_and_names_the_printed_range() {
    let range = ReportRange::parse("B2:H60").expect("range");
    assert_eq!(
        download_name("Relatório Q1", range),
        "relat_rio_q1-b2-h60.pdf"
    );
    assert_eq!(download_name("  ", range), "report-b2-h60.pdf");
}

#[test]
fn the_response_declares_type_length_filename_and_range() {
    let range = ReportRange::parse("B2:H60").expect("range");
    let body = b"%PDF-1.4 body".to_vec();
    let (headers, bytes) = pdf_download(&sheet("Relatório Q1"), range, body).expect("headers");
    assert_eq!(headers[header::CONTENT_TYPE], "application/pdf");
    assert_eq!(headers[header::CONTENT_LENGTH], "13");
    assert_eq!(headers["x-gb-sheet-print-range"], "B2:H60");
    let disposition = headers[header::CONTENT_DISPOSITION]
        .to_str()
        .expect("ascii header");
    assert!(disposition.starts_with("attachment;"));
    assert!(disposition.contains("relat_rio_q1-b2-h60.pdf"), "{disposition}");
    assert_eq!(bytes.len(), 13);
}

#[test]
fn the_dialog_payload_deserializes_with_defaults() {
    let raw = r#"{"id":"abc","range":"A1:H60","scale_mode":"fit","fit_to_width":1}"#;
    let request: PrintReportRequest = serde_json::from_str(raw).expect("payload");
    assert_eq!(request.id, "abc");
    assert_eq!(request.range, "A1:H60");
    assert_eq!(request.worksheet, None);
    assert_eq!(request.orientation, None);
    assert_eq!(request.page_numbers, None);
}

#[test]
fn the_request_overrides_the_stored_page_setup() {
    let mut worksheet = Worksheet::default();
    worksheet.print_setup = Some(PrintSetup {
        orientation: Some("portrait".to_string()),
        paper_size: Some(9),
        fit_to_width: Some(1),
        print_titles: Some(PrintTitles {
            rows: Some("1:2".to_string()),
            columns: None,
        }),
        ..PrintSetup::default()
    });
    let request = PrintReportRequest {
        id: "abc".to_string(),
        range: "A1:H60".to_string(),
        orientation: Some("landscape".to_string()),
        paper: Some("Legal".to_string()),
        scale_mode: Some("percent".to_string()),
        percent: Some(75),
        repeat_rows: Some("3:4".to_string()),
        gridlines: Some(true),
        ..PrintReportRequest::default()
    };
    let options = report_options(&request, &worksheet, Some("CONFIDENTIAL".to_string()));
    assert!(options.landscape);
    assert_eq!(options.paper, Paper::Legal);
    assert_eq!(options.scale, ScaleMode::Percent(75));
    assert_eq!(options.repeat_rows, Some((2, 3)));
    assert!(options.gridlines);
    assert!(options.page_numbers);
    assert_eq!(options.watermark.as_deref(), Some("CONFIDENTIAL"));

    // With nothing in the request the worksheet's own setup wins.
    let stored = report_options(&PrintReportRequest::default(), &worksheet, None);
    assert!(!stored.landscape);
    assert_eq!(stored.paper, Paper::A4);
    assert_eq!(stored.repeat_rows, Some((0, 1)));
}

#[test]
fn excel_paper_codes_map_onto_the_supported_sizes() {
    assert_eq!(paper_from_code(1), Paper::Letter);
    assert_eq!(paper_from_code(5), Paper::Legal);
    assert_eq!(paper_from_code(8), Paper::A3);
    assert_eq!(paper_from_code(9), Paper::A4);
    assert_eq!(paper_from_code(123), Paper::A4);
}

/// #3304 — the endpoint's own render path, from the dialog payload to the
/// bytes: a 3x3 print area must come back as a complete PDF document whose
/// content stream carries all nine cell values.
#[test]
fn a_three_by_three_sheet_renders_a_valid_pdf_with_its_values() {
    let values = [
        "alpha", "beta", "gamma", "delta", "epsilon", "zeta", "eta", "theta", "iota",
    ];
    let mut data = HashMap::new();
    for (index, value) in values.iter().enumerate() {
        let row = index / 3;
        let col = index % 3;
        data.insert(
            format!("{row},{col}"),
            CellData {
                value: Some((*value).to_string()),
                ..CellData::default()
            },
        );
    }
    let worksheet = Worksheet {
        name: "Report".to_string(),
        data,
        ..Worksheet::default()
    };

    let request = PrintReportRequest {
        id: "sheet-1".to_string(),
        range: "A1:C3".to_string(),
        ..PrintReportRequest::default()
    };
    let range = ReportRange::parse(&request.range).expect("A1:C3 is a valid area");
    assert_eq!(range.cell_count(), 9);

    let options = report_options(&request, &worksheet, None);
    let pdf = render_report(&worksheet, range, &options).expect("the report must render");
    let text = String::from_utf8_lossy(&pdf);

    assert!(text.starts_with("%PDF-1.4"), "not a PDF 1.4 document");
    assert!(text.ends_with("%%EOF\n"), "the document is not terminated");
    assert!(text.contains("(A1:C3)"), "the page header names the area");
    for value in values {
        assert!(text.contains(&format!("({value})")), "missing value {value}");
    }
}
