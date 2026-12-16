//! Dependency-free PDF exporters (#788, #3200).
//!
//! Two entry points share one object writer (`doc`):
//!
//! | Entry point | What it renders |
//! |-------------|-----------------|
//! | [`export_pdf`] / [`export_pdf_with`] | every worksheet, whole-grid snapshot |
//! | [`render_report`] | one print area with page setup, repeated titles, page numbers |
//!
//! Both produce a faithful printable snapshot of the data — not a designer
//! layout: no TrueType embedding, no vector graphics, no color fills.
//!
//! Split by responsibility: `doc` (objects/xref), `options` (workbook print
//! layout), `writer` (whole-grid pages), `report`/`report_layout`/`report_draw`
//! (range reports) and `text` (content-stream text and metrics).

mod doc;
mod export;
mod options;
mod report;
mod report_draw;
mod report_layout;
mod text;
mod writer;

pub use export::{export_pdf, export_pdf_with, export_pdf_with_pages};
pub use options::PdfOptions;
pub use report::{
    render_report, Paper, ReportError, ReportOptions, ReportRange, ScaleMode,
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{CellData, Spreadsheet};
    use std::collections::HashMap;

    fn ws() -> Spreadsheet {
        let mut data = HashMap::new();
        data.insert(
            "0,0".to_string(),
            CellData {
                value: Some("Name".to_string()),
                typed: None,
                formula: None,
                style: None,
                format: None,
                note: None,
                locked: None,
                has_comment: None,
                array_formula_id: None,
            },
        );
        data.insert(
            "1,0".to_string(),
            CellData {
                value: Some("Alice".to_string()),
                typed: None,
                formula: None,
                style: None,
                format: None,
                note: None,
                locked: None,
                has_comment: None,
                array_formula_id: None,
            },
        );
        data.insert(
            "1,1".to_string(),
            CellData {
                value: Some("42".to_string()),
                typed: None,
                formula: None,
                style: None,
                format: None,
                note: None,
                locked: None,
                has_comment: None,
                array_formula_id: None,
            },
        );
        data.insert(
            "5,2".to_string(),
            CellData {
                value: Some("Deep (parens) value\\with\\slashes".to_string()),
                typed: None,
                formula: None,
                style: None,
                format: None,
                note: None,
                locked: None,
                has_comment: None,
                array_formula_id: None,
            },
        );
        sheet_with(data, "Report", "Sheet1")
    }

    fn sheet_with(data: HashMap<String, CellData>, name: &str, ws_name: &str) -> Spreadsheet {
        Spreadsheet {
            id: "s".to_string(),
            name: name.to_string(),
            owner_id: "o".to_string(),
            worksheets: vec![crate::types::Worksheet {
                name: ws_name.to_string(),
                data,
                ..crate::types::Worksheet::default()
            }],
            created_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
            named_ranges: None,
            external_links: None,
            source_bucket: None,
            source_path: None,
            source_bytes: None,
            acl: HashMap::new(),
        }
    }

    #[test]
    fn produces_well_formed_pdf() {
        let pdf = export_pdf(&ws()).expect("pdf export should succeed");
        let header = &pdf[..8];
        assert_eq!(header, b"%PDF-1.4");
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.contains("endobj"));
        assert!(text.contains("startxref"));
        assert!(text.contains("%%EOF"));
        assert!(text.contains("/Helvetica"));
        assert!(text.contains("(Alice)"));
        // The parens and backslashes must be escaped in the content stream.
        assert!(text.contains("\\("));
        assert!(text.contains("\\"));
    }

    #[test]
    fn empty_spreadsheet_still_renders() {
        let empty = sheet_with(HashMap::new(), "Blank", "Sheet1");
        let pdf = export_pdf(&empty).expect("blank export should succeed");
        assert!(pdf.starts_with(b"%PDF-1.4"));
        assert!(String::from_utf8_lossy(&pdf).contains("%%EOF"));
    }
}
