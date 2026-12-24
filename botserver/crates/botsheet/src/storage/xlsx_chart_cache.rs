//! Chart cache reconciliation for the XLSX preserve path (#4252).
//!
//! When a save changes cells inside a chart series range, cached points in
//! `xl/charts/chart*.xml` would otherwise keep rendering stale values. The
//! series formula and chart styling stay untouched; the corresponding
//! `numCache`/`strCache` is rebuilt from the recalculated model, or inserted
//! when the source chart carried no cache for that affected reference.

use std::collections::HashSet;

use crate::types::Spreadsheet;
use botsheet_core::engine::value::CellValue;

use super::xlsx_xml::{xml_escape, xml_unescape, XmlScanner};

type ChangedCells = HashSet<(String, u32, u32)>;

pub(crate) fn reconcile_chart_caches(
    entries: &mut [(String, Vec<u8>)],
    sheet: &Spreadsheet,
    changed: &ChangedCells,
) -> Result<bool, String> {
    if changed.is_empty() {
        return Ok(false);
    }
    let mut changed_any = false;
    for (name, data) in entries.iter_mut() {
        if !(name.starts_with("xl/charts/") && name.ends_with(".xml")) {
            continue;
        }
        let text = String::from_utf8_lossy(data).to_string();
        let updated = reconcile_chart_xml(&text, sheet, changed)
            .map_err(|reason| format!("{name}: chart cache reconcile failed: {reason}"))?;
        if updated != text {
            *data = updated.into_bytes();
            changed_any = true;
        }
    }
    Ok(changed_any)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RefKind {
    Num,
    Str,
}

fn reconcile_chart_xml(
    xml: &str,
    sheet: &Spreadsheet,
    changed: &ChangedCells,
) -> Result<String, String> {
    let mut scanner = XmlScanner::new(xml);
    let mut tags = Vec::new();
    while let Some(tag) = scanner.next_tag()? {
        tags.push(tag);
    }
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    let mut index = 0usize;
    while index < tags.len() {
        let tag = &tags[index];
        let kind = match tag.local.as_str() {
            "numRef" if !tag.closing => Some(RefKind::Num),
            "strRef" if !tag.closing => Some(RefKind::Str),
            _ => None,
        };
        let Some(kind) = kind else {
            index += 1;
            continue;
        };
        let ref_name = tag.local.clone();
        let ref_prefix = tag.prefix.clone();
        let mut depth = 1usize;
        let mut end_index = index + 1;
        while end_index < tags.len() {
            if tags[end_index].local == ref_name {
                if tags[end_index].closing {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        break;
                    }
                } else if !tags[end_index].self_closing {
                    depth += 1;
                }
            }
            end_index += 1;
        }
        if end_index >= tags.len() {
            index += 1;
            continue;
        }
        let mut formula = None;
        let mut formula_open: Option<usize> = None;
        let mut formula_end: Option<usize> = None;
        let mut cache_span: Option<(usize, usize, String, String)> = None;
        let mut cache_open: Option<(usize, String, String)> = None;
        for child in &tags[index + 1..end_index] {
            if child.local == "f" {
                if child.closing {
                    if let Some(start) = formula_open.take() {
                        formula = Some(xml_unescape(&xml[start..child.start]));
                        formula_end = Some(child.end);
                    }
                } else if child.self_closing {
                    formula = Some(String::new());
                    formula_end = Some(child.end);
                } else {
                    formula_open = Some(child.end);
                }
            }
            if (child.local == "numCache" || child.local == "strCache") && !child.closing {
                let cache = match &cache_open {
                    Some((_, qname, prefix)) => (qname.clone(), prefix.clone()),
                    None => (child.qname.clone(), child.prefix.clone()),
                };
                if child.self_closing {
                    cache_span = Some((child.start, child.end, cache.0, cache.1));
                } else {
                    cache_open = Some((child.start, cache.0, cache.1));
                }
            } else if (child.local == "numCache" || child.local == "strCache") && child.closing {
                if let Some((start, qname, prefix)) = cache_open.take() {
                    cache_span = Some((start, child.end, qname, prefix));
                }
            }
        }
        let Some(formula) = formula else {
            index = end_index + 1;
            continue;
        };
        let areas = parse_areas(&formula, sheet).map_err(|reason| {
            format!("{reason}; refusing to preserve a possibly stale chart cache")
        })?;
        let intersects = areas.iter().any(|area| {
            changed.contains(&(
                sheet.worksheets[area.0].name.clone(),
                area.1,
                area.2,
            )) || (area.1..=area.3).any(|row| {
                (area.2..=area.4).any(|col| {
                    changed.contains(&(sheet.worksheets[area.0].name.clone(), row, col))
                })
            })
        });
        if !intersects {
            index = end_index + 1;
            continue;
        }
        if let Some((start, end, qname, prefix)) = cache_span {
            let replacement = build_cache(
                &kind,
                &qname,
                &prefix,
                &areas,
                sheet,
                &xml[start..end],
            );
            edits.push((start, end, replacement));
        } else if let Some(insert) = formula_end {
            // A chart with no cache for an affected reference needs the current
            // points written so readers that do not recalculate never render a
            // blank series. Non-numeric category refs are left alone.
            if areas_have_value(&kind, &areas, sheet) {
                let qname = match kind {
                    RefKind::Num => "numCache",
                    RefKind::Str => "strCache",
                };
                let qualified = if ref_prefix.is_empty() {
                    qname.to_string()
                } else {
                    format!("{ref_prefix}:{qname}")
                };
                let replacement = build_cache(
                    &kind,
                    &qualified,
                    &ref_prefix,
                    &areas,
                    sheet,
                    "",
                );
                edits.push((insert, insert, replacement));
            }
        }
        index = end_index + 1;
    }
    if edits.is_empty() {
        return Ok(xml.to_string());
    }
    edits.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    let mut out = xml.to_string();
    for (start, end, replacement) in edits {
        if start <= end && end <= out.len() {
            out.replace_range(start..end, &replacement);
        }
    }
    Ok(out)
}

