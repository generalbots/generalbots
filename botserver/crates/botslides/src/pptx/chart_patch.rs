//! #4188 — update native chart caches when a chart's model values change.
//!
//! The preserve path keeps a PowerPoint chart as its original part
//! (`ppt/charts/chartN.xml`) and its embedded workbook. Editing the canvas
//! values only changed the deck model, so the exported chart still carried the
//! old cached points and PowerPoint displayed stale numbers. This module
//! splices the edited numeric values into each series' existing cached points,
//! leaving every other byte of the chart XML — chart type, styling, formulas,
//! relationships and caches for untouched points — exactly as authored.
//!
//! It is deliberately conservative: a chart is only patched when the source
//! series/point structure matches the model one-to-one. Anything else leaves
//! the part untouched instead of risking a malformed chart.

use std::collections::BTreeMap;

use crate::ooxml::package::read_part_bytes;
use crate::ooxml::scan::{attribute_text, find_open, unescape_xml};
use crate::ooxml::xml::{attr_any_local, element_matches, Document, CHART_NS};
use crate::types::ChartData;

use super::graph_parts::{is_relationship_attribute, relationships};
use super::model::ModelSlide;
use super::source::SourceTexts;

struct CachedPoint {
    idx: usize,
    ordinal: usize,
    text: String,
    value_range: (usize, usize),
}

/// Plans the chart-part replacements for every paired slide. The returned map
/// is keyed by package part name and holds the complete updated XML bytes.
pub(super) fn plan_chart_updates(
    original: &[u8],
    pairs: &[(usize, usize)],
    source: &SourceTexts,
    model: &[ModelSlide],
) -> BTreeMap<String, Vec<u8>> {
    let mut updates = BTreeMap::new();
    for (model_index, source_index) in pairs {
        let Some(model_slide) = model.get(*model_index) else {
            continue;
        };
        let Some(source_slide) = source.slides.get(*source_index) else {
            continue;
        };
        // Only patch when every source chart frame is a modelled chart, so
        // document order cannot pair a supported chart with a different frame.
        if source_slide.charts == 0
            || source_slide.charts != model_slide.charts
            || model_slide.chart_data.len() != model_slide.charts
        {
            continue;
        }
        let Some(slide_bytes) = read_part_bytes(original, &source_slide.part).ok().flatten() else {
            continue;
        };
        let slide_xml = String::from_utf8_lossy(&slide_bytes);
        let Ok(document) = Document::parse(&slide_xml) else {
            continue;
        };
        let Ok(rels) = relationships(original, &source_slide.part) else {
            continue;
        };
        let mut chart_refs: Vec<String> = Vec::new();
        for element in &document.elements {
            if !element_matches(element, "chart", CHART_NS) {
                continue;
            }
            let rel_id = element
                .attrs
                .iter()
                .find(|attr| is_relationship_attribute(attr))
                .map(|attr| attr.value.clone())
                .unwrap_or_default();
            chart_refs.push(rel_id);
        }
        if chart_refs.len() != model_slide.chart_data.len()
            || chart_refs.iter().any(|rel_id| rel_id.is_empty())
        {
            continue;
        }
        for (chart_index, rel_id) in chart_refs.iter().enumerate() {
            let Some(rel) = rels.get(rel_id) else {
                continue;
            };
            if rel.external || !rel.rel_type.to_ascii_lowercase().ends_with("/chart") {
                continue;
            }
            let Some(part) = rel.target.as_deref() else {
                continue;
            };
            if !part.starts_with("ppt/charts/") || !part.ends_with(".xml") {
                continue;
            }
            let Some(data) = model_slide.chart_data.get(chart_index) else {
                continue;
            };
            let Some(bytes) = read_part_bytes(original, part).ok().flatten() else {
                continue;
            };
            let xml = String::from_utf8_lossy(&bytes);
            let updated_chart = patch_chart_xml(&xml, data)
                .filter(|updated| updated.as_bytes() != bytes.as_slice());
            let working_xml = updated_chart.clone().unwrap_or_else(|| xml.to_string());
            if let Some(updated) = updated_chart {
                updates.insert(part.to_string(), updated.into_bytes());
            }
            // #4188 — PowerPoint Edit Data reads the embedded workbook, not the
            // chart cache. Keep the workbook cells referenced by the chart's
            // series formulas in sync with the same edited model values.
            if let Some(workbook_part) = chart_workbook_part(original, part, &working_xml) {
                if let Some(workbook_bytes) =
                    read_part_bytes(original, &workbook_part).ok().flatten()
                {
                    if let Some(updated_workbook) =
                        patch_workbook_xlsx(&workbook_bytes, &working_xml, data)
                    {
                        if updated_workbook != workbook_bytes {
                            updates.insert(workbook_part, updated_workbook);
                        }
                    }
                }
            }
        }
    }
    updates
}

