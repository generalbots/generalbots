//! Native OOXML pivot-table emission (#4216).
//!
//! The model stores pivot definitions beside the worksheet; this module emits
//! the definition, cache definition, cache records, relationships and content
//! types Excel expects so a reopened XLSX keeps an editable native pivot.

use super::xlsx_pivots_emit::{
    cache_definition_xml, cache_plan, cache_records_xml, escape_attr, header_names,
    parse_a1_range, pivot_table_xml,
};
use crate::types::{PivotTable, Spreadsheet};
use std::collections::HashMap;

const PKG_REL_NS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const PIVOT_TABLE_REL: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/pivotTable";
const PIVOT_CACHE_REL: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/pivotCacheDefinition";
const PIVOT_RECORDS_REL: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/pivotCacheRecords";
const PIVOT_TABLE_CT: &str =
    "application/vnd.openxmlformats-officedocument.spreadsheetml.pivotTable+xml";
const PIVOT_CACHE_CT: &str =
    "application/vnd.openxmlformats-officedocument.spreadsheetml.pivotCacheDefinition+xml";
const PIVOT_RECORDS_CT: &str =
    "application/vnd.openxmlformats-officedocument.spreadsheetml.pivotCacheRecords+xml";

pub fn inject_into_bytes(bytes: &[u8], sheet: &Spreadsheet) -> Result<Vec<u8>, String> {
    let mut entries = botcore::office_zip::read_entries(bytes)?;
    if !patch_entries(&mut entries, sheet, true)? {
        return Ok(bytes.to_vec());
    }
    botcore::office_zip::write_package(bytes, &entries)
}

