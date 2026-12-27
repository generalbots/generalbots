//! Compact, dependency-free text codec for the shared chart binding planner.
//! The native server and the browser Web Worker exchange the same bounded
//! request/response lines, so parity tests compare identical bytes.

use std::collections::BTreeMap;

use super::chart_binding::{
    plan_chart_binding_updates, ChartBindingChart, ChartBindingOutcome, ChartBindingPlan,
    ChartBindingRefusal, ChartBindingRefusalKind, ChartBindingSeries, ChartBindingWorkbook,
    ChartCacheEdit, ChartCellEdit, ChartVerifiedNoop,
};

const HEADER: &str = "gb-chart-binding-v1";

fn escape_field(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '%' => out.push_str("%25"),
            '\t' => out.push_str("%09"),
            '\n' => out.push_str("%0A"),
            '\r' => out.push_str("%0D"),
            _ => out.push(ch),
        }
    }
    out
}

fn unescape_field(value: &str) -> Result<String, String> {
    let mut bytes: Vec<u8> = Vec::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(ch) = chars.next() {
        if ch != '%' {
            let mut buffer = [0u8; 4];
            bytes.extend_from_slice(ch.encode_utf8(&mut buffer).as_bytes());
            continue;
        }
        let missing = || "invalid escape".to_string();
        let high = u8::try_from(chars.next().ok_or_else(|| "truncated escape".to_string())?)
            .map_err(|_| missing())?;
        let low = u8::try_from(chars.next().ok_or_else(|| "truncated escape".to_string())?)
            .map_err(|_| missing())?;
        let pair = [high, low];
        let text = std::str::from_utf8(&pair).map_err(|_| missing())?;
        let byte = u8::from_str_radix(text, 16).map_err(|_| missing())?;
        bytes.push(byte);
    }
    String::from_utf8(bytes).map_err(|_| "invalid escaped text".to_string())
}

fn hex_f64(value: f64) -> String {
    format!("{:016x}", value.to_bits())
}

fn parse_hex_f64(value: &str) -> Result<f64, String> {
    let bits = u64::from_str_radix(value, 16).map_err(|_| "invalid number encoding".to_string())?;
    Ok(f64::from_bits(bits))
}

fn hex_list(values: &[f64]) -> String {
    values.iter().map(|value| hex_f64(*value)).collect::<Vec<_>>().join(",")
}

fn parse_hex_list(value: &str) -> Result<Vec<f64>, String> {
    if value.is_empty() {
        return Ok(Vec::new());
    }
    value.split(',').map(parse_hex_f64).collect()
}

