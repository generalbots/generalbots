//! Patch/add native chart parts on the preserve path (#4214).
//!
//! Unrelated edits leave the original chart XML/drawing parts untouched.
//! Intentional title edits patch only the title text, preserving doughnut
//! geometry and styling; series/type edits regenerate the chart part; new
//! charts get a chart part, drawing anchor, relationships and content types.

use super::xlsx_chart_drawing::{add_drawing_ref, append_anchor, update_anchor};
use super::xlsx_chart_xml::{chart_xml, matches_model, title_only_patch};
use crate::types::Spreadsheet;
use std::collections::{HashMap, HashSet};

const PKG_REL_NS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const DRAWING_REL: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/drawing";
const CHART_REL: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart";
const DRAWING_CT: &str =
    "application/vnd.openxmlformats-officedocument.drawing+xml";
const CHART_CT: &str =
    "application/vnd.openxmlformats-officedocument.drawingml.chart+xml";

pub(super) fn patch_chart_entries(
    entries: &mut Vec<(String, Vec<u8>)>,
    sheet: &Spreadsheet,
    renames: &[(String, String)],
) -> Result<bool, String> {
    let has_charts = sheet
        .worksheets
        .iter()
        .any(|worksheet| worksheet.charts.as_ref().map(|charts| !charts.is_empty()).unwrap_or(false));
    if !has_charts {
        return Ok(false);
    }
    let workbook_xml = entry_text(entries, "xl/workbook.xml")
        .ok_or_else(|| "chart emission requires xl/workbook.xml".to_string())?;
    let original_charts: HashSet<String> = entries
        .iter()
        .filter(|(name, _)| name.starts_with("xl/charts/chart") && name.ends_with(".xml"))
        .map(|(name, _)| name.clone())
        .collect();
    let workbook_rels = entry_text(entries, "xl/_rels/workbook.xml.rels").unwrap_or_else(|| {
        format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="{PKG_REL_NS}"></Relationships>"#
        )
    });
    let sheet_parts = sheet_part_map(&workbook_xml, &workbook_rels);
    let mut max_chart = max_numbered_part(entries, "xl/charts/chart", ".xml");
    let mut max_drawing = max_numbered_part(entries, "xl/drawings/drawing", ".xml");
    let mut content_types = entry_text(entries, "[Content_Types].xml").unwrap_or_else(|| {
        format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"></Types>"#
        )
    });
    let mut changed = false;

    for (sheet_index, worksheet) in sheet.worksheets.iter().enumerate() {
        let Some(charts) = worksheet.charts.as_ref() else {
            continue;
        };
        if charts.is_empty() {
            continue;
        }
        let sheet_part = sheet_parts
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(&worksheet.name))
            .map(|(_, part)| part.clone())
            .unwrap_or_else(|| format!("xl/worksheets/sheet{}.xml", sheet_index + 1));
        if !entries.iter().any(|(name, _)| name == &sheet_part) {
            continue;
        }
        let sheet_rels_path = format!(
            "xl/worksheets/_rels/{}.rels",
            sheet_part.rsplit('/').next().unwrap_or("sheet1.xml")
        );
        let mut sheet_rels_xml = entry_text(entries, &sheet_rels_path).unwrap_or_else(|| {
            format!(
                r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="{PKG_REL_NS}"></Relationships>"#
            )
        });
        let drawing_part = find_rel_part(&sheet_rels_xml, "xl/worksheets", "/drawing");
        let make_drawing = drawing_part.is_none();
        let drawing_part = match drawing_part {
            Some(part) => part,
            None => {
                max_drawing += 1;
                let part = format!("xl/drawings/drawing{max_drawing}.xml");
                let rid = max_rel_id(&sheet_rels_xml) + 1;
                sheet_rels_xml = append_xml_child(
                    &sheet_rels_xml,
                    "</Relationships>",
                    &format!(
                        r#"<Relationship Id="rId{rid}" Type="{DRAWING_REL}" Target="../drawings/drawing{max_drawing}.xml"/>"#
                    ),
                );
                let sheet_xml = entry_text(entries, &sheet_part).unwrap_or_default();
                let updated_sheet = add_drawing_ref(&sheet_xml, rid);
                upsert_entry(entries, &sheet_part, updated_sheet.into_bytes());
                append_override(
                    &mut content_types,
                    &format!("/{part}"),
                    DRAWING_CT,
                );
                changed = true;
                part
            }
        };
        let drawing_file = drawing_part
            .rsplit('/')
            .next()
            .unwrap_or("drawing1.xml")
            .to_string();
        let drawing_rels_path = format!("xl/drawings/_rels/{drawing_file}.rels");
        let mut drawing_xml = entry_text(entries, &drawing_part).unwrap_or_else(|| {
            format!(
                r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"></xdr:wsDr>"#
            )
        });
        let mut drawing_rels_xml = entry_text(entries, &drawing_rels_path).unwrap_or_else(|| {
            format!(
                r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="{PKG_REL_NS}"></Relationships>"#
            )
        });
        let mut drawing_changed = false;
        for chart in charts {
            let existing_path = chart
                .definition
                .as_ref()
                .filter(|definition| {
                    definition
                        .drawing_part
                        .as_deref()
                        .is_some_and(|part| !part.trim().is_empty())
                })
                .map(|definition| definition.part.clone())
                .filter(|part| !part.trim().is_empty())
                .filter(|part| original_charts.contains(part));
            let existing_xml = existing_path
                .as_ref()
                .and_then(|path| entry_text(entries, path));
            if let (Some(path), Some(existing)) = (existing_path.as_ref(), existing_xml.as_ref()) {
                let updated =
                    if matches_model(existing, chart, &sheet.worksheets, sheet_index, renames) {
                    title_only_patch(existing, &chart.title)
                } else {
                    Some(chart_xml(
                        chart,
                        &sheet.worksheets,
                        sheet_index,
                        Some(existing),
                        renames,
                    ))
                };
                if let Some(updated) = updated {
                    if updated != *existing {
                        upsert_entry(entries, path, updated.into_bytes());
                        changed = true;
                    }
                }
                if let Some(updated_drawing) =
                    update_anchor(&drawing_xml, &drawing_rels_xml, path, chart)
                {
                    if updated_drawing != drawing_xml {
                        drawing_xml = updated_drawing;
                        drawing_changed = true;
                        changed = true;
                    }
                }
                continue;
            }
            max_chart += 1;
            let path = format!("xl/charts/chart{max_chart}.xml");
            let xml = chart_xml(chart, &sheet.worksheets, sheet_index, None, renames);
            upsert_entry(entries, &path, xml.into_bytes());
            let chart_rel_id = max_rel_id(&drawing_rels_xml) + 1;
            drawing_rels_xml = append_xml_child(
                &drawing_rels_xml,
                "</Relationships>",
                &format!(
                    r#"<Relationship Id="rId{chart_rel_id}" Type="{CHART_REL}" Target="../charts/chart{max_chart}.xml"/>"#
                ),
            );
            drawing_xml = append_anchor(&drawing_xml, chart_rel_id, chart);
            append_override(
                &mut content_types,
                &format!("/{path}"),
                CHART_CT,
            );
            drawing_changed = true;
            changed = true;
        }
        if make_drawing || drawing_changed {
            if make_drawing {
                upsert_entry(entries, &sheet_rels_path, sheet_rels_xml.into_bytes());
                append_override(
                    &mut content_types,
                    &format!("/{drawing_part}"),
                    DRAWING_CT,
                );
            }
            if drawing_changed {
                upsert_entry(entries, &drawing_part, drawing_xml.into_bytes());
                upsert_entry(
                    entries,
                    &drawing_rels_path,
                    drawing_rels_xml.into_bytes(),
                );
            }
        }
    }
    if changed {
        upsert_entry(entries, "[Content_Types].xml", content_types.into_bytes());
    }
    Ok(changed)
}

fn find_rel_part(rels_xml: &str, base: &str, kind_suffix: &str) -> Option<String> {
    super::xlsx_pivots_xml::parse_relationships(rels_xml.as_bytes())
        .into_iter()
        .find(|relationship| relationship.kind.ends_with(kind_suffix) && !relationship.external)
        .and_then(|relationship| normalize_path(base, &relationship.target))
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
    Some(after[..end].to_string())
}

pub(super) fn normalize_path(base_dir: &str, target: &str) -> Option<String> {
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

pub(super) fn append_xml_child(xml: &str, closing: &str, addition: &str) -> String {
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

pub(super) fn escape_attr(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}
