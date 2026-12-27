//! XML builders for emitted pivot parts (#4216, #4838).

use crate::types::{PivotAggregation, PivotAxis, PivotTable, Worksheet};
use botsheet_core::types::pivot_cache::{
    plan_pivot_items, PivotCacheFieldPlan, PivotCachePlan, PivotCacheValue,
};
use std::fmt::Write as _;

const MAIN_NS: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const REL_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

pub(super) fn parse_a1_range(range: &str) -> Option<(u32, u32, u32, u32)> {
    let cell_part = range.rsplit('!').next().unwrap_or(range);
    let cleaned = cell_part.replace('$', "");
    let (first, last) = cleaned.split_once(':').unwrap_or((&cleaned, &cleaned));
    let (r1, c1) = parse_cell(first.trim())?;
    let (r2, c2) = parse_cell(last.trim()).unwrap_or((r1, c1));
    Some((r1.min(r2), c1.min(c2), r1.max(r2), c1.max(c2)))
}

fn parse_cell(reference: &str) -> Option<(u32, u32)> {
    let letters: String = reference
        .chars()
        .take_while(|ch| ch.is_ascii_alphabetic())
        .collect();
    let digits: String = reference
        .chars()
        .skip_while(|ch| !ch.is_ascii_digit())
        .take_while(|ch| ch.is_ascii_digit())
        .collect();
    if letters.is_empty() || digits.is_empty() {
        return None;
    }
    let mut column = 0u32;
    for ch in letters.to_ascii_uppercase().chars() {
        column = column * 26 + (ch as u32 - 64);
    }
    let row: u32 = digits.parse::<u32>().ok()?.checked_sub(1)?;
    Some((row, column.saturating_sub(1)))
}

pub(super) fn header_names(worksheet: &Worksheet, bounds: (u32, u32, u32, u32)) -> Vec<String> {
    let (r1, c1, _, c2) = bounds;
    (c1..=c2)
        .map(|column| {
            worksheet
                .data
                .get(&format!("{r1},{column}"))
                .and_then(|cell| cell.value.clone())
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty())
                .unwrap_or_else(|| {
                    format!(
                        "Column {}",
                        botsheet_core::formulas::refs::col_index_to_name(column)
                            .unwrap_or_else(|| "A".to_string())
                    )
                })
        })
        .collect()
}

/// Carries typed cells into the deterministic per-field item planner once.
pub(super) fn cache_plan(
    worksheet: &Worksheet,
    bounds: (u32, u32, u32, u32),
    columns: usize,
) -> Result<PivotCachePlan, String> {
    let (r1, c1, r2, _) = bounds;
    let mut rows = Vec::new();
    for row in (r1 + 1)..=r2 {
        let mut values = Vec::with_capacity(columns);
        for offset in 0..columns {
            let cell = worksheet
                .data
                .get(&format!("{row},{}", c1 + offset as u32));
            values.push(PivotCacheValue::from_cell(
                cell.and_then(|cell| cell.typed.as_ref()),
                cell.and_then(|cell| cell.value.as_deref()),
            ));
        }
        rows.push(values);
    }
    plan_pivot_items(columns, &rows).map_err(|error| format!("pivot cache plan: {error}"))
}

fn flag(value: bool) -> &'static str {
    if value {
        "1"
    } else {
        "0"
    }
}

fn pivot_number(number: f64) -> Result<String, String> {
    if !number.is_finite() {
        return Err("pivot cache number is not finite".to_string());
    }
    if number == 0.0 {
        Ok("0".to_string())
    } else {
        Ok(format!("{number}"))
    }
}

