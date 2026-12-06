//! Dirty-cell patching for the xlsx Preserve path (#3265).
//!
//! The model carries every imported cell, so a save used to re-emit the whole
//! sheet: each `<c>` was rebuilt from `r`/`s`/`t`/`v` alone, dropping cell
//! metadata (`cm`, `vm`, `ph`), normalizing attribute order and flattening
//! inline rich text. This module patches only the cells the save changed:
//!
//! * an existing `<c>` whose semantic content (formula, value, style index)
//!   matches the model is left **byte-identical** in the worksheet XML;
//! * a changed cell is rebuilt from the model, keeping every attribute the
//!   source carried (`s`, `cm`, `vm`, `ph`, unknown namespaced ones) and only
//!   replacing `r`/`t` and the body;
//! * a genuinely new cell is inserted in column order inside its row.
//!
//! The caller gets [`CellPatch`] with the new XML, the number of cells preserved
//! vs re-emitted, and typed warnings for what could not be carried forward.

use crate::types::Worksheet;
use botsheet_core::types::PassthroughWarning;
use std::collections::HashMap;

use super::xlsx_cell_emit::{
    attribute, build_cell, desired_cell, parse_cell_key, starts_tag, tag_end, xml_unescape, Desired,
};
use super::xlsx_shared_strings::SharedStrings;

/// Result of patching one worksheet part.
pub(crate) struct CellPatch {
    /// New worksheet bytes (the original bytes when nothing changed).
    pub(crate) xml: Vec<u8>,
    /// Cells left byte-identical to the source.
    pub(crate) preserved: usize,
    /// Cells rebuilt or inserted because the model changed them.
    pub(crate) reemitted: usize,
    /// Typed degradations for this part.
    pub(crate) warnings: Vec<PassthroughWarning>,
}

/// An existing `<c>` element located in the source worksheet.
struct SourceCell {
    reference: String,
    row: u32,
    col: u32,
    start: usize,
    end: usize,
}

/// An existing `<row>` element located in the source worksheet.
struct SourceRow {
    tag_start: usize,
    tag_end: usize,
    content_start: usize,
    content_end: usize,
    self_closing: bool,
}

