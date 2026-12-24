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
    formula_cache_from_cell, formula_cache_matches, refresh_formula_cache,
};
use super::xlsx_cell_build::{
    build_cell, build_formula_cell, build_new_cell, desired_cell, qualified, Desired,
};
use super::xlsx_cell_dimension::expand_dimension;
use super::xlsx_cell_emit::parse_cell_key;
use super::xlsx_cell_guard::{validate_number, validate_numeric_edit, CellGuards};
use super::xlsx_cell_match::{matches_source, source_parts};
use super::xlsx_cell_scan::{
    scan_sheet, ScannedCell, ScannedRow, ScannedSheet,
};
use super::xlsx_cell_shared::{shared_derived_formulas, shared_rewrites, SharedRewrite};
use super::xlsx_formula::formulas_equivalent;
use super::xlsx_shared_strings::SharedStrings;
use super::xlsx_xml::{is_spreadsheet_ns, plain_attr, XmlScanner};

/// Result of patching one worksheet part.
pub(crate) struct CellPatch {
    /// New worksheet bytes (the original bytes when nothing changed).
    pub(crate) xml: Vec<u8>,
    /// Cells left byte-identical to the source.
    pub(crate) preserved: usize,
    /// Cells rebuilt or inserted because the model changed them.
    pub(crate) reemitted: usize,
    /// Coordinates whose source/cached result changed on this save.
    pub(crate) changed_cells: Vec<(u32, u32)>,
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
                            check_phonetic_edit(source_raw, &desired, &reference, shared)?;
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
                    changed_cells.push((row, col));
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
                check_phonetic_edit(source_raw, &desired, &reference, shared)?;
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
                changed_cells.push((row, col));
            }
            None => {
                guards.check_insert(&reference, row, col)?;
                validate_numeric_edit(&reference, desired.number(), cell)?;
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
    }

    if edits.is_empty() && insertions.is_empty() {
        return Ok(CellPatch {
            xml: xml.to_vec(),
            preserved,
            reemitted,
            changed_cells,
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

/// Parses the shared-string index of a `t="s"` source cell. `None` means the
/// cell is not a shared-string cell; `Some(Err(()))` means it claims to be one
/// without a valid numeric index.
fn source_shared_index(raw: &str) -> Option<Result<usize, ()>> {
    let mut scanner = XmlScanner::new(raw);
    let tag = scanner.next_tag().ok()??;
    if plain_attr(&tag, "t") != Some("s") {
        return None;
    }
    let mut pending: Option<usize> = None;
    while let Ok(Some(tag)) = scanner.next_tag() {
        if tag.local != "v" || !is_spreadsheet_ns(tag.ns.as_deref()) {
            continue;
        }
        if tag.closing {
            if let Some(start) = pending.take() {
                if start <= tag.start {
                    let text = raw[start..tag.start].trim();
                    return Some(text.parse::<usize>().map_err(|_| ()));
                }
            }
        } else if tag.self_closing {
            return Some(Err(()));
        } else {
            pending = Some(tag.end);
        }
    }
    Some(Err(()))
}

/// Refuses flattening an edited shared string that carries phonetic markup.
fn check_phonetic_edit(
    source_raw: &str,
    desired: &Desired,
    reference: &str,
    shared: &SharedStrings,
) -> Result<(), String> {
    if !matches!(desired, Desired::Text(_)) {
        return Ok(());
    }
    if let Some(Ok(index)) = source_shared_index(source_raw) {
        if shared.has_phonetic_at(index) {
            return Err(format!(
                "cell {reference}: shared-string entry {index} carries phonetic markup that cannot be flattened by an edit"
            ));
        }
    }
    let mut scanner = XmlScanner::new(source_raw);
    while let Ok(Some(tag)) = scanner.next_tag() {
        if !tag.closing && tag.local == "rPh" && is_spreadsheet_ns(tag.ns.as_deref()) {
            return Err(format!(
                "cell {reference}: inline phonetic markup cannot be flattened by an edit"
            ));
        }
    }
    Ok(())
}


