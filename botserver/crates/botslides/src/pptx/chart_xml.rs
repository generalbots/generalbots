//! #4842 — read, patch and reparse native chart XML caches.
//!
//! Only the `<c:v>` text of existing numeric cache points is replaced. Series,
//! chart type, styling, formulas, relationships and every other byte stay
//! untouched, and the updated XML must reparse with the planned point values
//! before it can be published.

use crate::ooxml::scan::{attribute_text, find_open, unescape_xml};
use crate::ooxml::xml::Document;

use super::chart_binding::ChartCacheEdit;

#[derive(Debug, Clone)]
pub(super) struct ScannedPoint {
    pub(super) idx: usize,
    pub(super) ordinal: usize,
    pub(super) value: f64,
    pub(super) value_range: (usize, usize),
}

#[derive(Debug, Clone)]
pub(super) struct ScannedSeries {
    pub(super) series_index: usize,
    pub(super) points: Vec<ScannedPoint>,
    pub(super) formula: Option<String>,
}

/// Scans the numeric value cache of every series in document order.
pub(super) fn scan_chart(xml: &str) -> Result<Vec<ScannedSeries>, String> {
    if Document::parse(xml).is_err() {
        return Err("chart XML is not well formed".to_string());
    }
    let series = block_ranges(xml, "<c:ser", "</c:ser>");
    if series.is_empty() {
        return Err("chart XML has no series".to_string());
    }
    let mut out = Vec::with_capacity(series.len());
    for (series_index, (start, end)) in series.iter().enumerate() {
        let series_xml = xml
            .get(*start..*end)
            .ok_or_else(|| "series range is outside chart XML".to_string())?;
        let (val_start, val_end) = value_cache_range(series_xml, *start)
            .ok_or_else(|| format!("series {series_index} has no numeric value cache"))?;
        let points = scan_points(xml, val_start, val_end);
        if points.is_empty() {
            return Err(format!("series {series_index} has no cached numeric points"));
        }
        let mut scanned = Vec::with_capacity(points.len());
        for point in points {
            let value = point
                .text
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|value| value.is_finite())
                .ok_or_else(|| {
                    format!("series {series_index} point {} is not finite", point.idx)
                })?;
            scanned.push(ScannedPoint {
                idx: point.idx,
                ordinal: point.ordinal,
                value,
                value_range: point.value_range,
            });
        }
        out.push(ScannedSeries {
            series_index,
            points: scanned,
            formula: series_value_formula(series_xml),
        });
    }
    Ok(out)
}

/// Replaces only the planned cache point values. Returns `Ok(None)` when no
/// edit belongs to this chart.
pub(super) fn apply_chart_cache_edits(
    xml: &str,
    series: &[ScannedSeries],
    edits: &[ChartCacheEdit],
) -> Result<Option<String>, String> {
    if edits.is_empty() {
        return Ok(None);
    }
    let mut replacements: Vec<(usize, usize, String)> = Vec::with_capacity(edits.len());
    let mut seen: std::collections::HashSet<(usize, usize)> = std::collections::HashSet::new();
    for edit in edits {
        let Some(scanned) = series.iter().find(|item| item.series_index == edit.series_index)
        else {
            return Err(format!("chart edit names unknown series {}", edit.series_index));
        };
        let matches: Vec<&ScannedPoint> = scanned
            .points
            .iter()
            .filter(|point| point.idx == edit.point_id)
            .collect();
        let [point] = matches.as_slice() else {
            return Err(format!(
                "chart point {} in series {} is missing or ambiguous",
                edit.point_id, edit.series_index
            ));
        };
        if !seen.insert((edit.series_index, edit.point_id)) {
            return Err("duplicate chart cache assignment".to_string());
        }
        let (start, end) = point.value_range;
        if start > end
            || end > xml.len()
            || !xml.is_char_boundary(start)
            || !xml.is_char_boundary(end)
        {
            return Err("chart cache point range is invalid".to_string());
        }
        if !edit.desired_value.is_finite() {
            return Err("chart cache value is not finite".to_string());
        }
        replacements.push((start, end, format_number(edit.desired_value)));
    }
    replacements.sort_by(|left, right| right.0.cmp(&left.0));
    let mut output = xml.to_string();
    for (start, end, replacement) in replacements {
        if start > end
            || end > output.len()
            || !output.is_char_boundary(start)
            || !output.is_char_boundary(end)
        {
            return Err("chart cache replacement is outside the chart XML".to_string());
        }
        output.replace_range(start..end, &replacement);
    }
    Ok(Some(output))
}

/// Reparses the updated chart XML and proves every planned point landed while
/// every untouched cache point and formula stayed unchanged.
pub(super) fn verify_chart_cache_patch(
    original_xml: &str,
    updated_xml: &str,
    edits: &[ChartCacheEdit],
) -> Result<(), String> {
    Document::parse(updated_xml).map_err(|_| "patched chart XML is not well formed".to_string())?;
    let before = scan_chart(original_xml)?;
    let after = scan_chart(updated_xml)?;
    if before.len() != after.len() {
        return Err("patched chart series count changed".to_string());
    }
    for (old_series, new_series) in before.iter().zip(after.iter()) {
        if old_series.series_index != new_series.series_index
            || old_series.points.len() != new_series.points.len()
            || old_series.formula != new_series.formula
        {
            return Err("patched chart structure changed".to_string());
        }
        for (old_point, new_point) in old_series.points.iter().zip(new_series.points.iter()) {
            if old_point.idx != new_point.idx || old_point.ordinal != new_point.ordinal {
                return Err("patched chart point identity changed".to_string());
            }
            let edit = edits.iter().find(|edit| {
                edit.series_index == new_series.series_index && edit.point_id == new_point.idx
            });
            let expected = edit
                .map(|edit| edit.desired_value)
                .unwrap_or(old_point.value);
            if (new_point.value - expected).abs() > 1e-9 {
                return Err(format!(
                    "patched chart point {} in series {} holds {} instead of {expected}",
                    new_point.idx, new_series.series_index, new_point.value
                ));
            }
        }
    }
    Ok(())
}

fn format_number(value: f64) -> String {
    if value == 0.0 {
        "0".to_string()
    } else {
        format!("{value}")
    }
}

/// The `<c:f>` formula inside a series' value (`c:val` / `c:yVal`) reference.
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

/// The absolute range of the first `<c:val>` (or `<c:yVal>`) element in one
/// series block, from its opening tag to just before its closing tag.
fn value_cache_range(series_xml: &str, base: usize) -> Option<(usize, usize)> {
    let (start, close_tag) = match find_open(series_xml, 0, "<c:val") {
        Some(start) => (start, "</c:val>"),
        None => (find_open(series_xml, 0, "<c:yVal")?, "</c:yVal>"),
    };
    let open_end = series_xml[start..].find('>')?;
    if series_xml[start..=start + open_end].trim_end().ends_with("/>") {
        return None;
    }
    let body_start = start + open_end + 1;
    let close = series_xml[body_start..].find(close_tag)?;
    Some((base + start, base + body_start + close))
}

struct CachedPoint {
    idx: usize,
    ordinal: usize,
    text: String,
    value_range: (usize, usize),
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
