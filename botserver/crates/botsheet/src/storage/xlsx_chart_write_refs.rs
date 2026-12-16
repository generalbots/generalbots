//! Chart series reference resolution split from `xlsx_write_charts` so both
//! files stay inside the project size ceiling.

use crate::storage::chart_read::resolve_chart_data;
use crate::types::{ChartConfig, Worksheet};

use super::{column_name, quoted_sheet_name, SeriesSpec};

/// Prefers the imported definition's own series references (preserving another
/// sheet, unions and name bindings), then derives canonical references from the
/// table range for UI-created charts.
pub(super) fn series_specs(config: &ChartConfig, worksheet: &Worksheet) -> Vec<SeriesSpec> {
    if let Some(definition) = config.definition.as_ref() {
        let specs: Vec<SeriesSpec> = definition
            .series
            .iter()
            .enumerate()
            .filter_map(|(index, series)| {
                let values_ref = series
                    .values_ref
                    .clone()
                    .filter(|value| !value.trim().is_empty())?;
                let fallback_name = config
                    .datasets
                    .get(index)
                    .map(|dataset| dataset.label.clone())
                    .filter(|label| !label.trim().is_empty());
                Some(SeriesSpec {
                    name: series.name.clone().or(fallback_name),
                    name_ref: series
                        .name_ref
                        .clone()
                        .filter(|value| !value.trim().is_empty()),
                    categories_ref: series
                        .categories_ref
                        .clone()
                        .filter(|value| !value.trim().is_empty())
                        .or_else(|| {
                            let label = config.label_range.trim();
                            if label.is_empty() {
                                None
                            } else {
                                Some(canonical_reference(worksheet, label))
                            }
                        }),
                    values_ref,
                })
            })
            .collect();
        if !specs.is_empty() {
            return specs;
        }
    }

    let label_range = {
        let trimmed = config.label_range.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed)
        }
    };
    let resolved = resolve_chart_data(
        &config.data_range,
        label_range,
        0,
        std::slice::from_ref(worksheet),
    );
    let specs: Vec<SeriesSpec> = resolved
        .series
        .into_iter()
        .enumerate()
        .filter_map(|(index, series)| {
            let values_ref = series.values_ref?;
            let fallback_name = config
                .datasets
                .get(index)
                .map(|dataset| dataset.label.clone())
                .filter(|label| !label.trim().is_empty());
            Some(SeriesSpec {
                name: series.name.or(fallback_name),
                name_ref: series.name_ref,
                categories_ref: series.categories_ref,
                values_ref,
            })
        })
        .collect();
    if !specs.is_empty() {
        return specs;
    }

    specs_from_shape(config, worksheet)
}

/// Recovers series references for a UI-created chart whose range names another
/// worksheet or a union the single-worksheet resolver cannot inspect. The
/// dataset labels and the range geometry still give enough information to emit
/// canonical absolute references instead of dropping the chart on export.
fn specs_from_shape(config: &ChartConfig, worksheet: &Worksheet) -> Vec<SeriesSpec> {
    let raw = config.data_range.trim();
    if raw.is_empty() {
        return Vec::new();
    }
    let areas = split_areas(raw);
    if areas.is_empty() {
        return Vec::new();
    }
    let categories_fallback = {
        let trimmed = config.label_range.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(canonical_reference(worksheet, trimmed))
        }
    };
    if areas.len() > 1 {
        return areas
            .iter()
            .enumerate()
            .filter_map(|(index, area)| {
                let (sheet, r0, c0, r1, c1) = parse_area(area)?;
                let sheet_name = sheet.unwrap_or_else(|| worksheet.name.clone());
                let fallback_name = config
                    .datasets
                    .get(index)
                    .map(|dataset| dataset.label.clone())
                    .filter(|label| !label.trim().is_empty());
                Some(SeriesSpec {
                    name: fallback_name,
                    name_ref: None,
                    categories_ref: categories_fallback.clone(),
                    values_ref: format_area_ref(&sheet_name, r0, c0, r1, c1),
                })
            })
            .collect();
    }

    let Some((sheet, r0, c0, r1, c1)) = parse_area(&areas[0]) else {
        return Vec::new();
    };
    let sheet_name = sheet.unwrap_or_else(|| worksheet.name.clone());
    let width = c1 - c0 + 1;
    let series_count = if config.datasets.is_empty() {
        width as usize
    } else {
        config.datasets.len()
    };
    if series_count == 0 {
        return Vec::new();
    }
    let has_label_col = width == series_count as u32 + 1;
    let first_data_col = if has_label_col { c0 + 1 } else { c0 };
    let label_bounds = {
        let trimmed = config.label_range.trim();
        if trimmed.is_empty() {
            None
        } else {
            parse_area(trimmed)
        }
    };
    let label_on_sheet = label_bounds.as_ref().filter(|entry| {
        let label_name = entry.0.as_deref().unwrap_or(&worksheet.name);
        label_name.eq_ignore_ascii_case(&sheet_name)
    });
    let data_len = config
        .datasets
        .iter()
        .map(|dataset| dataset.data.len())
        .max()
        .unwrap_or(0);
    let header = if let Some(entry) = label_on_sheet {
        let label_start_row = entry.1;
        label_start_row > r0 && label_start_row <= r1
    } else if data_len > 0 {
        (r1 - r0 + 1) > data_len as u32
    } else {
        false
    };
    let mut data_start = if header { r0 + 1 } else { r0 };
    if data_start > r1 {
        data_start = r0;
    }
    let categories_ref = if has_label_col {
        Some(format_area_ref(&sheet_name, data_start, c0, r1, c0))
    } else {
        categories_fallback
    };
    (0..series_count)
        .filter_map(|index| {
            let col = first_data_col + index as u32;
            if col > c1 {
                return None;
            }
            let fallback_name = config
                .datasets
                .get(index)
                .map(|dataset| dataset.label.clone())
                .filter(|label| !label.trim().is_empty());
            Some(SeriesSpec {
                name: fallback_name,
                name_ref: header.then(|| format_area_ref(&sheet_name, r0, col, r0, col)),
                categories_ref: categories_ref.clone(),
                values_ref: format_area_ref(&sheet_name, data_start, col, r1, col),
            })
        })
        .collect()
}