/// The embedded `.xlsx` part a chart points at through `c:externalData`.
/// External linked workbooks have no package part to patch and are skipped.
fn chart_workbook_part(original: &[u8], chart_part: &str, chart_xml: &str) -> Option<String> {
    let document = Document::parse(chart_xml).ok()?;
    let rel_id = document
        .elements
        .iter()
        .filter(|element| element.local == "externalData")
        .flat_map(|element| element.attrs.iter())
        .find(|attr| is_relationship_attribute(attr))
        .map(|attr| attr.value.clone())?;
    let rels = relationships(original, chart_part).ok()?;
    let rel = rels.get(&rel_id)?;
    if rel.external {
        return None;
    }
    let target = rel.target.clone()?;
    if target.starts_with("ppt/embeddings/")
        && (target.ends_with(".xlsx") || target.ends_with(".xlsm"))
    {
        Some(target)
    } else {
        None
    }
}

/// Sheet name -> worksheet part inside an embedded workbook package.
fn workbook_sheet_parts(xlsx: &[u8]) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let Ok(Some(bytes)) = read_part_bytes(xlsx, "xl/workbook.xml") else {
        return out;
    };
    let xml = String::from_utf8_lossy(&bytes);
    let Ok(document) = Document::parse(&xml) else {
        return out;
    };
    let Ok(rels) = relationships(xlsx, "xl/workbook.xml") else {
        return out;
    };
    for element in &document.elements {
        if element.local != "sheet" {
            continue;
        }
        let Some(name) = attr_any_local(element, "name") else {
            continue;
        };
        let Some(rel_id) = attr_any_local(element, "id") else {
            continue;
        };
        let Some(rel) = rels.get(rel_id) else {
            continue;
        };
        if rel.external {
            continue;
        }
        let Some(target) = &rel.target else {
            continue;
        };
        out.insert(name.to_string(), target.clone());
    }
    out
}

fn resolve_sheet_part(
    sheets: &BTreeMap<String, String>,
    sheet: Option<&str>,
) -> Option<String> {
    match sheet {
        Some(name) => sheets
            .get(name)
            .or_else(|| {
                sheets
                    .iter()
                    .find(|(key, _)| key.eq_ignore_ascii_case(name))
                    .map(|(_, part)| part)
            })
            .cloned(),
        None => {
            if sheets.len() == 1 {
                sheets.values().next().cloned()
            } else {
                None
            }
        }
    }
}

