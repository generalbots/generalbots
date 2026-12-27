//! Minimal chart part XML for create/patch on the preserve path (#4214).

use super::xlsx_formula::rename_formula_sheet_refs;
use crate::storage::chart_read::{resolve_chart_data, split_sheet_prefix};
use crate::types::{ChartConfig, Worksheet};

const C_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/chart";
const A_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const R_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

pub(super) fn chart_type_tag(chart_type: &str) -> &'static str {
    match chart_type.trim().to_ascii_lowercase().as_str() {
        "line" | "line_chart" => "lineChart",
        "area" | "area_chart" => "areaChart",
        "scatter" | "scatter_chart" => "scatterChart",
        "radar" | "radar_chart" => "radarChart",
        "pie" | "pie_chart" => "pieChart",
        "donut" | "doughnut" | "donut_chart" | "doughnut_chart" => "doughnutChart",
        _ => "barChart",
    }
}

fn escape_xml(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

struct SeriesXml {
    name: Option<String>,
    name_ref: Option<String>,
    categories_ref: Option<String>,
    values_ref: String,
}
fn range_bounds(reference: &str) -> Option<((u32, u32), (u32, u32))> {
    let ((r0, c0), (r1, c1)) =
        botsheet_core::formulas::refs::parse_range_or_single(reference.trim())?;
    Some((
        (r0.min(r1), c0.min(c1)),
        (r0.max(r1), c0.max(c1)),
    ))
}

fn series_ref_matches(configured: &str, values_ref: &str, name_ref: Option<&str>) -> bool {
    let configured = configured.trim();
    let values_ref = values_ref.trim();
    if configured.is_empty() || values_ref.is_empty() {
        return true;
    }
    let Some((cfg_sheet, cfg_cells)) = split_sheet_prefix(configured) else {
        return configured.eq_ignore_ascii_case(values_ref);
    };
    let Some((val_sheet, val_cells)) = split_sheet_prefix(values_ref) else {
        return false;
    };
    if let (Some(a), Some(b)) = (cfg_sheet.as_deref(), val_sheet.as_deref()) {
        if !a.eq_ignore_ascii_case(b) {
            return false;
        }
    }
    let clean = |value: &str| -> String {
        value
            .chars()
            .filter(|ch| !ch.is_whitespace() && *ch != '$')
            .collect::<String>()
            .to_ascii_uppercase()
    };
    if clean(cfg_cells) == clean(val_cells) {
        return true;
    }
    let Some(((cr0, cc0), (cr1, cc1))) = range_bounds(cfg_cells) else {
        return false;
    };
    let Some(((vr0, vc0), (vr1, vc1))) = range_bounds(val_cells) else {
        return false;
    };
    if cc0 != vc0 || cc1 != vc1 || cr1 != vr1 || cr0 + 1 != vr0 {
        return false;
    }
    match name_ref.and_then(range_bounds) {
        Some(((nr0, nc0), (nr1, nc1))) => nr0 == cr0 && nr1 == cr1 && nc0 == cc0 && nc1 == cc1,
        None => true,
    }
}

/// Persisted picker label for a matching series range (including legacy
/// unqualified/header-inclusive ranges), used when exporting or patching charts.
pub(crate) fn series_config_label(
    chart: &ChartConfig,
    index: usize,
    values_ref: &str,
    name_ref: Option<&str>,
) -> Option<String> {
    let items = chart.options.extra.get("seriesConfig")?.as_array()?;
    let item = items.get(index)?;
    if let Some(configured) = item.get("values").and_then(|value| value.as_str()) {
        if !configured.trim().is_empty()
            && !series_ref_matches(configured, values_ref, name_ref)
        {
            return None;
        }
    }
    item.get("label")
        .and_then(|value| value.as_str())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn series_for(
    chart: &ChartConfig,
    worksheets: &[Worksheet],
    sheet_index: usize,
    renames: &[(String, String)],
) -> Vec<SeriesXml> {
    if let Some(definition) = chart.definition.as_ref() {
        let specs: Vec<SeriesXml> = definition
            .series
            .iter()
            .enumerate()
            .filter_map(|(index, series)| {
                let values_ref = series
                    .values_ref
                    .as_deref()
                    .map(|value| rename_formula_sheet_refs(value, renames))
                    .filter(|value| !value.trim().is_empty())?;
                let fallback_name = chart
                    .datasets
                    .get(index)
                    .map(|dataset| dataset.label.clone())
                    .filter(|label| !label.trim().is_empty());
                let configured =
                    series_config_label(chart, index, &values_ref, series.name_ref.as_deref());
                let literal = configured.is_some()
                    && configured.as_deref() != series.name.as_deref();
                Some(SeriesXml {
                    name: configured.or_else(|| series.name.clone()).or(fallback_name),
                    name_ref: if literal {
                        None
                    } else {
                        series
                            .name_ref
                            .as_deref()
                            .map(|value| rename_formula_sheet_refs(value, renames))
                    },
                    categories_ref: series
                        .categories_ref
                        .as_deref()
                        .map(|value| rename_formula_sheet_refs(value, renames)),
                    values_ref,
                })
            })
            .collect();
        if !specs.is_empty() {
            return specs;
        }
    }
    let data_range = rename_formula_sheet_refs(&chart.data_range, renames);
    let label_range_text = rename_formula_sheet_refs(&chart.label_range, renames);
    let label_range = {
        let trimmed = label_range_text.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed)
        }
    };
    let resolved = resolve_chart_data(&data_range, label_range, sheet_index, worksheets);
    resolved
        .series
        .into_iter()
        .enumerate()
        .filter_map(|(index, series)| {
            let values_ref = series.values_ref?;
            let fallback_name = chart
                .datasets
                .get(index)
                .map(|dataset| dataset.label.clone())
                .filter(|label| !label.trim().is_empty());
            let configured =
                series_config_label(chart, index, &values_ref, series.name_ref.as_deref());
            let literal =
                configured.is_some() && configured.as_deref() != series.name.as_deref();
            Some(SeriesXml {
                name: configured.or(series.name).or(fallback_name),
                name_ref: if literal {
                    None
                } else {
                    series
                        .name_ref
                        .map(|value| rename_formula_sheet_refs(&value, renames))
                },
                categories_ref: series
                    .categories_ref
                    .map(|value| rename_formula_sheet_refs(&value, renames)),
                values_ref: rename_formula_sheet_refs(&values_ref, renames),
            })
        })
        .collect()
}
fn series_xml(series: &[SeriesXml], scatter: bool) -> String {
    let mut out = String::new();
    for (index, item) in series.iter().enumerate() {
        out.push_str("<c:ser>");
        out.push_str(&format!(r#"<c:idx val="{index}"/><c:order val="{index}"/>"#));
        if let Some(name_ref) = item.name_ref.as_deref().filter(|value| !value.trim().is_empty()) {
            out.push_str(&format!(
                r#"<c:tx><c:strRef><c:f>{}</c:f></c:strRef></c:tx>"#,
                escape_xml(name_ref.trim())
            ));
        } else if let Some(name) = item.name.as_deref().filter(|value| !value.trim().is_empty()) {
            out.push_str(&format!(
                r#"<c:tx><c:v>{}</c:v></c:tx>"#,
                escape_xml(name.trim())
            ));
        }
        let categories = item
            .categories_ref
            .as_deref()
            .filter(|value| !value.trim().is_empty());
        if scatter {
            let x_ref = categories.unwrap_or(item.values_ref.trim());
            out.push_str(&format!(
                r#"<c:xVal><c:numRef><c:f>{}</c:f></c:numRef></c:xVal><c:yVal><c:numRef><c:f>{}</c:f></c:numRef></c:yVal>"#,
                escape_xml(x_ref.trim()),
                escape_xml(item.values_ref.trim())
            ));
        } else {
            if let Some(reference) = categories {
                out.push_str(&format!(
                    r#"<c:cat><c:strRef><c:f>{}</c:f></c:strRef></c:cat>"#,
                    escape_xml(reference.trim())
                ));
            }
            out.push_str(&format!(
                r#"<c:val><c:numRef><c:f>{}</c:f></c:numRef></c:val>"#,
                escape_xml(item.values_ref.trim())
            ));
        }
        out.push_str("</c:ser>");
    }
    out
}

fn title_xml(title: &str) -> String {
    let trimmed = title.trim();
    if trimmed.is_empty() {
        return "<c:autoTitleDeleted val=\"1\"/>".to_string();
    }
    format!(
        "<c:title><c:tx><c:rich><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr lang=\"en-US\"/><a:t>{}</a:t></a:r></a:p></c:rich></c:tx><c:overlay val=\"0\"/></c:title><c:autoTitleDeleted val=\"0\"/>",
        escape_xml(trimmed)
    )
}

fn axes_xml() -> &'static str {
    r#"<c:catAx><c:axId val="1"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="b"/><c:majorTickMark val="out"/><c:minorTickMark val="none"/><c:tickLblPos val="nextTo"/><c:crossAx val="2"/><c:crosses val="autoZero"/><c:auto val="1"/><c:lblAlgn val="ctr"/><c:lblOffset val="100"/></c:catAx><c:valAx><c:axId val="2"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="l"/><c:majorGridlines/><c:majorTickMark val="out"/><c:minorTickMark val="none"/><c:tickLblPos val="nextTo"/><c:crossAx val="1"/><c:crosses val="autoZero"/><c:crossBetween val="between"/></c:valAx>"#
}

fn extract_hole_size(original: Option<&str>) -> String {
    original
        .and_then(|xml| {
            let start = xml.find("<c:holeSize")?;
            let end = xml[start..].find("/>").map(|offset| start + offset + 2)?;
            Some(xml[start..end].to_string())
        })
        .unwrap_or_else(|| r#"<c:holeSize val="50"/>"#.to_string())
}

pub(super) fn chart_xml(
    chart: &ChartConfig,
    worksheets: &[Worksheet],
    sheet_index: usize,
    original: Option<&str>,
    renames: &[(String, String)],
) -> String {
    let series = series_for(chart, worksheets, sheet_index, renames);
    let tag = chart_type_tag(&chart.chart_type);
    let series_body = series_xml(&series, tag == "scatterChart");
    let plot = match tag {
        "doughnutChart" => format!(
            r#"<c:doughnutChart><c:varyColors val="0"/>{series_body}{hole}</c:doughnutChart>"#,
            hole = extract_hole_size(original)
        ),
        "pieChart" => format!(
            r#"<c:pieChart><c:varyColors val="0"/>{series_body}</c:pieChart>"#
        ),
        "lineChart" => format!(
            r#"<c:lineChart><c:grouping val="standard"/><c:varyColors val="0"/>{series_body}<c:marker val="1"/><c:axId val="1"/><c:axId val="2"/></c:lineChart>"#
        ),
        "areaChart" => format!(
            r#"<c:areaChart><c:grouping val="standard"/><c:varyColors val="0"/>{series_body}<c:axId val="1"/><c:axId val="2"/></c:areaChart>"#
        ),
        "scatterChart" => format!(
            r#"<c:scatterChart><c:scatterStyle val="lineMarker"/><c:varyColors val="0"/>{series_body}<c:axId val="1"/><c:axId val="2"/></c:scatterChart>"#
        ),
        "radarChart" => format!(
            r#"<c:radarChart><c:radarStyle val="marker"/><c:varyColors val="0"/>{series_body}<c:axId val="1"/><c:axId val="2"/></c:radarChart>"#
        ),
        _ => format!(
            r#"<c:barChart><c:barDir val="col"/><c:grouping val="clustered"/><c:varyColors val="0"/>{series_body}<c:axId val="1"/><c:axId val="2"/></c:barChart>"#
        ),
    };
    let axes = if matches!(tag, "pieChart" | "doughnutChart") {
        ""
    } else {
        axes_xml()
    };
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><c:chartSpace xmlns:c="{C_NS}" xmlns:a="{A_NS}" xmlns:r="{R_NS}"><c:roundedCorners val="0"/><c:chart>{title}<c:plotArea><c:layout/>{plot}{axes}</c:plotArea><c:legend><c:legendPos val="r"/><c:overlay val="0"/></c:legend><c:plotVisOnly val="1"/><c:dispBlanksAs val="gap"/></c:chart></c:chartSpace>"#,
        title = title_xml(&chart.title)
    )
}

fn extract_title(xml: &str) -> Option<String> {
    let start = xml.find("<c:title")?;
    let end = xml[start..].find("</c:title>")? + start;
    let block = &xml[start..end];
    let text_start = block.find("<a:t")?;
    let after_open = block[text_start..].find('>')? + text_start + 1;
    let text_end = block[after_open..].find("</a:t>")? + after_open;
    Some(block[after_open..text_end].trim().to_string())
}

pub(super) fn title_only_patch(xml: &str, title: &str) -> Option<String> {
    let desired = title.trim();
    let current = extract_title(xml);
    if current.as_deref() == Some(desired) {
        return None;
    }
    if let Some(start) = xml.find("<c:title") {
        if let Some(relative_end) = xml[start..].find("</c:title>") {
            let block_end = start + relative_end + "</c:title>".len();
            let block = &xml[start..block_end];
            if let Some(text_start) = block.find("<a:t") {
                if let Some(greater) = block[text_start..].find('>') {
                    if let Some(text_end_rel) = block[text_start + greater..].find("</a:t>") {
                        let absolute_start = start + text_start + greater + 1;
                        let absolute_end =
                            start + text_start + greater + text_end_rel;
                        let mut out = String::with_capacity(xml.len() + desired.len());
                        out.push_str(&xml[..absolute_start]);
                        out.push_str(&escape_xml(desired));
                        out.push_str(&xml[absolute_end..]);
                        return Some(out);
                    }
                }
            }
        }
    }
    if desired.is_empty() {
        return None;
    }
    let chart_open_end = xml.find("<c:chart>")? + "<c:chart>".len();
    let insertion = title_xml(desired);
    let mut out = String::with_capacity(xml.len() + insertion.len());
    out.push_str(&xml[..chart_open_end]);
    out.push_str(&insertion);
    out.push_str(&xml[chart_open_end..]);
    Some(out)
}

pub(super) fn matches_model(
    xml: &str,
    chart: &ChartConfig,
    worksheets: &[Worksheet],
    sheet_index: usize,
    renames: &[(String, String)],
) -> bool {
    // Prefer the imported OOXML element (doughnutChart vs pieChart, etc.).
    // chart.chart_type is the UI family and maps doughnutChart to "pie", so
    // comparing with chart_type_tag() regenerated untouched doughnut charts
    // as pie charts and dropped their hole/slice styles.
    let tag = chart
        .definition
        .as_ref()
        .map(|definition| definition.raw_type.trim())
        .filter(|raw| !raw.is_empty())
        .unwrap_or_else(|| chart_type_tag(&chart.chart_type));
    let has_type = xml.contains(&format!("<c:{tag}")) || xml.contains(&format!("<{tag}"));
    if !has_type {
        return false;
    }
    let series = series_for(chart, worksheets, sheet_index, renames);
    let definition_count = chart
        .definition
        .as_ref()
        .map(|definition| definition.series.len())
        .filter(|count| *count > 0);
    let expected_count = definition_count.unwrap_or(series.len());
    let count = xml.matches("<c:ser").count().max(xml.matches("<ser").count());
    if count != expected_count {
        return false;
    }
    let mut cursor = 0usize;
    for item in &series {
        if !item.values_ref.trim().is_empty() {
            let Some(found) = find_reference(xml, &item.values_ref, cursor) else {
                return false;
            };
            cursor = found + 1;
        }
        if let Some(reference) = item.categories_ref.as_deref() {
            if !(xml.contains(reference) || xml.contains(&escape_xml(reference))) {
                return false;
            }
        }
        if let Some(reference) = item.name_ref.as_deref() {
            if !(xml.contains(reference) || xml.contains(&escape_xml(reference))) {
                return false;
            }
        } else if let Some(name) = item
            .name
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            let escaped = escape_xml(name);
            if !(xml.contains(name) || xml.contains(&escaped)) {
                return false;
            }
        }
    }
    true
}

fn find_reference(xml: &str, reference: &str, from: usize) -> Option<usize> {
    if from > xml.len() {
        return None;
    }
    let tail = &xml[from..];
    let raw = tail.find(reference).map(|position| from + position);
    let escaped_reference = escape_xml(reference);
    let escaped = if escaped_reference != reference {
        tail.find(&escaped_reference).map(|position| from + position)
    } else {
        None
    };
    match (raw, escaped) {
        (Some(first), Some(second)) => Some(first.min(second)),
        (Some(first), None) => Some(first),
        (None, Some(second)) => Some(second),
        (None, None) => None,
    }
}
