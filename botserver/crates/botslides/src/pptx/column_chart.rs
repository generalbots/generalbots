//! #4843 — shared column-chart model builder for native save and WASM preview.
//!
//! One dependency-free source compiles for the server and for
//! `wasm32-unknown-unknown` in the slides chart worker. The builder validates
//! one clustered column chart definition, preserves the ordered categories and
//! series, assigns deterministic worksheet cells/formulas and converts the
//! frame bounds to EMU. Unsupported families, mismatched series lengths and
//! over-limit input are refused with the same typed diagnostic on both sides;
//! nothing is truncated or padded.

pub const COLUMN_CHART_PROTOCOL: &str = "gb-column-chart-v1";
pub const COLUMN_CHART_VERSION: u32 = 1;
pub const SHEET_NAME: &str = "Sheet1";
pub const MAX_CATEGORIES: usize = 100;
pub const MAX_SERIES: usize = 8;
pub const MAX_TEXT_CHARS: usize = 200;
pub const MAX_ABS_VALUE: f64 = 1e12;
pub const MAX_ABS_BOUNDS_PX: f64 = 1_000_000.0;
pub const MAX_ABS_ROTATION: f64 = 360.0;
pub const EMU_PER_PX: f64 = 12_700.0;

#[derive(Debug, Clone, PartialEq)]
pub struct ColumnChartSeriesInput {
    pub name: String,
    pub values: Vec<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ColumnChartGeometry {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub rotation: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ColumnChartInput {
    pub chart_type: String,
    pub title: String,
    pub categories: Vec<String>,
    pub series: Vec<ColumnChartSeriesInput>,
    pub geometry: ColumnChartGeometry,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnChartCategory {
    pub index: usize,
    pub label: String,
    pub cell: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ColumnChartSeriesPlan {
    pub index: usize,
    pub name: String,
    pub name_cell: String,
    pub value_formula: String,
    pub value_cells: Vec<String>,
    pub values: Vec<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColumnChartBounds {
    pub x_emu: i64,
    pub y_emu: i64,
    pub width_emu: i64,
    pub height_emu: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ColumnChartPlan {
    pub chart_type: String,
    pub title: String,
    pub sheet_name: String,
    pub category_formula: String,
    pub category_cells: Vec<String>,
    pub categories: Vec<ColumnChartCategory>,
    pub series: Vec<ColumnChartSeriesPlan>,
    pub used_range: String,
    pub geometry: ColumnChartGeometry,
    pub bounds: ColumnChartBounds,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnChartDiagnostic {
    pub code: &'static str,
    pub message: String,
}

impl ColumnChartDiagnostic {
    pub fn code(&self) -> &'static str {
        self.code
    }

    pub fn message(&self) -> &str {
        &self.message
    }
}

fn diagnostic(code: &'static str, message: impl Into<String>) -> ColumnChartDiagnostic {
    ColumnChartDiagnostic {
        code,
        message: message.into(),
    }
}

/// The smallest shape id starting at 2 that is not in `used`, or `None` when
/// the counter would overflow.
pub fn unused_id(used: &[u32]) -> Option<u32> {
    let mut id = 2u32;
    while used.contains(&id) {
        id = id.checked_add(1)?;
    }
    Some(id)
}

fn column_letters(mut index: usize) -> String {
    let mut col = index + 1;
    let mut letters = Vec::new();
    while col > 0 {
        let remainder = (col - 1) % 26;
        letters.push(char::from(b'A' + remainder as u8));
        col = (col - 1) / 26;
    }
    letters.iter().rev().collect()
}

fn normalize_number(value: f64) -> f64 {
    if value == 0.0 {
        0.0
    } else {
        value
    }
}

fn char_count(text: &str) -> usize {
    text.chars().count()
}

fn px_to_emu(value: f64) -> i64 {
    (value * EMU_PER_PX).round() as i64
}

fn checked_text(
    role: &str,
    label: &str,
    text: String,
    empty_code: &'static str,
    long_code: &'static str,
) -> Result<String, ColumnChartDiagnostic> {
    let trimmed = text.trim().to_string();
    if trimmed.is_empty() {
        return Err(diagnostic(
            empty_code,
            format!("{role} {label} is empty"),
        ));
    }
    if char_count(&trimmed) > MAX_TEXT_CHARS {
        return Err(diagnostic(
            long_code,
            format!("{role} {label} exceeds {MAX_TEXT_CHARS} characters"),
        ));
    }
    Ok(trimmed)
}

/// Validates and normalizes one clustered column chart definition. The
/// returned plan is the only model the native chart writer reads.
pub fn build_column_chart(
    input: &ColumnChartInput,
) -> Result<ColumnChartPlan, ColumnChartDiagnostic> {
    let chart_type = input.chart_type.trim().to_ascii_lowercase();
    let chart_type = match chart_type.as_str() {
        "column" | "clustered-column" | "clustered_column" | "column-clustered" => "column",
        other => {
            let shown = if other.is_empty() { "(empty)" } else { other };
            return Err(diagnostic(
                "unsupported-chart-family",
                format!("unsupported chart family: {shown}"),
            ));
        }
    };

    let title = input.title.trim().to_string();
    if char_count(&title) > MAX_TEXT_CHARS {
        return Err(diagnostic(
            "title-too-long",
            format!("chart title exceeds {MAX_TEXT_CHARS} characters"),
        ));
    }

    let geometry = &input.geometry;
    let numbers = [
        geometry.x,
        geometry.y,
        geometry.width,
        geometry.height,
        geometry.rotation,
    ];
    if numbers.iter().any(|value| !value.is_finite()) {
        return Err(diagnostic(
            "invalid-bounds",
            "chart geometry contains a non-finite value",
        ));
    }
    if geometry.width <= 0.0 || geometry.height <= 0.0 {
        return Err(diagnostic(
            "invalid-bounds",
            "chart width and height must be positive",
        ));
    }
    if geometry.x.abs() > MAX_ABS_BOUNDS_PX
        || geometry.y.abs() > MAX_ABS_BOUNDS_PX
        || geometry.width > MAX_ABS_BOUNDS_PX
        || geometry.height > MAX_ABS_BOUNDS_PX
    {
        return Err(diagnostic(
            "invalid-bounds",
            format!("chart geometry exceeds the {} px limit", MAX_ABS_BOUNDS_PX as i64),
        ));
    }
    if geometry.rotation.abs() > MAX_ABS_ROTATION {
        return Err(diagnostic(
            "invalid-bounds",
            format!("chart rotation exceeds the {} degree limit", MAX_ABS_ROTATION as i64),
        ));
    }
    let normalized_geometry = ColumnChartGeometry {
        x: normalize_number(geometry.x),
        y: normalize_number(geometry.y),
        width: normalize_number(geometry.width),
        height: normalize_number(geometry.height),
        rotation: normalize_number(geometry.rotation),
    };
    let bounds = ColumnChartBounds {
        x_emu: px_to_emu(normalized_geometry.x),
        y_emu: px_to_emu(normalized_geometry.y),
        width_emu: px_to_emu(normalized_geometry.width),
        height_emu: px_to_emu(normalized_geometry.height),
    };

    if input.categories.is_empty() {
        return Err(diagnostic(
            "empty-categories",
            "chart needs at least one category",
        ));
    }
    if input.categories.len() > MAX_CATEGORIES {
        return Err(diagnostic(
            "too-many-categories",
            format!(
                "chart has {} categories (limit {MAX_CATEGORIES})",
                input.categories.len()
            ),
        ));
    }
    let mut categories = Vec::with_capacity(input.categories.len());
    let mut category_cells = Vec::with_capacity(input.categories.len());
    for (index, raw) in input.categories.iter().enumerate() {
        let label = checked_text(
            "category",
            &(index + 1).to_string(),
            raw.clone(),
            "empty-category",
            "category-too-long",
        )?;
        let cell = format!("A{}", index + 2);
        category_cells.push(cell.clone());
        categories.push(ColumnChartCategory {
            index,
            label,
            cell,
        });
    }
    let last_row = input.categories.len() + 1;
    let category_formula = format!("{SHEET_NAME}!$A$2:$A${last_row}");

    if input.series.is_empty() {
        return Err(diagnostic(
            "empty-series",
            "chart needs at least one series",
        ));
    }
    if input.series.len() > MAX_SERIES {
        return Err(diagnostic(
            "too-many-series",
            format!("chart has {} series (limit {MAX_SERIES})", input.series.len()),
        ));
    }
    let mut series = Vec::with_capacity(input.series.len());
    for (index, raw) in input.series.iter().enumerate() {
        let trimmed = raw.name.trim();
        let name = if trimmed.is_empty() {
            format!("Series {}", index + 1)
        } else {
            trimmed.to_string()
        };
        if char_count(&name) > MAX_TEXT_CHARS {
            return Err(diagnostic(
                "series-name-too-long",
                format!(
                    "series {} name exceeds {MAX_TEXT_CHARS} characters",
                    index + 1
                ),
            ));
        }
        if raw.values.len() != input.categories.len() {
            return Err(diagnostic(
                "mismatched-series-length",
                format!(
                    "series '{name}' has {} values for {} categories",
                    raw.values.len(),
                    input.categories.len()
                ),
            ));
        }
        let mut values = Vec::with_capacity(raw.values.len());
        for (point, value) in raw.values.iter().enumerate() {
            if !value.is_finite() {
                return Err(diagnostic(
                    "non-finite-value",
                    format!("series '{name}' value {} is not finite", point + 1),
                ));
            }
            if value.abs() > MAX_ABS_VALUE {
                return Err(diagnostic(
                    "value-out-of-range",
                    format!(
                        "series '{name}' value {} exceeds {} in magnitude",
                        point + 1,
                        MAX_ABS_VALUE as i64
                    ),
                ));
            }
            values.push(normalize_number(*value));
        }
        let column = column_letters(index + 1);
        let name_cell = format!("{column}1");
        let mut value_cells = Vec::with_capacity(values.len());
        for row in 2..=(input.categories.len() + 1) {
            value_cells.push(format!("{column}{row}"));
        }
        let value_formula = format!("{SHEET_NAME}!${column}$2:${column}${last_row}");
        series.push(ColumnChartSeriesPlan {
            index,
            name,
            name_cell,
            value_formula,
            value_cells,
            values,
        });
    }

    let last_column = column_letters(input.series.len());
    let used_range = format!("A1:{last_column}{last_row}");
    Ok(ColumnChartPlan {
        chart_type: chart_type.to_string(),
        title,
        sheet_name: SHEET_NAME.to_string(),
        category_formula,
        category_cells,
        categories,
        series,
        used_range,
        geometry: normalized_geometry,
        bounds,
    })
}

#[cfg(test)]
#[path = "column_chart_tests.rs"]
mod tests;
