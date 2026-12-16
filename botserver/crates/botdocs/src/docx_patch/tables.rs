//! #4210 — table edits that the paragraph patcher cannot express.
//!
//! `patch_docx` rewrites only the text runs of changed `<w:p>` paragraphs. That
//! keeps an untouched table's `<w:tblPr>` (including `<w:tblStyle>`) and every
//! empty `<w:tr>`/`<w:tc>` byte-identical, but it also means a save that only
//! changed a table style or added/removed an empty row/column would look
//! identical to the paragraph model and be silently dropped. This module
//! compares the HTML table against the stored package and reports a typed
//! refusal for any table edit the patcher does not support, so the caller
//! leaves the package untouched instead of losing the edit.

use super::table_scan::{parse_html_tables, parse_xml_tables};
use super::DocxPatchWarning;
use crate::storage_core::html_to_paragraphs;

/// Return the first typed warning when the HTML asks for a table edit the
/// paragraph patcher cannot write, or `None` when the table matches the
/// package baseline.
///
/// `baseline_html` is the same package re-imported by the DOCX converter: the
/// rich table markup it produces (style id, widths, borders, header rows,
/// spans, cell styles) is accepted as the unedited baseline. When it is absent
/// (a package the converter cannot read), the legacy style checks apply.
pub(crate) fn check_table_edits(
    xml: &str,
    html: &str,
    baseline_html: Option<&str>,
) -> Option<DocxPatchWarning> {
    let html_tables = parse_html_tables(html);
    if let Some(baseline_html) = baseline_html {
        let baseline_tables = parse_html_tables(baseline_html);
        // A paragraph-only editor representation (the pre-table open path)
        // carries every source paragraph as `<p>` with no `<table>` markup.
        // It stays patchable when it still has the source paragraph count;
        // dropping a populated table changes that count and is a deletion.
        if html_tables.is_empty() && !baseline_tables.is_empty() {
            if html_to_paragraphs(html).len() == html_to_paragraphs(baseline_html).len() {
                return None;
            }
            return Some(DocxPatchWarning::TableStructureChange { table: 0 });
        }
        return check_against_baseline(&html_tables, &baseline_tables);
    }
    let xml_tables = parse_xml_tables(xml);
    if html_tables.is_empty() && xml_tables.is_empty() {
        return None;
    }
    if html_tables.len() != xml_tables.len() {
        return Some(DocxPatchWarning::TableStructureChange {
            table: html_tables.len().min(xml_tables.len()),
        });
    }
    for (table, (html_table, xml_table)) in html_tables.iter().zip(xml_tables.iter()).enumerate() {
        if html_table.legacy_style_edit {
            return Some(DocxPatchWarning::TableStyleChange { table });
        }
        if html_table.legacy_structure_edit || html_table.empty_rows != xml_table.rows {
            return Some(DocxPatchWarning::TableStructureChange { table });
        }
    }
    None
}

fn check_against_baseline(
    actual: &[super::table_scan::HtmlTable],
    expected: &[super::table_scan::HtmlTable],
) -> Option<DocxPatchWarning> {
    if actual.len() != expected.len() {
        return Some(DocxPatchWarning::TableStructureChange {
            table: actual.len().min(expected.len()),
        });
    }
    for (table, (actual_table, expected_table)) in actual.iter().zip(expected.iter()).enumerate() {
        if actual_table.style != expected_table.style
            || actual_table.col_styles != expected_table.col_styles
        {
            return Some(DocxPatchWarning::TableStyleChange { table });
        }
        if actual_table.structure != expected_table.structure {
            return Some(DocxPatchWarning::TableStructureChange { table });
        }
        if actual_table.row_styles != expected_table.row_styles
            || actual_table.cell_styles != expected_table.cell_styles
        {
            return Some(DocxPatchWarning::TableStyleChange { table });
        }
    }
    None
}