/// Patches the model's cells into a worksheet part.
pub(crate) fn patch_cells(
    xml: &[u8],
    worksheet: &Worksheet,
    part: &str,
    shared: &mut SharedStrings,
) -> Result<CellPatch, String> {
    let text = String::from_utf8_lossy(xml);
    let (cells, rows) = scan_worksheet(&text)?;
    let mut by_reference: HashMap<&str, &SourceCell> = HashMap::with_capacity(cells.len());
    for cell in &cells {
        by_reference.entry(cell.reference.as_str()).or_insert(cell);
    }

    let mut preserved = 0usize;
    let mut reemitted = 0usize;
    let mut warnings: Vec<PassthroughWarning> = Vec::new();
    // (start, end, replacement) — applied right-to-left so offsets stay valid.
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    // New cells grouped by row: (column, xml).
    let mut insertions: HashMap<u32, Vec<(u32, String)>> = HashMap::new();

    for (key, cell) in &worksheet.data {
        let (row, col) = parse_cell_key(key)?;
        let reference = format!("{}{}", super::xlsx_write::get_col_letter(col + 1), row + 1);
        let desired = desired_cell(cell);

        match by_reference.get(reference.as_str()) {
            Some(source) => {
                if matches_source(&text, source, &desired, shared) {
                    preserved += 1;
                    continue;
                }
                let replacement = build_cell(
                    Some(&text[source.start..source.end]),
                    &reference,
                    &desired,
                    shared,
                    part,
                    &mut warnings,
                );
                edits.push((source.start, source.end, replacement));
                reemitted += 1;
            }
            None => {
                let built = build_cell(None, &reference, &desired, shared, part, &mut warnings);
                insertions.entry(row).or_default().push((col, built));
                reemitted += 1;
            }
        }
    }

    if edits.is_empty() && insertions.is_empty() {
        // Nothing the model owns changed: return the source bytes verbatim.
        return Ok(CellPatch {
            xml: xml.to_vec(),
            preserved,
            reemitted,
            warnings,
        });
    }

    let mut fresh_rows: Vec<(u32, String)> = Vec::new();
    for (row, mut added) in insertions {
        added.sort_by_key(|(col, _)| *col);
        match rows.get(&row) {
            Some(source_row) => {
                insert_into_row(&text, &cells, source_row, &added, &mut edits);
            }
            None => {
                let cells_xml: String = added.into_iter().map(|(_, cell)| cell).collect();
                fresh_rows.push((row, cells_xml));
            }
        }
    }
    if !fresh_rows.is_empty() {
        insert_new_rows(&text, &mut fresh_rows, &mut edits)?;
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

    Ok(CellPatch {
        xml: out.into_bytes(),
        preserved,
        reemitted,
        warnings,
    })
}

/// Inserts new cells into an existing row at their column position. The cells
/// the row already holds stay untouched.
fn insert_into_row(
    xml: &str,
    cells: &[SourceCell],
    row: &SourceRow,
    added: &[(u32, String)],
    edits: &mut Vec<(usize, usize, String)>,
) {
    if row.self_closing {
        // `<row r="1"/>` -> `<row r="1">{cells}</row>`.
        let opening = xml[row.tag_start..=row.tag_end]
            .strip_suffix("/>")
            .unwrap_or_default()
            .to_string();
        let merged: String = added.iter().map(|(_, cell)| cell.as_str()).collect();
        edits.push((
            row.tag_start,
            row.tag_end + 1,
            format!("{opening}>{merged}</row>"),
        ));
        return;
    }
    let row_cells: Vec<&SourceCell> = cells
        .iter()
        .filter(|cell| cell.start >= row.content_start && cell.end <= row.content_end)
        .collect();
    // Group by insertion position so cells sharing it keep their column order.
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

/// Inserts rows the source did not have before `</sheetData>` (or expands it).
fn insert_new_rows(
    xml: &str,
    rows: &mut [(u32, String)],
    edits: &mut Vec<(usize, usize, String)>,
) -> Result<(), String> {
    rows.sort_by_key(|(row, _)| *row);
    let mut block = String::new();
    for (row, cells_xml) in rows.iter() {
        block.push_str(&format!(r#"<row r="{}">{cells_xml}</row>"#, row + 1));
    }
    if let Some(start) = xml.find("<sheetData/>") {
        edits.push((
            start,
            start + "<sheetData/>".len(),
            format!("<sheetData>{block}</sheetData>"),
        ));
        return Ok(());
    }
    let close = xml
        .find("</sheetData>")
        .ok_or_else(|| "worksheet XML has no sheetData".to_string())?;
    edits.push((close, close, block));
    Ok(())
}

/// Collects the `<c>` and `<row>` elements of a worksheet part with their byte
/// spans. One linear pass: the old patcher re-scanned the document per cell.
fn scan_worksheet(xml: &str) -> Result<(Vec<SourceCell>, HashMap<u32, SourceRow>), String> {
    let mut cells = Vec::new();
    let mut rows = HashMap::new();
    let mut index = 0usize;
    while let Some(offset) = xml[index..].find('<') {
        let at = index + offset;
        let rest = &xml[at..];
        if starts_tag(rest, "c") {
            let end_tag = tag_end(xml, at)?;
            let opening = &xml[at..=end_tag];
            let self_closing = opening.ends_with("/>");
            let end = if self_closing {
                end_tag + 1
            } else {
                let close = xml[end_tag..]
                    .find("</c>")
                    .ok_or_else(|| "worksheet cell is missing its closing tag".to_string())?;
                end_tag + close + 4
            };
            if let Some(reference) = attribute(opening, "r") {
                if let Some((row, col)) = parse_reference(reference) {
                    cells.push(SourceCell {
                        reference: reference.to_string(),
                        row,
                        col,
                        start: at,
                        end,
                    });
                }
            }
            index = end;
            continue;
        }
        if starts_tag(rest, "row") {
            let end_tag = tag_end(xml, at)?;
            let opening = &xml[at..=end_tag];
            let self_closing = opening.ends_with("/>");
            let (content_start, content_end) = if self_closing {
                (end_tag + 1, end_tag + 1)
            } else {
                let close = xml[end_tag..]
                    .find("</row>")
                    .ok_or_else(|| "worksheet row is missing its closing tag".to_string())?;
                (end_tag + 1, end_tag + close)
            };
            if let Some(number) = attribute(opening, "r").and_then(|r| r.parse::<u32>().ok()) {
                rows.entry(number.saturating_sub(1)).or_insert(SourceRow {
                    tag_start: at,
                    tag_end: end_tag,
                    content_start,
                    content_end,
                    self_closing,
                });
            }
            index = end_tag + 1;
            continue;
        }
        index = at + 1;
    }
    cells.sort_by(|a, b| (a.row, a.col).cmp(&(b.row, b.col)));
    Ok((cells, rows))
}

/// Parses an A1 reference into 0-based `(row, col)`.
fn parse_reference(reference: &str) -> Option<(u32, u32)> {
    let split = reference
        .find(|c: char| c.is_ascii_digit())
        .filter(|position| *position > 0)?;
    let (letters, digits) = reference.split_at(split);
    if !letters.chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    let mut col: u32 = 0;
    for letter in letters.chars() {
        col = col
            .checked_mul(26)?
            .checked_add(u32::from(letter.to_ascii_uppercase()) - u32::from('A') + 1)?;
    }
    let row = digits.parse::<u32>().ok()?.checked_sub(1)?;
    Some((row, col.saturating_sub(1)))
}

/// Body of the first `<name …>…</name>` (or self-closing `<name …/>`) inside
/// `element`, or `None` when the element is absent.
fn child_body<'a>(element: &'a str, name: &str) -> Option<&'a str> {
    let mut index = 0usize;
    while let Some(offset) = element[index..].find('<') {
        let at = index + offset;
        if !starts_tag(&element[at..], name) {
            index = at + 1;
            continue;
        }
        let end = tag_end(element, at).ok()?;
        if element[at..=end].ends_with("/>") {
            return Some("");
        }
        let close = format!("</{name}>");
        let body_start = end + 1;
        let body_end = element[body_start..].find(&close)? + body_start;
        return Some(&element[body_start..body_end]);
    }
    None
}

/// Concatenated text of every `<t>` run inside an `<is>` body (raw, as stored).
fn inline_runs(body: &str) -> Vec<String> {
    let mut runs = Vec::new();
    let mut index = 0usize;
    while let Some(offset) = body[index..].find("<t") {
        let at = index + offset;
        if !starts_tag(&body[at..], "t") {
            index = at + 2;
            continue;
        }
        let Ok(end) = tag_end(body, at) else {
            break;
        };
        if body[at..=end].ends_with("/>") {
            index = end + 1;
            continue;
        }
        let Some(close) = body[end + 1..].find("</t>") else {
            break;
        };
        runs.push(body[end + 1..end + 1 + close].to_string());
        index = end + 1 + close + 4;
    }
    runs
}

/// True when the model's decoded text is what the source runs spell out.
///
/// The model cannot represent inline run formatting (only shared strings carry
/// `rich_text` runs, #3193), so a run-formatted cell is compared on text alone.
/// Two shapes are accepted, for 1..N runs:
///
/// * the model text equals **any concatenation of consecutive runs** (the full
///   string Excel shows, or a window of it); and
/// * the model text equals the **last** run (trimmed): umya's inline reader
///   keeps only the last `<t>` it walks into, and trims it.
///
/// Run entities are decoded before the comparison (`it&#225;lico` is
/// `itálico`). A genuinely edited text matches neither and takes the rebuild
/// path, which warns `rich_text_flattened` and preserves everything else.
fn inline_text_matches(body: &str, text: &str) -> bool {
    let runs: Vec<String> = inline_runs(body)
        .iter()
        .map(|run| xml_unescape(run))
        .collect();
    if runs.is_empty() {
        return text.is_empty();
    }
    for start in 0..runs.len() {
        let mut accumulated = String::new();
        for run in &runs[start..] {
            accumulated.push_str(run);
            if accumulated == text {
                return true;
            }
        }
    }
    runs.last().is_some_and(|last| last.trim() == text.trim())
}

/// True when the source `<c>` already stores exactly what the model asks for.
fn matches_source(
    xml: &str,
    source: &SourceCell,
    desired: &Desired,
    shared: &SharedStrings,
) -> bool {
    let raw = &xml[source.start..source.end];
    let opening = raw.split_once('>').map_or(raw, |(head, _)| head);
    let type_attr = attribute(opening, "t");
    let formula = child_body(raw, "f");
    let value = child_body(raw, "v");
    match desired {
        Desired::Formula(body) => {
            formula.is_some_and(|stored| xml_unescape(stored) == body.as_str())
        }
        Desired::Number(number) => {
            formula.is_none()
                && matches!(type_attr, None | Some("n"))
                && value
                    .and_then(|v| v.parse::<f64>().ok())
                    .is_some_and(|stored| stored == *number)
        }
        Desired::Bool(flag) => {
            formula.is_none()
                && type_attr == Some("b")
                && value.is_some_and(|v| v == if *flag { "1" } else { "0" })
        }
        Desired::Error(error) => {
            type_attr == Some("e") && value.is_some_and(|v| xml_unescape(v) == error.as_str())
        }
        Desired::Text(text) => {
            if formula.is_some() {
                return false;
            }
            match type_attr {
                Some("s") => value
                    .and_then(|v| v.parse::<usize>().ok())
                    .and_then(|index| shared.text_at(index))
                    .is_some_and(|stored| stored == text),
                Some("inlineStr") => {
                    child_body(raw, "is").is_some_and(|is| inline_text_matches(is, text))
                }
                // A text value stored in `<v>` without a type marker is still
                // XML-escaped on disk; the model holds the decoded text.
                None => value.is_some_and(|v| xml_unescape(v) == text.as_str()),
                Some(_) => false,
            }
        }
        Desired::Empty => formula.is_none() && value.is_none() && child_body(raw, "is").is_none(),
    }
}