/// Adds/updates native pivot parts in the package entry list. Returns whether
/// any entry changed. `force` rebuilds every modelled pivot (regenerate path);
/// the preserve path only touches pivots whose `parts` are empty.
pub fn patch_entries(
    entries: &mut Vec<(String, Vec<u8>)>,
    sheet: &Spreadsheet,
    force: bool,
) -> Result<bool, String> {
    let mut targets: Vec<(usize, PivotTable)> = Vec::new();
    for (index, worksheet) in sheet.worksheets.iter().enumerate() {
        let Some(pivots) = worksheet.pivots.as_ref() else {
            continue;
        };
        for pivot in pivots {
            if force || pivot.parts.is_empty() {
                targets.push((index, pivot.clone()));
            }
        }
    }
    if targets.is_empty() {
        return Ok(false);
    }
    let workbook_xml = entry_text(entries, "xl/workbook.xml")
        .ok_or_else(|| "pivot emission requires xl/workbook.xml".to_string())?;
    let workbook_rels = entry_text(entries, "xl/_rels/workbook.xml.rels").unwrap_or_else(|| {
        format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="{PKG_REL_NS}"></Relationships>"#
        )
    });
    let sheet_parts = sheet_part_map(&workbook_xml, &workbook_rels);
    let mut max_table = max_numbered_part(entries, "xl/pivotTables/pivotTable", ".xml");
    let mut max_cache = max_numbered_part(entries, "xl/pivotCache/pivotCacheDefinition", ".xml");
    let mut max_cache_id = max_cache_id(&workbook_xml);
    let mut rel_id = max_rel_id(&workbook_rels);
    let mut workbook_xml = workbook_xml;
    let mut workbook_rels = workbook_rels;
    let mut content_types = entry_text(entries, "[Content_Types].xml").unwrap_or_else(|| {
        format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"></Types>"#
        )
    });
    let mut workbook_cache_entries = String::new();
    let mut workbook_cache_rels = String::new();

    for (sheet_index, pivot) in targets {
        let sheet_name = sheet
            .worksheets
            .get(sheet_index)
            .map(|worksheet| worksheet.name.clone())
            .unwrap_or_else(|| pivot.worksheet_name.clone().unwrap_or_default());
        let sheet_part = sheet_parts
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(&sheet_name))
            .map(|(_, part)| part.clone())
            .unwrap_or_else(|| format!("xl/worksheets/sheet{}.xml", sheet_index + 1));
        if !entries.iter().any(|(name, _)| name == &sheet_part) {
            entries.push((
                sheet_part.clone(),
                format!(
                    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData/></worksheet>"#
                )
                .into_bytes(),
            ));
        }
        max_table += 1;
        max_cache += 1;
        max_cache_id += 1;
        rel_id += 1;
        let table_part = format!("xl/pivotTables/pivotTable{max_table}.xml");
        let cache_part = format!("xl/pivotCache/pivotCacheDefinition{max_cache}.xml");
        let records_part = format!("xl/pivotCache/pivotCacheRecords{max_cache}.xml");
        let cache_rels_part =
            format!("xl/pivotCache/_rels/pivotCacheDefinition{max_cache}.xml.rels");
        let Some(fallback_worksheet) = sheet.worksheets.first() else {
            continue;
        };
        let source_worksheet = sheet
            .worksheets
            .iter()
            .find(|worksheet| {
                pivot.source.sheet.as_deref().map(|name| {
                    worksheet.name.eq_ignore_ascii_case(name)
                }) == Some(true)
            })
            .or_else(|| sheet.worksheets.get(sheet_index))
            .unwrap_or(fallback_worksheet);
        let range = pivot
            .source
            .range
            .clone()
            .unwrap_or_else(|| "A1:B2".to_string());
        let bounds = parse_a1_range(&range).unwrap_or((0, 0, 1, 1));
        let headers = header_names(source_worksheet, bounds);
        let plan = cache_plan(source_worksheet, bounds, headers.len())?;
        let table_xml = pivot_table_xml(&pivot, &pivot.name, max_cache_id, &headers, &plan)?;
        let cache_xml =
            cache_definition_xml(&headers, &plan, &range, &source_worksheet.name)?;
        let records_xml = cache_records_xml(&headers, &plan)?;

        let sheet_rels_path = format!(
            "xl/worksheets/_rels/{}.rels",
            sheet_part.rsplit('/').next().unwrap_or("sheet1.xml")
        );
        let sheet_rels_xml = entry_text(entries, &sheet_rels_path).unwrap_or_else(|| {
            format!(
                r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="{PKG_REL_NS}"></Relationships>"#
            )
        });
        let sheet_rel_id = max_rel_id(&sheet_rels_xml) + 1;
        let updated_sheet_rels = append_xml_child(
            &sheet_rels_xml,
            "</Relationships>",
            &format!(
                r#"<Relationship Id="rId{sheet_rel_id}" Type="{PIVOT_TABLE_REL}" Target="../pivotTables/pivotTable{max_table}.xml"/>"#
            ),
        );
        upsert_entry(entries, &sheet_rels_path, updated_sheet_rels.into_bytes());
        upsert_entry(entries, &table_part, table_xml.into_bytes());
        upsert_entry(entries, &cache_part, cache_xml.into_bytes());
        upsert_entry(entries, &records_part, records_xml.into_bytes());
        upsert_entry(
            entries,
            &cache_rels_part,
            format!(
                r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="{PKG_REL_NS}"><Relationship Id="rId1" Type="{PIVOT_RECORDS_REL}" Target="pivotCacheRecords{max_cache}.xml"/></Relationships>"#
            )
            .into_bytes(),
        );
        workbook_cache_entries.push_str(&format!(
            r#"<pivotCache cacheId="{max_cache_id}" r:id="rId{rel_id}"/>"#
        ));
        workbook_cache_rels.push_str(&format!(
            r#"<Relationship Id="rId{rel_id}" Type="{PIVOT_CACHE_REL}" Target="pivotCache/pivotCacheDefinition{max_cache}.xml"/>"#
        ));
        append_override(
            &mut content_types,
            &format!("/{table_part}"),
            PIVOT_TABLE_CT,
        );
        append_override(
            &mut content_types,
            &format!("/{cache_part}"),
            PIVOT_CACHE_CT,
        );
        append_override(
            &mut content_types,
            &format!("/{records_part}"),
            PIVOT_RECORDS_CT,
        );
    }

    workbook_xml = add_pivot_caches(&workbook_xml, &workbook_cache_entries);
    workbook_rels = append_xml_child(&workbook_rels, "</Relationships>", &workbook_cache_rels);
    upsert_entry(entries, "xl/workbook.xml", workbook_xml.into_bytes());
    upsert_entry(
        entries,
        "xl/_rels/workbook.xml.rels",
        workbook_rels.into_bytes(),
    );
    upsert_entry(entries, "[Content_Types].xml", content_types.into_bytes());
    Ok(true)
}

fn entry_text(entries: &[(String, Vec<u8>)], name: &str) -> Option<String> {
    entries
        .iter()
        .find(|(entry, _)| entry == name)
        .map(|(_, data)| String::from_utf8_lossy(data).into_owned())
}

fn upsert_entry(entries: &mut Vec<(String, Vec<u8>)>, name: &str, bytes: Vec<u8>) {
    if let Some(entry) = entries.iter_mut().find(|(entry, _)| entry == name) {
        entry.1 = bytes;
    } else {
        entries.push((name.to_string(), bytes));
    }
}

fn max_numbered_part(entries: &[(String, Vec<u8>)], prefix: &str, suffix: &str) -> u32 {
    entries
        .iter()
        .filter_map(|(name, _)| {
            name.strip_prefix(prefix)?
                .strip_suffix(suffix)?
                .parse::<u32>()
                .ok()
        })
        .max()
        .unwrap_or(0)
}

