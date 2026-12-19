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
use crate::ooxml::xml::{element_matches, Document, CHART_NS};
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
            let Some(updated) = patch_chart_xml(&xml, data) else {
                continue;
            };
            if updated.as_bytes() != bytes.as_slice() {
                updates.insert(part.to_string(), updated.into_bytes());
            }
        }
    }
    updates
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
