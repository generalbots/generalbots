//! Model-side sheet rename propagation (E4, #4251).
//!
//! The package pass in [`super::xlsx_rename`] rewrites the saved `.xlsx`, but
//! the live session model must follow the rename too: a later cell edit
//! recalculates formulas and refreshes chart series from these strings. Keep
//! every local reference in the model pointing at the new tab name so an edit
//! after rename still drives the intended series.

use crate::types::{Spreadsheet, Worksheet};

use super::xlsx_formula::rename_formula_sheet_refs;

/// Renames worksheet `index` and rewrites every local model reference to it.
pub(crate) fn rename_worksheet_model(sheet: &mut Spreadsheet, index: usize, new_name: &str) {
    let Some(old_name) = sheet.worksheets.get(index).map(|ws| ws.name.clone()) else {
        return;
    };
    if old_name == new_name || old_name.is_empty() || new_name.is_empty() {
        return;
    }
    let renames = [(old_name, new_name.to_string())];
    for worksheet in &mut sheet.worksheets {
        rewrite_worksheet_references(worksheet, &renames);
    }
    sheet.worksheets[index].name = new_name.to_string();
    botsheet_core::chart_data::refresh_chart_data(&mut sheet.worksheets);
}

fn rewrite_worksheet_references(worksheet: &mut Worksheet, renames: &[(String, String)]) {
    for cell in worksheet.data.values_mut() {
        rewrite_opt(&mut cell.formula, renames);
    }
    if let Some(array_formulas) = worksheet.array_formulas.as_mut() {
        for array in array_formulas {
            array.formula = rename_formula_sheet_refs(&array.formula, renames);
        }
    }
    if let Some(validations) = worksheet.validations.as_mut() {
        for rule in validations.values_mut() {
            rewrite_opt(&mut rule.value1, renames);
            rewrite_opt(&mut rule.value2, renames);
            rewrite_opt(&mut rule.list_source, renames);
            rewrite_opt(&mut rule.list_expression, renames);
        }
    }
    if let Some(rules) = worksheet.conditional_formats.as_mut() {
        for rule in rules {
            rule.condition = rename_formula_sheet_refs(&rule.condition, renames);
        }
    }
    if let Some(links) = worksheet.hyperlinks.as_mut() {
        for link in links.values_mut() {
            if link.is_internal {
                link.url = rename_formula_sheet_refs(&link.url, renames);
            }
        }
    }
    if let Some(areas) = worksheet.print_areas.as_mut() {
        for area in areas {
            *area = rename_formula_sheet_refs(area, renames);
        }
    }
    if let Some(charts) = worksheet.charts.as_mut() {
        for chart in charts {
            chart.data_range = rename_formula_sheet_refs(&chart.data_range, renames);
            chart.label_range = rename_formula_sheet_refs(&chart.label_range, renames);
            if let Some(definition) = chart.definition.as_mut() {
                for series in &mut definition.series {
                    rewrite_opt(&mut series.name_ref, renames);
                    rewrite_opt(&mut series.categories_ref, renames);
                    rewrite_opt(&mut series.values_ref, renames);
                }
            }
        }
    }
    if let Some(pivots) = worksheet.pivots.as_mut() {
        for pivot in pivots {
            if let Some(source) = pivot.source.sheet.as_mut() {
                rename_plain_name(source, renames);
            }
            if let Some(name) = pivot.worksheet_name.as_mut() {
                rename_plain_name(name, renames);
            }
        }
    }
}

fn rewrite_opt(slot: &mut Option<String>, renames: &[(String, String)]) {
    let Some(current) = slot.clone() else {
        return;
    };
    let updated = rename_formula_sheet_refs(&current, renames);
    if updated != current {
        *slot = Some(updated);
    }
}

fn rename_plain_name(value: &mut String, renames: &[(String, String)]) {
    let Some(new_name) = renames
        .iter()
        .find(|(old, _)| old.eq_ignore_ascii_case(value))
        .map(|(_, new)| new.clone())
    else {
        return;
    };
    if new_name != *value {
        *value = new_name;
    }
}