fn max_cache_id(workbook_xml: &str) -> u32 {
    let mut max = 0u32;
    let mut rest = workbook_xml;
    while let Some(index) = rest.find("cacheId=\"") {
        let after = &rest[index + 9..];
        let Some(end) = after.find('"') else {
            break;
        };
        if let Ok(value) = after[..end].parse::<u32>() {
            max = max.max(value);
        }
        rest = &after[end..];
    }
    max
}

fn max_rel_id(xml: &str) -> u32 {
    let mut max = 0u32;
    let mut rest = xml;
    while let Some(index) = rest.find("Id=\"rId") {
        let after = &rest[index + 7..];
        let digits: String = after.chars().take_while(|ch| ch.is_ascii_digit()).collect();
        if let Ok(value) = digits.parse::<u32>() {
            max = max.max(value);
        }
        rest = after;
    }
    max
}

fn sheet_part_map(workbook_xml: &str, rels_xml: &str) -> Vec<(String, String)> {
    let mut targets = HashMap::new();
    for relationship in super::xlsx_pivots_xml::parse_relationships(rels_xml.as_bytes()) {
        if relationship.external || !relationship.kind.ends_with("/worksheet") {
            continue;
        }
        if let Some(path) = normalize_path("xl", &relationship.target) {
            targets.insert(relationship.id, path);
        }
    }
    let mut sheets = Vec::new();
    let mut rest = workbook_xml;
    while let Some(index) = rest.find("<sheet ") {
        let after = &rest[index..];
        let Some(end) = after.find('>') else {
            break;
        };
        let tag = &after[..=end];
        let name = xml_attr(tag, "name");
        let rid = xml_attr(tag, "r:id").or_else(|| xml_attr(tag, "id"));
        if let (Some(name), Some(rid)) = (name, rid) {
            if let Some(part) = targets.get(&rid) {
                sheets.push((name, part.clone()));
            }
        }
        rest = &after[end + 1..];
    }
    sheets
}

fn xml_attr(tag: &str, key: &str) -> Option<String> {
    let needle = format!("{key}=\"");
    let index = tag.find(&needle)?;
    let after = &tag[index + needle.len()..];
    let end = after.find('"')?;
    Some(xml_unescape(&after[..end]))
}

fn normalize_path(base_dir: &str, target: &str) -> Option<String> {
    let mut parts: Vec<&str> = if let Some(rest) = target.strip_prefix('/') {
        rest.split('/').filter(|part| !part.is_empty()).collect()
    } else {
        base_dir
            .split('/')
            .filter(|part| !part.is_empty())
            .collect()
    };
    if target.starts_with('/') {
        return if parts.is_empty() {
            None
        } else {
            Some(parts.join("/"))
        };
    }
    for component in target.split('/') {
        match component {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("/"))
    }
}

fn append_xml_child(xml: &str, closing: &str, addition: &str) -> String {
    if addition.is_empty() {
        return xml.to_string();
    }
    if let Some(index) = xml.rfind(closing) {
        let mut out = String::with_capacity(xml.len() + addition.len());
        out.push_str(&xml[..index]);
        out.push_str(addition);
        out.push_str(&xml[index..]);
        out
    } else {
        format!("{xml}{addition}")
    }
}

fn add_pivot_caches(workbook_xml: &str, entries: &str) -> String {
    if entries.is_empty() {
        return workbook_xml.to_string();
    }
    if let Some(start) = workbook_xml.find("<pivotCaches") {
        if let Some(relative_end) = workbook_xml[start..].find("</pivotCaches>") {
            let insert_at = start + relative_end;
            let mut out = String::with_capacity(workbook_xml.len() + entries.len());
            out.push_str(&workbook_xml[..insert_at]);
            out.push_str(entries);
            out.push_str(&workbook_xml[insert_at..]);
            return out;
        }
        if let Some(end) = workbook_xml[start..].find("/>").map(|index| start + index + 2) {
            let mut out = String::with_capacity(workbook_xml.len() + entries.len());
            out.push_str(&workbook_xml[..start]);
            out.push_str(&format!("<pivotCaches>{entries}</pivotCaches>"));
            out.push_str(&workbook_xml[end..]);
            return out;
        }
    }
    append_xml_child(
        workbook_xml,
        "</workbook>",
        &format!("<pivotCaches>{entries}</pivotCaches>"),
    )
}

fn append_override(content_types: &mut String, part_name: &str, content_type: &str) {
    if content_types.contains(&format!("PartName=\"{}\"", escape_attr(part_name))) {
        return;
    }
    let addition = format!(
        r#"<Override PartName="{}" ContentType="{}"/>"#,
        escape_attr(part_name),
        content_type
    );
    *content_types = append_xml_child(content_types, "</Types>", &addition);
}

fn xml_unescape(value: &str) -> String {
    value
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

#[cfg(test)]
#[path = "xlsx_pivots_write_tests.rs"]
mod tests;