/// Updates the numeric cells referenced by the chart series formulas in the
/// embedded workbook. Leaves formulas and styles intact and only rewrites the
/// worksheet entries whose cached value differs from the model.
fn patch_workbook_xlsx(xlsx: &[u8], chart_xml: &str, data: &ChartData) -> Option<Vec<u8>> {
    if data.datasets.is_empty() {
        return None;
    }
    let series = block_ranges(chart_xml, "<c:ser", "</c:ser>");
    if series.len() != data.datasets.len() {
        return None;
    }
    let sheets = workbook_sheet_parts(xlsx);
    if sheets.is_empty() {
        return None;
    }
    let mut per_sheet: BTreeMap<String, Vec<(String, f64)>> = BTreeMap::new();
    let mut saw_formula = false;
    for ((series_start, series_end), dataset) in series.iter().zip(data.datasets.iter()) {
        let series_xml = chart_xml.get(*series_start..*series_end)?;
        let Some(formula) = series_value_formula(series_xml) else {
            continue;
        };
        saw_formula = true;
        let (sheet, cells) = parse_formula_cells(&formula)?;
        if cells.len() != dataset.data.len() {
            return None;
        }
        let sheet_part = resolve_sheet_part(&sheets, sheet.as_deref())?;
        let entries = per_sheet.entry(sheet_part).or_default();
        for (cell, value) in cells.into_iter().zip(dataset.data.iter()) {
            if !value.is_finite() {
                return None;
            }
            entries.push((cell, *value));
        }
    }
    if !saw_formula || per_sheet.is_empty() {
        return None;
    }
    let mut updated_parts: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    for (sheet_part, updates) in &per_sheet {
        let Some(bytes) = read_part_bytes(xlsx, sheet_part).ok().flatten() else {
            return None;
        };
        let xml = String::from_utf8_lossy(&bytes);
        let Some(updated) = patch_sheet_cells(&xml, updates) else {
            continue;
        };
        if updated.as_bytes() != bytes.as_slice() {
            updated_parts.insert(sheet_part.clone(), updated.into_bytes());
        }
    }
    if updated_parts.is_empty() {
        return None;
    }
    let targets: Vec<String> = updated_parts.keys().cloned().collect();
    let updated = crate::ooxml::rewrite_package(xlsx, &targets, |name, content| {
        let Some(replacement) = updated_parts.get(name) else {
            return Ok(None);
        };
        if replacement.as_slice() == content {
            return Ok(None);
        }
        Ok(Some(replacement.clone()))
    })
    .ok()?;
    if updated.as_slice() != xlsx {
        Some(updated)
    } else {
        None
    }
}

