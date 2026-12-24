//! Dirty-cell patching for the xlsx Preserve path (#3265, #4249, #4252, #4253).
//!
//! The model carries every imported cell, so a save used to re-emit the whole
//! sheet. This module patches only the cells the save changed:
//!
//! * an existing `<c>` whose semantic content (formula, value, style index)
//!   matches the model is left **byte-identical**;
//! * a dependent formula cell keeps its formula bytes while its cached `<v>`
//!   result is refreshed (or removed) when the model recalculated it;
//! * a changed cell is rebuilt from the model, keeping every attribute the
//!   source carried (`s`, `cm`, `vm`, `ph`, namespaced ones) and preserving its
//!   qualified element name/prefix;
//! * shared-formula groups are reconciled as groups before individual edits;
//! * a genuinely new cell is inserted in column order inside its row and new
//!   rows before the namespace-matched `</sheetData>` close marker.

use crate::types::Worksheet;
use botsheet_core::types::PassthroughWarning;
use std::collections::{HashMap, HashSet};

use super::xlsx_cell_cache::{
    formula_cache_from_cell, formula_cache_from_source, formula_cache_matches,
    refresh_formula_cache,
};
use super::xlsx_cell_build::{
    build_cell, build_formula_cell, build_new_cell, desired_cell, qualified, Desired,
};
use super::xlsx_cell_dimension::expand_dimension;
use super::xlsx_cell_emit::parse_cell_key;
use super::xlsx_cell_guard::{validate_number, validate_numeric_edit, CellGuards};
use super::xlsx_cell_match::{
    check_rich_text_edit, matches_source, source_parts, source_shared_index,
};
use super::xlsx_cell_scan::{
    scan_sheet, ScannedCell, ScannedRow, ScannedSheet,
};
use super::xlsx_cell_shared::{shared_derived_formulas, shared_rewrites, SharedRewrite};
use super::xlsx_formula::formulas_equivalent;
use super::xlsx_shared_strings::SharedStrings;

/// Result of patching one worksheet part.
#[derive(Debug)]
pub(crate) struct CellPatch {
    /// New worksheet bytes (the original bytes when nothing changed).
    pub(crate) xml: Vec<u8>,
    /// Cells left byte-identical to the source.
    pub(crate) preserved: usize,
    /// Cells rebuilt or inserted because the model changed them.
    pub(crate) reemitted: usize,
    /// Coordinates whose source/cached result changed on this save.
    pub(crate) changed_cells: Vec<(u32, u32)>,
    /// True when the model changed semantic content (not only missing caches).
    pub(crate) semantic_edit: bool,
    /// True when a formula was added, changed or removed on this sheet.
    pub(crate) formula_changed: bool,
    /// True when a formula cache `<v>`/`t` was refreshed on this sheet.
    pub(crate) cache_written: bool,
    /// Typed degradations for this part.
    pub(crate) warnings: Vec<PassthroughWarning>,
}

