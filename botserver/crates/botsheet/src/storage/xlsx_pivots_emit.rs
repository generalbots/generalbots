//! XML builders for emitted pivot parts (#4216).

use crate::types::{PivotAggregation, PivotAxis, PivotTable, Worksheet};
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

pub(super) fn cache_records(
    worksheet: &Worksheet,
    bounds: (u32, u32, u32, u32),
    columns: usize,
) -> Vec<Vec<String>> {
    let (r1, c1, r2, _) = bounds;
    let mut records = Vec::new();
    for row in (r1 + 1)..=r2 {
        let mut record = Vec::with_capacity(columns);
        for offset in 0..columns {
            record.push(
                worksheet
                    .data
                    .get(&format!("{row},{}", c1 + offset as u32))
                    .and_then(|cell| cell.value.clone())
                    .unwrap_or_default(),
            );
        }
        if record.iter().any(|value| !value.trim().is_empty()) {
            records.push(record);
        }
    }
    records
}

fn is_numeric_value(value: &str) -> bool {
    let trimmed = value.trim();
    !trimmed.is_empty() && trimmed.parse::<f64>().is_ok()
}

fn column_is_numeric(records: &[Vec<String>], column: usize) -> bool {
    let mut seen = false;
    for record in records {
        let value = record.get(column).map(String::as_str).unwrap_or("");
        if value.trim().is_empty() {
            continue;
        }
        seen = true;
        if !is_numeric_value(value) {
            return false;
        }
    }
    seen
}

fn shared_strings(records: &[Vec<String>], column: usize) -> Vec<String> {
    let mut shared = Vec::new();
    for record in records {
        let value = record.get(column).cloned().unwrap_or_default();
        if value.trim().is_empty() {
            continue;
        }
        if !shared.iter().any(|existing| existing == &value) {
            shared.push(value);
        }
    }
    shared
}

pub(super) fn pivot_table_xml(
    pivot: &PivotTable,
    table_name: &str,
    cache_id: u32,
    headers: &[String],
) -> String {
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
        if let Some(axis) = axis {
            let _ = write!(xml, r#"<pivotField axis="{axis}" showAll="0"/>"#);
        } else if is_data {
            xml.push_str(r#"<pivotField dataField="1" showAll="0"/>"#);
        } else {
            xml.push_str(r#"<pivotField showAll="0"/>"#);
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
    xml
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
    records: &[Vec<String>],
    range: &str,
    sheet_name: &str,
) -> String {
    let mut xml = String::new();
    let _ = write!(
        xml,
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><pivotCacheDefinition xmlns="{MAIN_NS}" xmlns:r="{REL_NS}" r:id="rId1" refreshedBy="General Bots" refreshedVersion="8" minRefreshableVersion="3" recordCount="{}" createdVersion="8"><cacheSource type="worksheet"><worksheetSource ref="{}" sheet="{}"/></cacheSource><cacheFields count="{}">"#,
        records.len(),
        escape_attr(range),
        escape_attr(sheet_name),
        headers.len()
    );
    for (column, header) in headers.iter().enumerate() {
        if column_is_numeric(records, column) {
            let _ = write!(
                xml,
                r#"<cacheField name="{}" numFmtId="0"><sharedItems containsSemiMixedTypes="0" containsString="0" containsNumber="1" containsInteger="0"/></cacheField>"#,
                escape_attr(header)
            );
        } else {
            let shared = shared_strings(records, column);
            if shared.is_empty() {
                let _ = write!(
                    xml,
                    r#"<cacheField name="{}" numFmtId="0"><sharedItems/></cacheField>"#,
                    escape_attr(header)
                );
            } else {
                let _ = write!(
                    xml,
                    r#"<cacheField name="{}" numFmtId="0"><sharedItems count="{}">"#,
                    escape_attr(header),
                    shared.len()
                );
                for value in shared {
                    let _ = write!(xml, r#"<s v="{}"/>"#, escape_attr(&value));
                }
                xml.push_str("</sharedItems></cacheField>");
            }
        }
    }
    xml.push_str("</cacheFields></pivotCacheDefinition>");
    xml
}

pub(super) fn cache_records_xml(headers: &[String], records: &[Vec<String>]) -> String {
    let mut xml = String::new();
    let _ = write!(
        xml,
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><pivotCacheRecords xmlns="{MAIN_NS}" count="{}">"#,
        records.len()
    );
    for record in records {
        xml.push_str("<r>");
        for column in 0..headers.len() {
            let value = record.get(column).map(String::as_str).unwrap_or("");
            if value.trim().is_empty() {
                xml.push_str("<m/>");
            } else if column_is_numeric(records, column) {
                let _ = write!(xml, r#"<n v="{}"/>"#, escape_attr(value.trim()));
            } else {
                let shared = shared_strings(records, column);
                let index = shared.iter().position(|item| item == value).unwrap_or(0);
                let _ = write!(xml, r#"<x v="{index}"/>"#);
            }
        }
        xml.push_str("</r>");
    }
    xml.push_str("</pivotCacheRecords>");
    xml
}

pub(super) fn escape_attr(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}
