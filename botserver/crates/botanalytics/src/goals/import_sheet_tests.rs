//! Offline tests for the sheet import (#3214). The workbook reader is the
//! product's `botsheet` crate and lives in the host; these tests install a
//! deterministic stand-in and exercise the whole goals-side contract: workbook
//! bytes → CSV → the same column mapper a CSV paste uses, plus worksheet
//! selection and the missing-parser refusal.

use super::import_parse::{parse_document, parse_document_bytes};
use super::import_parse_sheet::{install_sheet_csv_parser, parse_sheet, parse_sheet_with};
use super::import_types::{ImportFormat, ParsedDocument};
use super::*;

const WORKBOOK: &[u8] = b"PK\x03\x04uat3213-sheet";

const PLAN_CSV: &str = "objective_title,period,key_result_title,metric_type,target_value,current_value,check_in_value\n\
UAT3213 Sheet Plan,q2-2026,New customers,number,120,40,40\n\
,,Expansion revenue,currency,50000,10000,\n";

const Q4_CSV: &str = "objective_title,period\nRight sheet,q4-2026\n";

/// Stand-in for the host's botsheet reader: returns CSV per worksheet.
fn fake_parser(_bytes: &[u8], worksheet: Option<&str>) -> Result<String, String> {
    match worksheet {
        Some("Q4") => Ok(Q4_CSV.to_string()),
        Some(other) => Err(format!("worksheet \"{other}\" not found")),
        None => Ok(PLAN_CSV.to_string()),
    }
}

#[test]
fn a_workbook_maps_into_an_objective_plan() {
    let document = parse_sheet_with(Some(fake_parser), WORKBOOK, None);
    assert!(document.is_ok(), "the workbook must parse");
    let document = document.unwrap_or_default();
    assert!(
        document.issues.is_empty(),
        "no row issues: {:?}",
        document.issues
    );
    assert_eq!(document.objectives.len(), 1);
    let objective = &document.objectives[0];
    assert_eq!(objective.title, "UAT3213 Sheet Plan");
    assert_eq!(objective.period, "q2-2026");
    assert_eq!(objective.key_results.len(), 2);
    assert_eq!(objective.key_results[0].title, "New customers");
    assert_eq!(objective.key_results[0].current_value, Some(40.0));
    assert_eq!(objective.key_results[1].title, "Expansion revenue");
    assert_eq!(objective.key_results[1].target_value, Some(50_000.0));
}

#[test]
fn a_sheet_row_and_a_csv_row_plan_the_same_objective() {
    let sheet = parse_sheet_with(Some(fake_parser), WORKBOOK, None);
    let csv = parse_document(ImportFormat::Csv, PLAN_CSV);
    let project = |document: ParsedDocument| {
        document
            .objectives
            .iter()
            .map(|objective| {
                (
                    objective.title.clone(),
                    objective.period.clone(),
                    objective
                        .key_results
                        .iter()
                        .map(|kr| (kr.title.clone(), kr.target_value, kr.current_value))
                        .collect::<Vec<_>>(),
                )
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(sheet.map(project), csv.map(project));
}

#[test]
fn a_named_worksheet_is_selected_by_name() {
    let selected = parse_sheet_with(Some(fake_parser), WORKBOOK, Some("Q4"));
    assert_eq!(
        selected.map(|document| {
            document
                .objectives
                .first()
                .map(|objective| objective.title.clone())
        }),
        Ok(Some("Right sheet".to_string()))
    );
    let missing = parse_sheet_with(Some(fake_parser), WORKBOOK, Some("Nope"));
    assert!(missing.is_err(), "an unknown worksheet is a request error");
}

#[test]
fn a_csv_exported_from_a_sheet_takes_the_csv_path() {
    let csv = "objective_title,period\nGrow ARR,Q2 2026\n";
    let sheet = parse_sheet_with(Some(fake_parser), csv.as_bytes(), None);
    let parsed = parse_document(ImportFormat::Csv, csv);
    assert_eq!(
        sheet.map(|document| {
            document
                .objectives
                .first()
                .map(|objective| (objective.title.clone(), objective.period.clone()))
        }),
        parsed.map(|document| {
            document
                .objectives
                .first()
                .map(|objective| (objective.title.clone(), objective.period.clone()))
        })
    );
}

#[test]
fn the_raw_body_decoder_recognises_a_workbook_signature() {
    install_sheet_csv_parser(fake_parser);
    let document = parse_document_bytes(ImportFormat::Csv, WORKBOOK, None);
    assert!(
        document.is_ok(),
        "a binary body must be decoded as a sheet regardless of the declared format"
    );
    let document = document.unwrap_or_default();
    assert_eq!(document.objectives.len(), 1);
    assert_eq!(document.objectives[0].title, "UAT3213 Sheet Plan");
}

#[test]
fn a_workbook_without_a_parser_is_a_clean_refusal() {
    let document = parse_sheet_with(None, WORKBOOK, None);
    assert!(document.is_err(), "no parser means no sheet import");
    let text = parse_sheet("objective_title,period\nGrow ARR,q2-2026\n".as_bytes(), None);
    assert!(text.is_ok(), "a CSV-from-sheet needs no parser");
}

#[test]
fn a_non_spreadsheet_binary_body_is_refused() {
    let document = parse_sheet_with(Some(fake_parser), &[0xff, 0xfe, 0x00], None);
    assert!(document.is_err(), "a non-spreadsheet binary is an error");
}
