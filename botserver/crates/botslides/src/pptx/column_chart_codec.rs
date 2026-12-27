//! Bounded, dependency-free text protocol for the shared column chart builder.
//! Native tests and the browser worker exchange the same `gb-column-chart-v1`
//! lines so parity compares identical bytes.

use super::column_chart::{
    build_column_chart, ColumnChartDiagnostic, ColumnChartGeometry, ColumnChartInput,
    ColumnChartPlan, ColumnChartSeriesInput, COLUMN_CHART_PROTOCOL,
};

const HEADER: &str = COLUMN_CHART_PROTOCOL;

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
        let high = u8::try_from(chars.next().ok_or_else(missing)?).map_err(|_| missing())?;
        let low = u8::try_from(chars.next().ok_or_else(missing)?).map_err(|_| missing())?;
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
    if value.len() != 16 || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("invalid number encoding".to_string());
    }
    let bits =
        u64::from_str_radix(value, 16).map_err(|_| "invalid number encoding".to_string())?;
    Ok(f64::from_bits(bits))
}

fn hex_list(values: &[f64]) -> String {
    values
        .iter()
        .map(|value| hex_f64(*value))
        .collect::<Vec<_>>()
        .join(",")
}

fn parse_hex_list(value: &str) -> Result<Vec<f64>, String> {
    if value.is_empty() {
        return Ok(Vec::new());
    }
    value.split(',').map(parse_hex_f64).collect()
}

/// Encodes one builder request as bounded `gb-column-chart-v1` text.
pub fn encode_column_chart_request(input: &ColumnChartInput) -> String {
    let mut out = String::new();
    out.push_str(HEADER);
    out.push('\n');
    out.push_str(&format!("T\t{}\n", escape_field(&input.chart_type)));
    out.push_str(&format!("N\t{}\n", escape_field(&input.title)));
    out.push_str(&format!(
        "G\t{}\t{}\t{}\t{}\t{}\n",
        hex_f64(input.geometry.x),
        hex_f64(input.geometry.y),
        hex_f64(input.geometry.width),
        hex_f64(input.geometry.height),
        hex_f64(input.geometry.rotation),
    ));
    for category in &input.categories {
        out.push_str(&format!("C\t{}\n", escape_field(category)));
    }
    for series in &input.series {
        out.push_str(&format!(
            "S\t{}\t{}\n",
            escape_field(&series.name),
            hex_list(&series.values)
        ));
    }
    out
}

/// Decodes a request produced by [`encode_column_chart_request`].
pub fn decode_column_chart_request(text: &str) -> Result<ColumnChartInput, String> {
    let mut lines = text.lines();
    if lines.next() != Some(HEADER) {
        return Err("unsupported column chart protocol".to_string());
    }
    let mut chart_type: Option<String> = None;
    let mut title: Option<String> = None;
    let mut geometry: Option<ColumnChartGeometry> = None;
    let mut categories: Vec<String> = Vec::new();
    let mut series: Vec<ColumnChartSeriesInput> = Vec::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        match fields.first().copied() {
            Some("T") => {
                if fields.len() != 2 || chart_type.is_some() {
                    return Err("malformed chart type row".to_string());
                }
                chart_type = Some(unescape_field(fields[1])?);
            }
            Some("N") => {
                if fields.len() != 2 || title.is_some() {
                    return Err("malformed chart title row".to_string());
                }
                title = Some(unescape_field(fields[1])?);
            }
            Some("G") => {
                if fields.len() != 6 || geometry.is_some() {
                    return Err("malformed chart bounds row".to_string());
                }
                geometry = Some(ColumnChartGeometry {
                    x: parse_hex_f64(fields[1])?,
                    y: parse_hex_f64(fields[2])?,
                    width: parse_hex_f64(fields[3])?,
                    height: parse_hex_f64(fields[4])?,
                    rotation: parse_hex_f64(fields[5])?,
                });
            }
            Some("C") => {
                if fields.len() != 2 {
                    return Err("malformed category row".to_string());
                }
                categories.push(unescape_field(fields[1])?);
            }
            Some("S") => {
                if fields.len() != 3 {
                    return Err("malformed series row".to_string());
                }
                series.push(ColumnChartSeriesInput {
                    name: unescape_field(fields[1])?,
                    values: parse_hex_list(fields[2])?,
                });
            }
            _ => return Err("unknown column chart row".to_string()),
        }
    }
    Ok(ColumnChartInput {
        chart_type: chart_type.unwrap_or_default(),
        title: title.unwrap_or_default(),
        categories,
        series,
        geometry: geometry.unwrap_or(ColumnChartGeometry {
            x: 0.0,
            y: 0.0,
            width: 0.0,
            height: 0.0,
            rotation: 0.0,
        }),
    })
}

fn encode_plan(plan: &ColumnChartPlan) -> String {
    let mut out = String::from("ok\n");
    out.push_str(&format!("T\t{}\n", escape_field(&plan.chart_type)));
    out.push_str(&format!("N\t{}\n", escape_field(&plan.title)));
    out.push_str(&format!(
        "G\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
        hex_f64(plan.geometry.x),
        hex_f64(plan.geometry.y),
        hex_f64(plan.geometry.width),
        hex_f64(plan.geometry.height),
        hex_f64(plan.geometry.rotation),
        plan.bounds.x_emu,
        plan.bounds.y_emu,
        plan.bounds.width_emu,
        plan.bounds.height_emu,
    ));
    out.push_str(&format!(
        "A\t{}\n",
        escape_field(&plan.category_formula)
    ));
    out.push_str(&format!(
        "R\t{}\t{}\n",
        escape_field(&plan.sheet_name),
        escape_field(&plan.used_range)
    ));
    for category in &plan.categories {
        out.push_str(&format!(
            "C\t{}\t{}\t{}\n",
            category.index,
            escape_field(&category.label),
            escape_field(&category.cell)
        ));
    }
    for series in &plan.series {
        out.push_str(&format!(
            "S\t{}\t{}\t{}\t{}\t{}\t{}\n",
            series.index,
            escape_field(&series.name),
            escape_field(&series.name_cell),
            escape_field(&series.value_formula),
            escape_field(&series.value_cells.join(",")),
            hex_list(&series.values)
        ));
    }
    out
}

fn encode_diagnostic(diagnostic: &ColumnChartDiagnostic) -> String {
    format!(
        "refused\t{}\t{}\n",
        diagnostic.code,
        escape_field(&diagnostic.message)
    )
}

/// Encodes one builder outcome in a deterministic response format shared with
/// the browser worker and parity tests.
pub fn encode_column_chart_outcome(
    outcome: &Result<ColumnChartPlan, ColumnChartDiagnostic>,
) -> String {
    match outcome {
        Ok(plan) => encode_plan(plan),
        Err(diagnostic) => encode_diagnostic(diagnostic),
    }
}

/// Runs the shared builder on encoded request text and returns encoded output.
pub fn build_column_chart_text(input: &str) -> String {
    match decode_column_chart_request(input) {
        Ok(request) => encode_column_chart_outcome(&build_column_chart(&request)),
        Err(message) => encode_diagnostic(&ColumnChartDiagnostic {
            code: "malformed-encoding",
            message,
        }),
    }
}

#[cfg(test)]
#[path = "column_chart_codec_tests.rs"]
mod tests;
