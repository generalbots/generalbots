//! Chart package emission for the regenerated XLSX package (#4214).
//!
//! The regenerated workbook is written by umya-template cells only; charts are
//! injected as native chart/drawing parts after the base package is built so
//! family/grouping, named series, advanced options, cached formula values and
//! anchors all come from the same option-aware writer used by the preserve path.

use crate::types::Spreadsheet;

#[path = "xlsx_chart_write_refs.rs"]
mod refs;

struct SeriesSpec {
    name: Option<String>,
    name_ref: Option<String>,
    categories_ref: Option<String>,
    values_ref: String,
}

/// Injects every modelled chart into a freshly regenerated XLSX package.
pub(super) fn inject_regenerated_charts(
    bytes: &[u8],
    sheet: &Spreadsheet,
) -> Result<Vec<u8>, String> {
    let has_charts = sheet.worksheets.iter().any(|worksheet| {
        worksheet
            .charts
            .as_ref()
            .map(|charts| !charts.is_empty())
            .unwrap_or(false)
    });
    if !has_charts {
        return Ok(bytes.to_vec());
    }
    validate_chart_ranges(sheet);
    let mut entries = super::xlsx_zip_preserve::read_entries(bytes)?;
    if !super::xlsx_chart_patch::patch_chart_entries(&mut entries, sheet, &[])? {
        return Ok(bytes.to_vec());
    }
    super::xlsx_zip_preserve::write_package(bytes, &entries)
}

fn validate_chart_ranges(sheet: &Spreadsheet) {
    for worksheet in &sheet.worksheets {
        let Some(charts) = worksheet.charts.as_ref() else {
            continue;
        };
        for config in charts {
            let specs = refs::series_specs(config, worksheet);
            let scatter_family = matches!(
                config.chart_type.trim().to_ascii_lowercase().as_str(),
                "scatter" | "scatter_chart"
            );
            let resolved = specs.iter().any(|spec| {
                !spec.values_ref.trim().is_empty()
                    && spec.categories_ref.as_deref().map_or(true, |v| !v.trim().is_empty())
                    && spec.name_ref.as_deref().map_or(true, |v| !v.trim().is_empty())
                    && spec.name.as_deref().map_or(true, |v| !v.trim().is_empty())
            });
            if !resolved && !scatter_family {
                log::warn!(
                    "chart {} has an invalid data range '{}'; it is skipped on export",
                    config.id,
                    config.data_range
                );
            }
        }
    }
}

/// Quotes a worksheet name the way a formula reference requires.
fn quoted_sheet_name(name: &str) -> String {
    let mut chars = name.chars();
    let valid_start = matches!(chars.next(), Some(c) if c.is_ascii_alphabetic() || c == '_');
    let valid_rest = chars.all(|c| c.is_ascii_alphanumeric() || c == '_');
    if valid_start && valid_rest {
        return name.to_string();
    }
    format!("'{}'", name.replace('\'', "''"))
}

fn column_name(col: u32) -> String {
    botsheet_core::formulas::refs::col_index_to_name(col).unwrap_or_else(|| "A".to_string())
}

#[cfg(test)]
#[path = "xlsx_chart_write_tests.rs"]
mod tests;