/// `<c:f>` formula inside a series' value (`c:val` / `c:yVal`) reference.
fn series_value_formula(series_xml: &str) -> Option<String> {
    let (val_start, val_end) = value_cache_range(series_xml, 0)?;
    let val = series_xml.get(val_start..val_end)?;
    let start = find_open(val, 0, "<c:f")?;
    let open_end = val[start..].find('>')?;
    if val[start..=start + open_end].trim_end().ends_with("/>") {
        return None;
    }
    let body_start = start + open_end + 1;
    let close = val[body_start..].find("</c:f>")?;
    let text = unescape_xml(&val[body_start..body_start + close])
        .trim()
        .to_string();
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

fn parse_cell_ref(raw: &str) -> Option<(usize, usize)> {
    let text = raw.trim().replace('$', "");
    let split = text.find(|ch: char| ch.is_ascii_digit())?;
    if split == 0 || split == text.len() {
        return None;
    }
    let (letters, digits) = text.split_at(split);
    let mut col = 0usize;
    for ch in letters.chars() {
        if !ch.is_ascii_alphabetic() {
            return None;
        }
        let value = ch.to_ascii_uppercase() as usize - 'A' as usize + 1;
        col = col.checked_mul(26)?.checked_add(value)?;
    }
    let row = digits.parse::<usize>().ok()?;
    if row == 0 || col == 0 {
        return None;
    }
    Some((row, col))
}

fn column_letters(mut col: usize) -> String {
    let mut letters = String::new();
    while col > 0 {
        let remainder = (col - 1) % 26;
        letters.insert(0, char::from(b'A' + remainder as u8));
        col = (col - 1) / 26;
    }
    letters
}

fn cell_reference(row: usize, col: usize) -> String {
    format!("{}{row}", column_letters(col))
}

/// Parses `Sheet1!$B$2:$B$3` (or `'Sheet 1'!$B$2:$B$3`) into sheet name plus
/// cell references in value order. Single cells and one-row/one-column
/// contiguous ranges are supported; anything else is refused conservatively.
fn parse_formula_cells(formula: &str) -> Option<(Option<String>, Vec<String>)> {
    let expression = formula.trim().trim_start_matches('=');
    let (sheet, range) = match expression.rsplit_once('!') {
        Some((sheet, range)) => {
            let mut name = sheet.trim();
            if name.starts_with('\'') && name.ends_with('\'') && name.len() >= 2 {
                name = &name[1..name.len() - 1];
            }
            let name = name.replace("''", "'");
            (Some(name), range.trim())
        }
        None => (None, expression.trim()),
    };
    let (start, end) = match range.split_once(':') {
        Some((start, end)) => (start.trim(), end.trim()),
        None => (range, range),
    };
    let (row1, col1) = parse_cell_ref(start)?;
    let (row2, col2) = parse_cell_ref(end)?;
    let mut refs = Vec::new();
    if row1 == row2 && col1 == col2 {
        refs.push(cell_reference(row1, col1));
    } else if col1 == col2 && row2 >= row1 {
        for row in row1..=row2 {
            refs.push(cell_reference(row, col1));
        }
    } else if row1 == row2 && col2 >= col1 {
        for col in col1..=col2 {
            refs.push(cell_reference(row1, col));
        }
    } else {
        return None;
    }
    if refs.is_empty() || refs.len() > 10_000 {
        return None;
    }
    Some((sheet, refs))
}

fn strip_cell_type_attr(open_tag: &str, name: &str) -> String {
    let mut current = open_tag.to_string();
    loop {
        let mut found = None;
        for separator in [" ", "\t", "\n", "\r"] {
            let needle = format!("{separator}{name}=\"");
            if let Some(position) = current.find(&needle) {
                found = Some((position, needle.len()));
                break;
            }
        }
        let Some((position, length)) = found else {
            break;
        };
        let value_start = position + length;
        let Some(quote) = current[value_start..].find('"') else {
            break;
        };
        let end = value_start + quote + 1;
        current.replace_range(position..end, "");
    }
    current
}

fn patch_sheet_cells(sheet_xml: &str, updates: &[(String, f64)]) -> Option<String> {
    let document = Document::parse(sheet_xml).ok()?;
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    for (cell_ref, value) in updates {
        let Some((cell_index, cell)) = document
            .elements
            .iter()
            .enumerate()
            .find(|(_, element)| {
                element.local == "c"
                    && attr_any_local(element, "r") == Some(cell_ref.as_str())
            })
        else {
            return None;
        };
        let existing_value = document
            .descendants(cell_index)
            .into_iter()
            .find(|(_, element)| element.local == "v")
            .map(|(_, element)| element);
        let open_tag = sheet_xml.get(cell.start..cell.open_end)?;
        let cleaned = strip_cell_type_attr(open_tag, "t");
        if cleaned != open_tag {
            edits.push((cell.start, cell.open_end, cleaned));
        }
        match existing_value {
            Some(v) if !v.self_closing => {
                let close_start = v.close_start?;
                let old = sheet_xml.get(v.open_end..close_start)?.trim();
                if old
                    .parse::<f64>()
                    .ok()
                    .is_some_and(|old| old.is_finite() && (old - *value).abs() <= 1e-9)
                {
                    continue;
                }
                edits.push((v.open_end, close_start, format_number(*value)));
            }
            Some(v) => {
                edits.push((v.start, v.end, format!("<v>{}</v>", format_number(*value))));
            }
            None => {
                if cell.self_closing {
                    return None;
                }
                let close_start = cell.close_start?;
                edits.push((
                    close_start,
                    close_start,
                    format!("<v>{}</v>", format_number(*value)),
                ));
            }
        }
    }
    if edits.is_empty() {
        return None;
    }
    edits.sort_by(|left, right| right.0.cmp(&left.0));
    let mut output = sheet_xml.to_string();
    for (start, end, replacement) in edits {
        if start > end
            || end > output.len()
            || !output.is_char_boundary(start)
            || !output.is_char_boundary(end)
        {
            return None;
        }
        output.replace_range(start..end, &replacement);
    }
    Some(output)
}

/// Rewrites the cached numeric values of each series to match the model. Returns
/// `None` when the chart is unchanged or its structure does not line up.
fn patch_chart_xml(xml: &str, data: &ChartData) -> Option<String> {
    if data.datasets.is_empty() {
        return None;
    }
    let series = block_ranges(xml, "<c:ser", "</c:ser>");
    if series.len() != data.datasets.len() {
        return None;
    }
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    for (range, dataset) in series.iter().zip(data.datasets.iter()) {
        let (series_start, series_end) = *range;
        let series_xml = xml.get(series_start..series_end)?;
        let (val_start, val_end) = value_cache_range(series_xml, series_start)?;
        let points = scan_points(xml, val_start, val_end);
        if points.is_empty() || points.len() != dataset.data.len() {
            return None;
        }
        for (point, value) in points.iter().zip(dataset.data.iter()) {
            if !value.is_finite() {
                return None;
            }
            let old = point.text.trim().parse::<f64>().ok()?;
            if !old.is_finite() {
                return None;
            }
            if (old - *value).abs() <= 1e-9 {
                continue;
            }
            let (start, end) = point.value_range;
            if start > end || end > xml.len() || !xml.is_char_boundary(start) || !xml.is_char_boundary(end) {
                return None;
            }
            edits.push((start, end, format_number(*value)));
        }
    }
    if edits.is_empty() {
        return None;
    }
    edits.sort_by(|left, right| right.0.cmp(&left.0));
    let mut output = xml.to_string();
    for (start, end, replacement) in edits {
        output.replace_range(start..end, &replacement);
    }
    Some(output)
}

fn format_number(value: f64) -> String {
    if value == 0.0 {
        "0".to_string()
    } else {
        format!("{value}")
    }
}

/// The absolute range of the first `<c:val>` (or `<c:yVal>`) element in one
/// series block, from its opening tag to just before its closing tag.
fn value_cache_range(series_xml: &str, base: usize) -> Option<(usize, usize)> {
    let (start, close_tag) = match find_open(series_xml, 0, "<c:val") {
        Some(start) => (start, "</c:val>"),
        None => (
            find_open(series_xml, 0, "<c:yVal")?,
            "</c:yVal>",
        ),
    };
    let open_end = series_xml[start..].find('>')?;
    if series_xml[start..=start + open_end].trim_end().ends_with("/>") {
        return None;
    }
    let body_start = start + open_end + 1;
    let close = series_xml[body_start..].find(close_tag)?;
    Some((base + start, base + body_start + close))
}

fn scan_points(xml: &str, from: usize, to: usize) -> Vec<CachedPoint> {
    let Some(fragment) = xml.get(from..to) else {
        return Vec::new();
    };
    let mut points = Vec::new();
    let mut cursor = 0usize;
    let mut ordinal = 0usize;
    while let Some(raw_start) = find_open(fragment, cursor, "<c:pt") {
        let Some(open_end) = fragment[raw_start..].find('>') else {
            break;
        };
        let tag_end = raw_start + open_end;
        let open_tag = &fragment[raw_start..=tag_end];
        if open_tag.trim_end().ends_with("/>") {
            cursor = tag_end + 1;
            continue;
        }
        let body_start = tag_end + 1;
        let Some(close_offset) = fragment[body_start..].find("</c:pt>") else {
            break;
        };
        let body_end = body_start + close_offset;
        let body = &fragment[body_start..body_end];
        if let Some((text, (rel_start, rel_end))) = first_value(body) {
            let index = attribute_text(open_tag, "idx")
                .and_then(|value| value.trim().parse::<usize>().ok())
                .unwrap_or(ordinal);
            points.push(CachedPoint {
                idx: index,
                ordinal,
                text,
                value_range: (from + body_start + rel_start, from + body_start + rel_end),
            });
            ordinal = ordinal.saturating_add(1);
        }
        cursor = body_end + "</c:pt>".len();
    }
    points.sort_by_key(|point| (point.idx, point.ordinal));
    points
}

/// First `<c:v>` text of one `<c:pt>` body with its relative byte range.
fn first_value(body: &str) -> Option<(String, (usize, usize))> {
    let start = find_open(body, 0, "<c:v")?;
    let open_end = body[start..].find('>')?;
    if body[start..=start + open_end].trim_end().ends_with("/>") {
        return None;
    }
    let value_start = start + open_end + 1;
    let close = body[value_start..].find("</c:v>")?;
    let value_end = value_start + close;
    let text = unescape_xml(&body[value_start..value_end]).trim().to_string();
    Some((text, (value_start, value_end)))
}

fn block_ranges(xml: &str, open: &str, close: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut cursor = 0usize;
    while let Some(start) = find_open(xml, cursor, open) {
        let Some(offset) = xml[start..].find(close) else {
            break;
        };
        let end = start + offset + close.len();
        out.push((start, end));
        cursor = end;
    }
    out
}
