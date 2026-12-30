//! #4210/#4207 — table edits that the paragraph patcher cannot express.
//!
//! Text edits still patch only the changed `<w:p>` runs. Direct cell formatting
//! and table width/layout edits are applied as targeted `<w:tblPr>`/`<w:tcPr>`
//! splices against the stored package, so inherited style defaults are never
//! frozen into the document. Design-only preset/border/banding/header changes
//! (#4203/#4206) and edits the patcher cannot express (row/cell structure,
//! unsupported formatting) produce typed refusals and leave the package
//! untouched; the editor then offers the explicit rebuilt copy.

use std::collections::BTreeSet;

use super::runs::Splice;
use super::table_edit::{collect_table_changes, TablePropChanges};
use super::table_scan::{parse_html_tables, parse_xml_tables, HtmlTable};
use super::DocxPatchWarning;
use crate::storage_core::html_to_paragraphs;

#[path = "tables_plan.rs"]
mod tables_plan;

use tables_plan::{
    cell_empty_changes, plan_cell_changes, plan_cell_text_edits, plan_grid_changes,
    plan_table_props,
};

#[derive(Default)]
pub(crate) struct TableEditPlan {
    pub(super) splices: Vec<Splice>,
    /// Blank cell paragraphs that become text and must be included in the
    /// paragraph alignment (normally empty paragraphs are skipped).
    pub(super) blank_paragraph_starts: BTreeSet<usize>,
    /// Populated cell paragraphs cleared to blank; the table splices already
    /// rewrote them, so the paragraph patcher must skip them.
    pub(super) skip_paragraph_starts: BTreeSet<usize>,
    pub(super) cleared_paragraphs: usize,
}

/// Legacy (no re-imported baseline) table checks: hand-built table markup can
/// only edit paragraph text.
fn check_legacy(xml: &str, html_tables: &[HtmlTable]) -> Result<TableEditPlan, DocxPatchWarning> {
    let xml_tables = parse_xml_tables(xml);
    if html_tables.is_empty() && xml_tables.is_empty() {
        return Ok(TableEditPlan::default());
    }
    if html_tables.len() != xml_tables.len() {
        return Err(DocxPatchWarning::TableStructureChange {
            table: html_tables.len().min(xml_tables.len()),
        });
    }
    for (table, (html_table, xml_table)) in html_tables.iter().zip(xml_tables.iter()).enumerate() {
        if html_table.legacy_style_edit {
            return Err(DocxPatchWarning::TableStyleChange { table });
        }
        if html_table.legacy_structure_edit || html_table.empty_rows != xml_table.rows {
            return Err(DocxPatchWarning::TableStructureChange { table });
        }
    }
    Ok(TableEditPlan::default())
}

/// Plan the table splices for `html` against the package's own re-imported
/// baseline HTML. Returns a typed warning when an edit is unsupported.
pub(crate) fn plan_table_edits(
    xml: &str,
    html: &str,
    baseline_html: Option<&str>,
) -> Result<TableEditPlan, DocxPatchWarning> {
    let html_tables = parse_html_tables(html);
    let Some(baseline_html) = baseline_html else {
        return check_legacy(xml, &html_tables);
    };
    let baseline_tables = parse_html_tables(baseline_html);
    if html_tables.is_empty() && !baseline_tables.is_empty() {
        if html_to_paragraphs(html).len() == html_to_paragraphs(baseline_html).len() {
            return Ok(TableEditPlan::default());
        }
        return Err(DocxPatchWarning::TableStructureChange { table: 0 });
    }
    if html_tables.len() != baseline_tables.len() {
        return Err(DocxPatchWarning::TableStructureChange {
            table: html_tables.len().min(baseline_tables.len()),
        });
    }
    let xml_tables = parse_xml_tables(xml);
    if xml_tables.len() != html_tables.len() {
        return Err(DocxPatchWarning::TableStructureChange {
            table: html_tables.len().min(xml_tables.len()),
        });
    }
    let mut plan = TableEditPlan::default();
    for (table_index, ((actual, expected), xml_table)) in html_tables
        .iter()
        .zip(baseline_tables.iter())
        .zip(xml_tables.iter())
        .enumerate()
    {
        let empty_changes = cell_empty_changes(actual, expected)
            .map_err(|_| DocxPatchWarning::TableStructureChange { table: table_index })?;
        if actual.row_styles != expected.row_styles {
            return Err(DocxPatchWarning::TableStyleChange { table: table_index });
        }
        let mut table_props = TablePropChanges::default();
        collect_table_changes(actual, expected, &mut table_props)
            .map_err(|_| DocxPatchWarning::TableStyleChange { table: table_index })?;
        if let Some(splice) = plan_table_props(xml, xml_table, &table_props)
            .map_err(|_| DocxPatchWarning::TableStyleChange { table: table_index })?
        {
            plan.splices.push(splice);
        }
        if let Some(splice) = plan_grid_changes(xml, xml_table, actual, expected)
            .map_err(|_| DocxPatchWarning::TableStyleChange { table: table_index })?
        {
            plan.splices.push(splice);
        }
        plan_cell_changes(
            xml,
            xml_table,
            actual,
            expected,
            table_index,
            &mut plan.splices,
        )?;
        plan_cell_text_edits(
            xml,
            xml_table,
            actual,
            expected,
            &empty_changes,
            table_index,
            &mut plan,
        )?;
    }
    Ok(plan)
}