fn shared_items_xml(field: &PivotCacheFieldPlan) -> Result<String, String> {
    let semi_mixed = field.contains_string
        && (field.contains_number
            || field.contains_boolean
            || field.contains_error
            || field.contains_blank);
    let attributes = format!(
        r#"count="{}" containsSemiMixedTypes="{}" containsString="{}" containsNumber="{}" containsInteger="{}" containsBoolean="{}" containsError="{}" containsBlank="{}" containsMixedTypes="{}""#,
        field.shared_items.len(),
        flag(semi_mixed),
        flag(field.contains_string),
        flag(field.contains_number),
        flag(field.contains_integer),
        flag(field.contains_boolean),
        flag(field.contains_error),
        flag(field.contains_blank),
        flag(field.contains_mixed_types),
    );
    if field.shared_items.is_empty() {
        return Ok(format!("<sharedItems {attributes}/>"));
    }
    let mut xml = format!("<sharedItems {attributes}>");
    for item in &field.shared_items {
        match item {
            PivotCacheValue::Blank => {
                return Err("pivot cache shared item is blank".to_string());
            }
            PivotCacheValue::Text(text) => {
                let _ = write!(xml, r#"<s v="{}"/>"#, escape_attr(text));
            }
            PivotCacheValue::Number(number) => {
                let _ = write!(xml, r#"<n v="{}"/>"#, pivot_number(*number)?);
            }
            PivotCacheValue::Bool(value) => {
                let _ = write!(xml, r#"<b v="{}"/>"#, if *value { 1 } else { 0 });
            }
            PivotCacheValue::Error(error) => {
                let _ = write!(xml, r#"<e v="{}"/>"#, escape_attr(error));
            }
        }
    }
    xml.push_str("</sharedItems>");
    Ok(xml)
}

pub(super) fn pivot_table_xml(
    pivot: &PivotTable,
    table_name: &str,
    cache_id: u32,
    headers: &[String],
    plan: &PivotCachePlan,
) -> Result<String, String> {
    plan.validate()
        .map_err(|error| format!("pivot cache plan: {error}"))?;
    if headers.len() != plan.columns {
        return Err(format!(
            "pivot cache headers: expected {} columns, got {}",
            plan.columns,
            headers.len()
        ));
    }
    for field in &pivot.fields {
        if field.index as usize >= plan.columns {
            return Err(format!(
                "pivot field index {} is unresolved (cache has {} fields)",
                field.index, plan.columns
            ));
        }
    }
    let width = headers.len().max(
        pivot
            .fields
            .iter()
            .map(|field| field.index as usize + 1)
            .max()
            .unwrap_or(1),
    );
    let mut row_fields = Vec::new();
    let mut col_fields = Vec::new();
    let mut page_fields = Vec::new();
    let mut data_fields = Vec::new();
    for field in &pivot.fields {
        match field.axis {
            PivotAxis::Row => row_fields.push(field.index),
            PivotAxis::Column => col_fields.push(field.index),
            PivotAxis::Page => page_fields.push(field.index),
            PivotAxis::Data => data_fields.push((
                field.index,
                field.name.clone(),
                field.aggregation.unwrap_or(PivotAggregation::Sum),
            )),
        }
    }
    let mut xml = String::new();
    let _ = write!(
        xml,
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><pivotTableDefinition xmlns="{MAIN_NS}" name="{}" cacheId="{cache_id}" dataCaption="Values" updatedVersion="8" minRefreshableVersion="3" useAutoFormatting="1" itemPrintTitles="1" createdVersion="8"><location ref="{}" firstHeaderRow="0" firstDataRow="1" firstDataCol="1"/><pivotFields count="{width}">"#,
        escape_attr(if table_name.trim().is_empty() {
            "PivotTable"
        } else {
            table_name
        }),
        escape_attr(pivot.location.as_deref().unwrap_or("A1"))
    );
    for index in 0..width {
        let axis = if row_fields.iter().any(|field| *field as usize == index) {
            Some("axisRow")
        } else if col_fields.iter().any(|field| *field as usize == index) {
            Some("axisCol")
        } else if page_fields.iter().any(|field| *field as usize == index) {
            Some("axisPage")
        } else {
            None
        };
        let is_data = data_fields
            .iter()
            .any(|(field, _, _)| *field as usize == index);
        if is_data {
            xml.push_str(r#"<pivotField dataField="1" showAll="0"/>"#);
            continue;
        }
        let axis_attr = axis
            .map(|axis| format!(r#" axis="{axis}""#))
            .unwrap_or_default();
        let items = plan
            .fields
            .get(index)
            .map(|field| field.shared_items.len())
            .unwrap_or(0);
        if items == 0 {
            let _ = write!(xml, r#"<pivotField{axis_attr} showAll="0"/>"#);
        } else {
            let _ = write!(
                xml,
                r#"<pivotField{axis_attr} showAll="0"><items count="{items}">"#
            );
            for item in 0..items {
                let _ = write!(xml, r#"<item x="{item}"/>"#);
            }
            xml.push_str("</items></pivotField>");
        }
    }
    xml.push_str("</pivotFields>");
    if !row_fields.is_empty() {
        let _ = write!(xml, r#"<rowFields count="{}">"#, row_fields.len());
        for index in &row_fields {
            let _ = write!(xml, r#"<field x="{index}"/>"#);
        }
        xml.push_str("</rowFields>");
    }
    if !col_fields.is_empty() {
        let _ = write!(xml, r#"<colFields count="{}">"#, col_fields.len());
        for index in &col_fields {
            let _ = write!(xml, r#"<field x="{index}"/>"#);
        }
        xml.push_str("</colFields>");
    }
    if !page_fields.is_empty() {
        let _ = write!(xml, r#"<pageFields count="{}">"#, page_fields.len());
        for index in &page_fields {
            let _ = write!(xml, r#"<pageField fld="{index}" hier="-1"/>"#);
        }
        xml.push_str("</pageFields>");
    }
    if !data_fields.is_empty() {
        let _ = write!(xml, r#"<dataFields count="{}">"#, data_fields.len());
        for (index, name, aggregation) in &data_fields {
            let caption = name
                .clone()
                .unwrap_or_else(|| format!("{} of source", subtotal_token(*aggregation)));
            let _ = write!(
                xml,
                r#"<dataField name="{}" fld="{index}" baseField="0" baseItem="0" subtotal="{}"/>"#,
                escape_attr(&caption),
                subtotal_token(*aggregation)
            );
        }
        xml.push_str("</dataFields>");
    }
    xml.push_str(r#"<pivotTableStyleInfo name="PivotStyleLight16" showRowHeaders="1" showColHeaders="1" showRowStripes="0" showColStripes="0" showLastColumn="1"/></pivotTableDefinition>"#);
    Ok(xml)
}

fn subtotal_token(aggregation: PivotAggregation) -> &'static str {
    match aggregation {
        PivotAggregation::Sum => "sum",
        PivotAggregation::Count => "count",
        PivotAggregation::Average => "average",
        PivotAggregation::Maximum => "max",
        PivotAggregation::Minimum => "min",
        PivotAggregation::CountNumbers => "countNums",
        _ => "sum",
    }
}

pub(super) fn cache_definition_xml(
    headers: &[String],
    plan: &PivotCachePlan,
    range: &str,
    sheet_name: &str,
) -> Result<String, String> {
    plan.validate()
        .map_err(|error| format!("pivot cache plan: {error}"))?;
    if headers.len() != plan.columns {
        return Err(format!(
            "pivot cache headers: expected {} columns, got {}",
            plan.columns,
            headers.len()
        ));
    }
    let mut xml = String::new();
    let _ = write!(
        xml,
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><pivotCacheDefinition xmlns="{MAIN_NS}" xmlns:r="{REL_NS}" r:id="rId1" refreshedBy="General Bots" refreshedVersion="8" minRefreshableVersion="3" recordCount="{}" createdVersion="8"><cacheSource type="worksheet"><worksheetSource ref="{}" sheet="{}"/></cacheSource><cacheFields count="{}">"#,
        plan.records.len(),
        escape_attr(range),
        escape_attr(sheet_name),
        headers.len()
    );
    for (column, header) in headers.iter().enumerate() {
        let field = plan
            .fields
            .get(column)
            .ok_or_else(|| format!("pivot cache column {column} is unresolved"))?;
        let shared = shared_items_xml(field)?;
        let _ = write!(
            xml,
            r#"<cacheField name="{}" numFmtId="0">{shared}</cacheField>"#,
            escape_attr(header)
        );
    }
    xml.push_str("</cacheFields></pivotCacheDefinition>");
    Ok(xml)
}

pub(super) fn cache_records_xml(
    headers: &[String],
    plan: &PivotCachePlan,
) -> Result<String, String> {
    plan.validate()
        .map_err(|error| format!("pivot cache plan: {error}"))?;
    if headers.len() != plan.columns {
        return Err(format!(
            "pivot cache headers: expected {} columns, got {}",
            plan.columns,
            headers.len()
        ));
    }
    let mut xml = String::new();
    let _ = write!(
        xml,
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><pivotCacheRecords xmlns="{MAIN_NS}" count="{}">"#,
        plan.records.len()
    );
    for (record_index, record) in plan.records.iter().enumerate() {
        if record.cells.len() != plan.columns {
            return Err(format!(
                "pivot cache record {record_index} has {} cells; expected {}",
                record.cells.len(),
                plan.columns
            ));
        }
        xml.push_str("<r>");
        for (column, cell) in record.cells.iter().enumerate() {
            match cell {
                None => xml.push_str("<m/>"),
                Some(index) => {
                    if plan.resolve(column, *index).is_none() {
                        return Err(format!(
                            "pivot cache record {record_index} column {column} references unresolved shared item {index}"
                        ));
                    }
                    let _ = write!(xml, r#"<x v="{index}"/>"#);
                }
            }
        }
        xml.push_str("</r>");
    }
    xml.push_str("</pivotCacheRecords>");
    Ok(xml)
}

pub(super) fn escape_attr(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}