fn canonical_reference(worksheet: &Worksheet, range: &str) -> String {
    let areas = split_areas(range);
    if areas.is_empty() {
        return range.trim().to_string();
    }
    let mut out = Vec::new();
    for area in areas {
        let Some((sheet, r0, c0, r1, c1)) = parse_area(area) else {
            return range.trim().to_string();
        };
        let sheet_name = sheet.unwrap_or_else(|| worksheet.name.clone());
        out.push(format_area_ref(&sheet_name, r0, c0, r1, c1));
    }
    out.join(",")
}

fn split_areas(range: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0usize;
    let mut in_quotes = false;
    let bytes = range.as_bytes();
    let mut index = 0usize;
    while index < bytes.len() {
        let ch = bytes[index] as char;
        if ch == '\'' {
            if in_quotes && index + 1 < bytes.len() && bytes[index + 1] == b'\'' {
                index += 2;
                continue;
            }
            in_quotes = !in_quotes;
        } else if ch == ',' && !in_quotes {
            out.push(range[start..index].trim());
            start = index + 1;
        }
        index += 1;
    }
    out.push(range[start..].trim());
    out.into_iter().filter(|area| !area.is_empty()).collect()
}

fn split_sheet_prefix(area: &str) -> Option<(Option<String>, &str)> {
    let trimmed = area.trim();
    if trimmed.starts_with('\'') {
        let body = &trimmed[1..];
        let chars: Vec<char> = body.chars().collect();
        let mut name = String::new();
        let mut index = 0usize;
        let mut closed = None;
        while index < chars.len() {
            if chars[index] == '\'' {
                if index + 1 < chars.len() && chars[index + 1] == '\'' {
                    name.push('\'');
                    index += 2;
                    continue;
                }
                closed = Some(index);
                break;
            }
            name.push(chars[index]);
            index += 1;
        }
        let close = closed?;
        let rest: String = chars[close + 1..].iter().collect();
        let rest = rest.trim_start();
        let cell_part = rest.strip_prefix('!')?;
        return Some((Some(name), cell_part));
    }
    match trimmed.split_once('!') {
        Some((name, cell)) => Some((Some(name.trim().to_string()), cell)),
        None => Some((None, trimmed)),
    }
}

fn parse_area(range: &str) -> Option<(Option<String>, u32, u32, u32, u32)> {
    let (sheet, cell_part) = split_sheet_prefix(range)?;
    let ((r0, c0), (r1, c1)) =
        botsheet_core::formulas::refs::parse_range_or_single(cell_part.trim())?;
    Some((
        sheet,
        r0.min(r1),
        c0.min(c1),
        r0.max(r1),
        c0.max(c1),
    ))
}

fn format_area_ref(sheet: &str, r0: u32, c0: u32, r1: u32, c1: u32) -> String {
    let start = format!("${}${}", column_name(c0), r0 + 1);
    let end = format!("${}${}", column_name(c1), r1 + 1);
    let body = if r0 == r1 && c0 == c1 {
        start
    } else {
        format!("{start}:{end}")
    };
    format!("{}!{body}", quoted_sheet_name(sheet))
}