/// Patches the model's cells into a worksheet part.
pub(crate) fn patch_cells(
    xml: &[u8],
    worksheet: &Worksheet,
    part: &str,
    shared: &mut SharedStrings,
) -> Result<CellPatch, String> {
    let text = String::from_utf8_lossy(xml);
    let scan = scan_sheet(&text)?;
    if !scan.duplicates.is_empty() {
        return Err(format!(
            "worksheet {part}: {}",
            scan.duplicates.join("; ")
        ));
    }
    let guards = CellGuards::from_source(&scan, &text, worksheet)?;
    if shared.has_table() {
        for cell in &scan.cells {
            let raw = &text[cell.start..cell.end];
            match source_shared_index(raw) {
                Some(Err(())) => {
                    return Err(format!(
                        "cell {}: shared-string index is missing or not numeric",
                        cell.reference
                    ));
                }
                Some(Ok(index)) if !shared.is_valid_index(index) => {
                    return Err(format!(
                        "cell {}: shared-string index {} is outside the table ({} entries)",
                        cell.reference, index, shared.unique
                    ));
                }
                _ => {}
            }
        }
    }
    let rewrites = shared_rewrites(&scan, worksheet, &text);
    let derived = shared_derived_formulas(&scan);
    let mut by_reference: HashMap<&str, &ScannedCell> = HashMap::with_capacity(scan.cells.len());
    for cell in &scan.cells {
        by_reference.entry(cell.reference.as_str()).or_insert(cell);
    }

    let mut preserved = 0usize;
    let mut reemitted = 0usize;
    let mut changed_cells: Vec<(u32, u32)> = Vec::new();
    let mut semantic_edit = false;
    let mut formula_changed = false;
    let mut cache_written = false;
    let mut warnings: Vec<PassthroughWarning> = Vec::new();
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    let mut insertions: HashMap<u32, Vec<(u32, String)>> = HashMap::new();
    let mut applied_rewrites: HashSet<String> = HashSet::new();

    for (key, cell) in &worksheet.data {
        let (row, col) = parse_cell_key(key)?;
        let reference = format!("{}{}", super::xlsx_write::get_col_letter(col + 1), row + 1);
        let desired = desired_cell(cell);
        if let Desired::Number(number) = &desired {
            validate_number(&reference, *number)?;
        }
        let row_prefix = scan
            .rows
            .get(&row)
            .map(|source_row| source_row.prefix.clone())
            .unwrap_or_else(|| scan.main_prefix.clone());

        match by_reference.get(reference.as_str()) {
            Some(source) => {
                let source_raw = &text[source.start..source.end];
                if let Some(rewrite) = rewrites.get(&reference) {
                    applied_rewrites.insert(reference.clone());
                    guards.check_rewrite(&reference, row, col)?;
                    validate_numeric_edit(&reference, desired.number(), cell)?;
                    let semantic = match rewrite {
                        SharedRewrite::Formula { changed, .. } => *changed,
                        SharedRewrite::Normal => true,
                    };
                    let replacement = match rewrite {
                        SharedRewrite::Formula {
                            body,
                            cache,
                            changed,
                        } => build_formula_cell(
                            Some(source_raw),
                            &reference,
                            &source.prefix,
                            body,
                            cache.as_ref(),
                            part,
                            &mut warnings,
                            *changed,
                        ),
                        SharedRewrite::Normal => {
                            check_rich_text_edit(source_raw, &desired, &reference, shared)?;
                            build_cell(
                                Some(source_raw),
                                &reference,
                                &desired,
                                shared,
                                part,
                                &mut warnings,
                            )
                        }
                    };
                    edits.push((source.start, source.end, replacement));
                    reemitted += 1;
                    // Shared-group reconciliation materializes the group
                    // members as concrete formulas and rewrites their caches,
                    // even when the member's expression is unchanged.
                    formula_changed = true;
                    if matches!(rewrite, SharedRewrite::Formula { .. }) {
                        cache_written = true;
                    }
                    if semantic {
                        semantic_edit = true;
                        changed_cells.push((row, col));
                    }
                    continue;
                }
                if let Desired::Formula(body) = &desired {
                    let expected = derived
                        .get(&reference)
                        .cloned()
                        .or_else(|| source.formula.as_ref().map(|f| f.text.clone()));
                    if expected
                        .as_deref()
                        .is_some_and(|formula| formulas_equivalent(formula, body))
                    {
                        let cache = formula_cache_from_cell(cell);
                        if formula_cache_matches(source_raw, cache.as_ref()) {
                            preserved += 1;
                            continue;
                        }
                        guards.check_rewrite(&reference, row, col)?;
                        cache_written = true;
                        if formula_cache_from_source(source_raw).is_some() {
                            semantic_edit = true;
                        }
                        let replacement = refresh_formula_cache(source_raw, cache.as_ref());
                        edits.push((source.start, source.end, replacement));
                        reemitted += 1;
                        changed_cells.push((row, col));
                        continue;
                    }
                }
                let parts = source_parts(source_raw)?;
                if matches_source(&parts, source.formula.as_ref(), &desired, shared) {
                    preserved += 1;
                    continue;
                }
                guards.check_rewrite(&reference, row, col)?;
                validate_numeric_edit(&reference, desired.number(), cell)?;
                check_rich_text_edit(source_raw, &desired, &reference, shared)?;
                let replacement = build_cell(
                    Some(source_raw),
                    &reference,
                    &desired,
                    shared,
                    part,
                    &mut warnings,
                );
                edits.push((source.start, source.end, replacement));
                reemitted += 1;
                semantic_edit = true;
                if matches!(desired, Desired::Formula(_)) || parts.has_formula {
                    formula_changed = true;
                }
                changed_cells.push((row, col));
            }
            None => {
                guards.check_insert(&reference, row, col)?;
                validate_numeric_edit(&reference, desired.number(), cell)?;
                if matches!(desired, Desired::Formula(_)) {
                    formula_changed = true;
                }
                let prefix = if scan.rows.contains_key(&row) {
                    row_prefix
                } else {
                    scan.sheet_data
                        .as_ref()
                        .map(|data| data.prefix.clone())
                        .unwrap_or_else(|| scan.main_prefix.clone())
                };
                let built = build_new_cell(&prefix, &reference, &desired, shared);
                insertions.entry(row).or_default().push((col, built));
                reemitted += 1;
                semantic_edit = true;
                changed_cells.push((row, col));
            }
        }
    }

    // A group rewrite also covers scanned members the model omitted (for
    // example an expressionless follower without a modelled value). Apply them
    // here so no orphaned `si`/`ref` survives beside the split group.
    for cell in &scan.cells {
        if applied_rewrites.contains(&cell.reference) {
            continue;
        }
        let Some(rewrite) = rewrites.get(&cell.reference) else {
            continue;
        };
        let SharedRewrite::Formula {
            body,
            cache,
            changed,
        } = rewrite
        else {
            continue;
        };
        let source_raw = &text[cell.start..cell.end];
        guards.check_rewrite(&cell.reference, cell.row, cell.col)?;
        let replacement = build_formula_cell(
            Some(source_raw),
            &cell.reference,
            &cell.prefix,
            body,
            cache.as_ref(),
            part,
            &mut warnings,
            *changed,
        );
        edits.push((cell.start, cell.end, replacement));
        reemitted += 1;
        formula_changed = true;
        cache_written = true;
    }

    if edits.is_empty() && insertions.is_empty() {
        return Ok(CellPatch {
            xml: xml.to_vec(),
            preserved,
            reemitted,
            changed_cells,
            semantic_edit,
            formula_changed,
            cache_written,
            warnings,
        });
    }

    let mut fresh_rows: Vec<(u32, String)> = Vec::new();
    let row_prefix = scan
        .sheet_data
        .as_ref()
        .map(|data| data.prefix.clone())
        .unwrap_or_else(|| scan.main_prefix.clone());
    for (row, mut added) in insertions {
        added.sort_by_key(|(col, _)| *col);
        match scan.rows.get(&row) {
            Some(source_row) => insert_into_row(&text, &scan, source_row, &added, &mut edits),
            None => {
                let cells_xml: String = added.into_iter().map(|(_, cell)| cell).collect();
                let row_qname = qualified(&row_prefix, "row");
                fresh_rows.push((
                    row,
                    format!(r#"<{row_qname} r="{}">{cells_xml}</{row_qname}>"#, row + 1),
                ));
            }
        }
    }
    if !fresh_rows.is_empty() {
        insert_new_rows(&text, &scan, &mut fresh_rows, &mut edits)?;
    }

    let mut out = text.to_string();
    edits.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    for (start, end, replacement) in edits {
        if start > end || end > out.len() {
            return Err(format!(
                "cell patch produced an invalid range {start}..{end} for {part}"
            ));
        }
        out.replace_range(start..end, &replacement);
    }
    out = expand_dimension(&out, worksheet)?;

    Ok(CellPatch {
        xml: out.into_bytes(),
        preserved,
        reemitted,
        changed_cells,
        semantic_edit,
        formula_changed,
        cache_written,
        warnings,
    })
}

/// Inserts new cells into an existing row at their column position. The cells
/// the row already holds stay untouched.
fn insert_into_row(
    xml: &str,
    scan: &ScannedSheet,
    row: &ScannedRow,
    added: &[(u32, String)],
    edits: &mut Vec<(usize, usize, String)>,
) {
    if row.self_closing {
        let opening = xml[row.start..row.open_end]
            .strip_suffix("/>")
            .unwrap_or_default()
            .to_string();
        let merged: String = added.iter().map(|(_, cell)| cell.as_str()).collect();
        edits.push((
            row.start,
            row.open_end,
            format!("{opening}>{merged}</{}>", row.qname),
        ));
        return;
    }
    let row_cells: Vec<&ScannedCell> = scan
        .cells
        .iter()
        .filter(|cell| cell.start >= row.content_start && cell.end <= row.content_end)
        .collect();
    let mut groups: Vec<(usize, String)> = Vec::new();
    for (col, cell) in added {
        let position = row_cells
            .iter()
            .find(|existing| existing.col > *col)
            .map_or(row.content_end, |existing| existing.start);
        match groups.iter_mut().find(|(at, _)| *at == position) {
            Some((_, text)) => text.push_str(cell),
            None => groups.push((position, cell.clone())),
        }
    }
    for (position, text) in groups {
        edits.push((position, position, text));
    }
}

/// Inserts rows the source did not have before the namespace-matched
/// `</sheetData>` close (or expands a self-closing `<sheetData/>`).
fn insert_new_rows(
    xml: &str,
    scan: &ScannedSheet,
    rows: &mut [(u32, String)],
    edits: &mut Vec<(usize, usize, String)>,
) -> Result<(), String> {
    let Some(data) = scan.sheet_data.as_ref() else {
        return Err("worksheet XML has no sheetData".to_string());
    };
    rows.sort_by_key(|(row, _)| *row);
    let block: String = rows.iter().map(|(_, body)| body.as_str()).collect();
    if data.self_closing {
        let opening = xml[data.open_start..data.open_end]
            .trim_end_matches('>')
            .trim_end_matches('/')
            .trim_end();
        edits.push((
            data.open_start,
            data.open_end,
            format!("{opening}>{block}</{}>", data.qname),
        ));
        return Ok(());
    }
    let close = data
        .close_start
        .filter(|close| *close <= xml.len())
        .ok_or_else(|| "worksheet sheetData close marker not found".to_string())?;
    edits.push((close, close, block));
    Ok(())
}