fn build_cache(
    kind: &RefKind,
    qname: &str,
    prefix: &str,
    areas: &[(usize, u32, u32, u32, u32)],
    sheet: &Spreadsheet,
    old_cache: &str,
) -> String {
    let pt = |local: &str| {
        if prefix.is_empty() {
            local.to_string()
        } else {
            format!("{prefix}:{local}")
        }
    };
    let old_format = cache_format_code(old_cache);
    let mut count = 0usize;
    let mut points: Vec<(usize, String)> = Vec::new();
    for (ws_index, r0, c0, r1, c1) in areas {
        let Some(worksheet) = sheet.worksheets.get(*ws_index) else {
            continue;
        };
        for row in *r0..=*r1 {
            for col in *c0..=*c1 {
                let cell = worksheet.data.get(&format!("{row},{col}"));
                match kind {
                    RefKind::Num => {
                        if let Some(number) = cell.and_then(cell_number) {
                            points.push((count, format_number(number)));
                        }
                    }
                    RefKind::Str => {
                        if let Some(cell) = cell {
                            points.push((count, cell.value.clone().unwrap_or_default()));
                        }
                    }
                }
                count += 1;
            }
        }
    }
    let mut out = format!("<{qname}>");
    if *kind == RefKind::Num {
        if let Some(code) = old_format.as_deref() {
            out.push_str(&format!(
                "<{}>{}</{}>",
                pt("formatCode"),
                xml_escape(code, false),
                pt("formatCode")
            ));
        } else {
            out.push_str(&format!("<{}>General</{}>", pt("formatCode"), pt("formatCode")));
        }
    }
    out.push_str(&format!(r#"<{} val="{}"/>"#, pt("ptCount"), count));
    for (index, value) in points {
        out.push_str(&format!(
            r#"<{} idx="{}"><{}>{}</{}></{}>"#,
            pt("pt"),
            index,
            pt("v"),
            if *kind == RefKind::Num {
                value
            } else {
                xml_escape(&value, false)
            },
            pt("v"),
            pt("pt")
        ));
    }
    out.push_str(&format!("</{qname}>"));
    out
}

/// True when at least one cell inside the affected ranges has a cache point
/// for the reference kind (numeric for `numCache`, present text for `strCache`).
fn areas_have_value(
    kind: &RefKind,
    areas: &[(usize, u32, u32, u32, u32)],
    sheet: &Spreadsheet,
) -> bool {
    areas.iter().any(|(ws_index, r0, c0, r1, c1)| {
        let Some(worksheet) = sheet.worksheets.get(*ws_index) else {
            return false;
        };
        (*r0..=*r1).any(|row| {
            (*c0..=*c1).any(|col| {
                let cell = worksheet.data.get(&format!("{row},{col}"));
                match kind {
                    RefKind::Num => cell.and_then(cell_number).is_some(),
                    RefKind::Str => cell.is_some(),
                }
            })
        })
    })
}

fn cell_number(cell: &crate::types::CellData) -> Option<f64> {
    if let Some(CellValue::Number(number)) = &cell.typed {
        if number.is_finite() {
            return Some(*number);
        }
    }
    cell.value.as_deref()?.trim().parse::<f64>().ok()
}

fn format_number(number: f64) -> String {
    if number == 0.0 {
        return "0".to_string();
    }
    if number.fract() == 0.0 && number.abs() < 9_007_199_254_740_992.0 {
        return format!("{}", number as i64);
    }
    number.to_string()
}

fn cache_format_code(cache: &str) -> Option<String> {
    let mut scanner = XmlScanner::new(cache);
    let mut pending: Option<usize> = None;
    while let Ok(Some(tag)) = scanner.next_tag() {
        if tag.local != "formatCode" {
            continue;
        }
        if tag.closing {
            if let Some(start) = pending.take() {
                if start <= tag.start {
                    return Some(xml_unescape(&cache[start..tag.start]));
                }
            }
        } else if !tag.self_closing {
            pending = Some(tag.end);
        }
    }
    None
}

/// Parses a chart formula reference into worksheet-index and 0-based bounds.
fn parse_areas(
    formula: &str,
    sheet: &Spreadsheet,
) -> Result<Vec<(usize, u32, u32, u32, u32)>, String> {
    let parts = split_union(formula);
    if parts.iter().all(|part| part.trim().is_empty()) {
        return Err(format!("unparseable chart reference '{}'", formula.trim()));
    }
    let mut out = Vec::new();
    for part in parts {
        let trimmed = part.trim();
        let (sheet_name, cell_part) = split_sheet(trimmed)
            .ok_or_else(|| format!("unparseable chart reference '{}'", formula.trim()))?;
        let ws_index = match sheet_name {
            Some(name) => sheet
                .worksheets
                .iter()
                .position(|ws| ws.name.eq_ignore_ascii_case(name.as_str()))
                .ok_or_else(|| {
                    format!(
                        "chart reference '{}' points at missing worksheet '{}'",
                        formula.trim(),
                        name
                    )
                })?,
            None if sheet.worksheets.is_empty() => {
                return Err(format!(
                    "chart reference '{}' has no local worksheet",
                    formula.trim()
                ));
            }
            None => 0,
        };
        let cell_part = cell_part.replace('$', "");
        let mut pieces = cell_part.split(':');
        let first = super::xlsx_cell_scan::parse_reference(pieces.next().unwrap_or("").trim())
            .ok_or_else(|| format!("unparseable chart reference '{}'", formula.trim()))?;
        let second = match pieces.next() {
            Some(text) => super::xlsx_cell_scan::parse_reference(text.trim())
                .ok_or_else(|| format!("unparseable chart reference '{}'", formula.trim()))?,
            None => first,
        };
        if pieces.next().is_some() {
            return Err(format!("unparseable chart reference '{}'", formula.trim()));
        }
        out.push((
            ws_index,
            first.0.min(second.0),
            first.1.min(second.1),
            first.0.max(second.0),
            first.1.max(second.1),
        ));
    }
    Ok(out)
}

fn split_union(range: &str) -> Vec<&str> {
    let bytes = range.as_bytes();
    let mut parts = Vec::new();
    let mut start = 0usize;
    let mut quoted = false;
    let mut index = 0usize;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte == b'\'' {
            if quoted && bytes.get(index + 1) == Some(&b'\'') {
                index += 2;
                continue;
            }
            quoted = !quoted;
        } else if byte == b',' && !quoted {
            parts.push(&range[start..index]);
            start = index + 1;
        }
        index += 1;
    }
    parts.push(&range[start..]);
    parts
}

fn split_sheet(area: &str) -> Option<(Option<String>, &str)> {
    let bytes = area.as_bytes();
    let mut quoted = false;
    let mut index = 0usize;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte == b'\'' {
            if quoted && bytes.get(index + 1) == Some(&b'\'') {
                index += 2;
                continue;
            }
            quoted = !quoted;
        } else if byte == b'!' && !quoted {
            let raw_name = area[..index].trim();
            let name = if raw_name.starts_with('\'') && raw_name.ends_with('\'') && raw_name.len() >= 2 {
                raw_name[1..raw_name.len() - 1].replace("''", "'")
            } else {
                raw_name.to_string()
            };
            return Some((Some(name), &area[index + 1..]));
        }
        index += 1;
    }
    Some((None, area))
}
