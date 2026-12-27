use super::*;
use botsheet_core::types::{CellData, Spreadsheet, Worksheet};
use chrono::Utc;
use std::collections::HashMap;

fn cell(value: &str) -> CellData {
    CellData {
        value: Some(value.to_string()),
        typed: None,
        formula: None,
        style: None,
        format: None,
        note: None,
        locked: None,
        has_comment: None,
        array_formula_id: None,
    }
}

fn request() -> ScheduledReportRequest {
    ScheduledReportRequest {
        policy_id: "policy-1".to_string(),
        sheet_id: "sheet-4841".to_string(),
        range: "A1:B2".to_string(),
        format: "PDF".to_string(),
        recipients: vec![
            "team@example.com".to_string(),
            "Team@Example.com".to_string(),
            "manager@example.com".to_string(),
        ],
        occurrence_key: "sheet-report:t1:policy-1:1700000000000".to_string(),
        worksheet: Some(0),
        title: Some("Orders".to_string()),
        landscape: false,
        watermark: None,
    }
}

fn fixture() -> Spreadsheet {
    let mut first = Worksheet::default();
    first.name = "Orders".to_string();
    first.data.insert("0,0".to_string(), cell("Header"));
    first.data.insert("1,0".to_string(), cell("Alice"));
    first.data.insert("1,1".to_string(), cell("42"));
    first.data.insert("2,0".to_string(), cell("OutsideRange"));
    let mut second = Worksheet::default();
    second.name = "Notes".to_string();
    second.data.insert("0,0".to_string(), cell("SecondSheet"));
    let mut acl = HashMap::new();
    acl.insert("u-editor".to_string(), "editor".to_string());
    acl.insert("u-viewer".to_string(), "viewer".to_string());
    acl.insert("bob@example.com".to_string(), "commenter".to_string());
    Spreadsheet {
        id: "sheet-4841".to_string(),
        name: "Budget".to_string(),
        owner_id: "u-owner".to_string(),
        worksheets: vec![first, second],
        created_at: Utc::now(),
        updated_at: Utc::now(),
        named_ranges: None,
        external_links: None,
        source_bucket: None,
        source_path: None,
        source_bytes: None,
        acl,
    }
}

#[test]
fn scheduled_pdf_renders_range_and_checks_permissions() {
    let sheet = fixture();
    let req = request();
    let pdf = export_scheduled_report_pdf_data(&sheet, &req, "u-owner", "Owner")
        .unwrap_or_else(|error| panic!("owner report failed: {}", error.code()));
    assert!(pdf.starts_with(b"%PDF-1.4"));
    let text = String::from_utf8_lossy(&pdf);
    assert!(text.contains("Alice"));
    assert!(text.contains("42"));
    assert!(!text.contains("OutsideRange"));
    assert!(!text.contains("SecondSheet"));

    let editor = export_scheduled_report_pdf_data(&sheet, &req, "u-editor", "Editor");
    assert!(editor.is_ok(), "editor grant can run the report");

    for (actor_id, actor_name) in [
        ("u-viewer", "Viewer"),
        ("bob@example.com", "Bob"),
        ("u-stranger", "Stranger"),
        ("", "Nobody"),
    ] {
        assert_eq!(
            export_scheduled_report_pdf_data(&sheet, &req, actor_id, actor_name),
            Err(if actor_id.is_empty() {
                ScheduledReportRefusal::Unauthenticated
            } else {
                ScheduledReportRefusal::Forbidden
            })
        );
    }
}

#[test]
fn scheduled_pdf_rejects_invalid_policy_fields() {
    let sheet = fixture();
    let mut req = request();
    let with_duplicates = export_scheduled_report_pdf_data(&sheet, &req, "u-owner", "Owner");
    assert!(with_duplicates.is_ok(), "duplicate recipients collapse to one");
    req.recipients = vec!["team@example.com".to_string()];
    let mut bad_range = req.clone();
    bad_range.range = "not-a-range".to_string();
    assert_eq!(
        export_scheduled_report_pdf_data(&sheet, &bad_range, "u-owner", "Owner").map(|_| ()),
        Err(ScheduledReportRefusal::InvalidRange)
    );
    let mut bad_format = req.clone();
    bad_format.format = "XLSX".to_string();
    assert_eq!(
        export_scheduled_report_pdf_data(&sheet, &bad_format, "u-owner", "Owner").map(|_| ()),
        Err(ScheduledReportRefusal::InvalidFormat)
    );
    let mut bad_recipients = req.clone();
    bad_recipients.recipients = vec!["not-an-address".to_string()];
    assert_eq!(
        export_scheduled_report_pdf_data(&sheet, &bad_recipients, "u-owner", "Owner").map(|_| ()),
        Err(ScheduledReportRefusal::InvalidRecipients)
    );
    let mut bad_occurrence = req.clone();
    bad_occurrence.occurrence_key = " ".to_string();
    assert_eq!(
        export_scheduled_report_pdf_data(&sheet, &bad_occurrence, "u-owner", "Owner").map(|_| ()),
        Err(ScheduledReportRefusal::InvalidOccurrence)
    );
    let mut bad_sheet = req.clone();
    bad_sheet.sheet_id = "other-sheet".to_string();
    assert_eq!(
        export_scheduled_report_pdf_data(&sheet, &bad_sheet, "u-owner", "Owner").map(|_| ()),
        Err(ScheduledReportRefusal::InvalidSheet)
    );
    let mut bad_worksheet = req;
    bad_worksheet.worksheet = Some(9);
    assert_eq!(
        export_scheduled_report_pdf_data(&sheet, &bad_worksheet, "u-owner", "Owner").map(|_| ()),
        Err(ScheduledReportRefusal::InvalidWorksheet)
    );
}

#[test]
fn occurrence_and_fingerprint_protect_duplicate_runs() {
    assert_eq!(
        scheduled_report_occurrence_key("t1", "policy-1", 1_700_000_001_000),
        scheduled_report_occurrence_key("t1", "policy-1", 1_700_000_059_999)
    );
    assert_ne!(
        scheduled_report_occurrence_key("t1", "policy-1", 1_700_000_001_000),
        scheduled_report_occurrence_key("t1", "policy-1", 1_700_000_061_000)
    );
    assert_ne!(
        scheduled_report_occurrence_key("t1", "policy-1", 1_700_000_001_000),
        scheduled_report_occurrence_key("t2", "policy-1", 1_700_000_001_000)
    );

    let req = request();
    let first = scheduled_report_fingerprint("t1", &req)
        .unwrap_or_else(|error| panic!("fingerprint: {}", error.code()));
    let mut reordered = req.clone();
    reordered.recipients = vec![
        "manager@example.com".to_string(),
        "team@example.com".to_string(),
        "TEAM@example.com".to_string(),
    ];
    let second = scheduled_report_fingerprint("t1", &reordered)
        .unwrap_or_else(|error| panic!("fingerprint: {}", error.code()));
    assert_eq!(first, second, "duplicate recipients and order do not change the run key");
    let mut changed = req;
    changed.occurrence_key = "sheet-report:t1:policy-1:1700000060000".to_string();
    let third = scheduled_report_fingerprint("t1", &changed)
        .unwrap_or_else(|error| panic!("fingerprint: {}", error.code()));
    assert_ne!(first, third);

    let normalized = normalize_recipients(&[
        "team@example.com".to_string(),
        "Team@Example.com".to_string(),
    ]);
    assert_eq!(
        normalized,
        Ok(vec!["team@example.com".to_string()])
    );
}