fn id_list(values: &[usize]) -> String {
    values
        .iter()
        .map(usize::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

fn parse_id_list(value: &str) -> Result<Vec<usize>, String> {
    if value.is_empty() {
        return Ok(Vec::new());
    }
    value
        .split(',')
        .map(|item| item.parse::<usize>().map_err(|_| "invalid point id".to_string()))
        .collect()
}

/// Encodes a planner request as bounded `gb-chart-binding-v1` text.
pub fn encode_chart_binding_request(
    charts: &[ChartBindingChart],
    workbooks: &BTreeMap<String, ChartBindingWorkbook>,
) -> String {
    let mut out = String::new();
    out.push_str(HEADER);
    out.push('\n');
    for chart in charts {
        out.push_str(&format!(
            "C\t{}\t{}\t{}\n",
            escape_field(&chart.chart_id),
            chart.series.len(),
            escape_field(chart.workbook_part.as_deref().unwrap_or(""))
        ));
        for series in &chart.series {
            out.push_str(&format!(
                "S\t{}\t{}\t{}\t{}\t{}\n",
                series.series_index,
                id_list(&series.point_ids),
                hex_list(&series.cached_values),
                hex_list(&series.desired_values),
                escape_field(series.formula.as_deref().unwrap_or(""))
            ));
        }
    }
    for (part, workbook) in workbooks {
        out.push_str(&format!(
            "W\t{}\t{}\n",
            escape_field(part),
            workbook.sheets.len()
        ));
        for (sheet, cells) in &workbook.sheets {
            out.push_str(&format!(
                "H\t{}\t{}\n",
                escape_field(sheet),
                cells.len()
            ));
            for (cell, value) in cells {
                let encoded = value.map(hex_f64).unwrap_or_default();
                out.push_str(&format!("B\t{}\t{}\n", escape_field(cell), encoded));
            }
        }
    }
    out
}

/// Decodes a request produced by [`encode_chart_binding_request`].
pub fn decode_chart_binding_request(
    text: &str,
) -> Result<(Vec<ChartBindingChart>, BTreeMap<String, ChartBindingWorkbook>), String> {
    let mut lines = text.lines();
    if lines.next() != Some(HEADER) {
        return Err("unsupported chart binding protocol".to_string());
    }
    let mut charts: Vec<ChartBindingChart> = Vec::new();
    let mut workbooks: BTreeMap<String, ChartBindingWorkbook> = BTreeMap::new();
    let mut current_workbook: Option<String> = None;
    let mut current_sheet: Option<String> = None;
    for line in lines {
        if line.is_empty() {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        match fields.first().copied() {
            Some("C") => {
                if fields.len() != 4 {
                    return Err("malformed chart row".to_string());
                }
                charts.push(ChartBindingChart {
                    chart_id: unescape_field(fields[1])?,
                    workbook_part: (!fields[3].is_empty()).then(|| unescape_field(fields[3]))
                        .transpose()?,
                    series: Vec::new(),
                });
            }
            Some("S") => {
                if fields.len() != 6 {
                    return Err("malformed series row".to_string());
                }
                let Some(chart) = charts.last_mut() else {
                    return Err("series row before chart row".to_string());
                };
                let formula = unescape_field(fields[5])?;
                chart.series.push(ChartBindingSeries {
                    series_index: fields[1]
                        .parse::<usize>()
                        .map_err(|_| "invalid series index".to_string())?,
                    point_ids: parse_id_list(fields[2])?,
                    cached_values: parse_hex_list(fields[3])?,
                    desired_values: parse_hex_list(fields[4])?,
                    formula: (!formula.is_empty()).then_some(formula),
                });
            }
            Some("W") => {
                if fields.len() != 3 {
                    return Err("malformed workbook row".to_string());
                }
                let part = unescape_field(fields[1])?;
                workbooks.insert(part.clone(), ChartBindingWorkbook::default());
                current_workbook = Some(part);
                current_sheet = None;
            }
            Some("H") => {
                if fields.len() != 3 {
                    return Err("malformed sheet row".to_string());
                }
                let part = current_workbook
                    .as_deref()
                    .ok_or_else(|| "sheet row before workbook row".to_string())?;
                let workbook = workbooks
                    .get_mut(part)
                    .ok_or_else(|| "workbook row is missing".to_string())?;
                let sheet = unescape_field(fields[1])?;
                workbook.sheets.insert(sheet.clone(), BTreeMap::new());
                current_sheet = Some(sheet);
            }
            Some("B") => {
                if fields.len() != 3 {
                    return Err("malformed cell row".to_string());
                }
                let part = current_workbook
                    .as_deref()
                    .ok_or_else(|| "cell row before workbook row".to_string())?;
                let workbook = workbooks
                    .get_mut(part)
                    .ok_or_else(|| "workbook row is missing".to_string())?;
                let sheet = current_sheet
                    .as_deref()
                    .ok_or_else(|| "cell row before sheet row".to_string())?;
                let cells = workbook
                    .sheets
                    .get_mut(sheet)
                    .ok_or_else(|| "sheet row is missing".to_string())?;
                let value = if fields[2].is_empty() {
                    None
                } else {
                    Some(parse_hex_f64(fields[2])?)
                };
                cells.insert(unescape_field(fields[1])?, value);
            }
            _ => return Err("unknown chart binding row".to_string()),
        }
    }
    Ok((charts, workbooks))
}

fn encode_cache_edit(edit: &ChartCacheEdit, out: &mut String) {
    out.push_str(&format!(
        "C\t{}\t{}\t{}\t{}\t{}\n",
        escape_field(&edit.chart_id),
        edit.series_index,
        edit.point_id,
        hex_f64(edit.cached_value),
        hex_f64(edit.desired_value)
    ));
}

fn encode_cell_edit(edit: &ChartCellEdit, out: &mut String) {
    out.push_str(&format!(
        "E\t{}\t{}\t{}\t{}\t{}\n",
        escape_field(&edit.workbook_part),
        escape_field(&edit.sheet),
        escape_field(&edit.cell),
        hex_f64(edit.expected_value),
        hex_f64(edit.desired_value)
    ));
}

fn encode_noop(noop: &ChartVerifiedNoop, out: &mut String) {
    out.push_str(&format!(
        "N\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
        escape_field(&noop.chart_id),
        noop.series_index,
        noop.point_id,
        escape_field(&noop.workbook_part),
        escape_field(&noop.sheet),
        escape_field(&noop.cell),
        hex_f64(noop.value)
    ));
}

fn encode_plan(plan: &ChartBindingPlan) -> String {
    let mut out = String::from("staged\n");
    for edit in &plan.cache_edits {
        encode_cache_edit(edit, &mut out);
    }
    for edit in &plan.cell_edits {
        encode_cell_edit(edit, &mut out);
    }
    for noop in &plan.verified_noops {
        encode_noop(noop, &mut out);
    }
    out
}

fn encode_refusal(refusal: &ChartBindingRefusal) -> String {
    format!(
        "unsupported\t{}\t{}\t{}\t{}\t{}\n",
        refusal.kind.code(),
        escape_field(&refusal.chart_id),
        refusal
            .series_index
            .map(|value| value.to_string())
            .unwrap_or_default(),
        refusal
            .point_id
            .map(|value| value.to_string())
            .unwrap_or_default(),
        escape_field(&refusal.detail)
    )
}

/// Encodes an outcome in a deterministic response format shared with the
/// browser worker and parity tests.
pub fn encode_chart_binding_outcome(outcome: &ChartBindingOutcome) -> String {
    match outcome {
        ChartBindingOutcome::Unchanged => "unchanged\n".to_string(),
        ChartBindingOutcome::Staged(plan) => encode_plan(plan),
        ChartBindingOutcome::Unsupported(refusal) => encode_refusal(refusal),
    }
}

/// Runs the shared planner on encoded request text and returns encoded outcome.
pub fn plan_chart_binding_updates_text(input: &str) -> String {
    match decode_chart_binding_request(input) {
        Ok((charts, workbooks)) => {
            encode_chart_binding_outcome(&plan_chart_binding_updates(&charts, &workbooks))
        }
        Err(detail) => encode_refusal(&ChartBindingRefusal {
            chart_id: String::new(),
            series_index: None,
            point_id: None,
            kind: ChartBindingRefusalKind::UnsupportedBinding,
            detail,
        }),
    }
}

#[cfg(test)]
#[path = "chart_binding_codec_tests.rs"]
mod tests;
