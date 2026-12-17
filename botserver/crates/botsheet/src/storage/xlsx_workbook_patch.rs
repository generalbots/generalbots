//! Workbook.xml / rels / content-types patching (E4, #4249).
//!
//! Applies a resolved [`WorkbookResolution`] to the zip entry list: rewrites
//! the `<sheets>` block, drops relationships and overrides of deleted sheets,
//! adds those of new sheets, and removes deleted worksheet parts. Also updates
//! formula and defined-name references when a sheet is renamed. All changes are
//! computed against a copy and committed together; unchanged parts stay
//! byte-identical.

use std::collections::HashSet;

use super::xlsx_xml::{
    is_package_relationship_ns, is_package_relationship_tag, is_spreadsheet_ns,
    is_spreadsheet_tag, plain_attr, resolve_package_target, xml_escape, XmlScanner,
};
use super::xlsx_workbook::{SheetBinding, WorkbookResolution};

const WORKSHEET_REL_TYPE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet";
const WORKSHEET_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml";
const RELATIONSHIP_NS: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const CONTENT_TYPES_NS: &str =
    "http://schemas.openxmlformats.org/package/2006/content-types";

fn is_content_types_ns(ns: Option<&str>) -> bool {
    matches!(ns, None | Some(CONTENT_TYPES_NS))
}

/// Rewrites workbook.xml / rels / content-types to match, removes deleted parts.
pub fn apply_workbook_changes(
    entries: &mut Vec<(String, Vec<u8>)>,
    resolution: &WorkbookResolution,
) -> Result<(), String> {
    if resolution.preserve_structure {
        return Ok(());
    }

    let snapshot = entries.clone();
    let renames = resolution.renames();
    if !renames.is_empty() {
        crate::storage::xlsx_rename::rename_sheet_references(entries, &renames)?;
    }

    let result = (|| -> Result<(), String> {
        patch_sheets_block(entries, &resolution.bindings)?;
        patch_rels(entries, &resolution.bindings, &resolution.deleted_targets)?;
        patch_content_types(entries, &resolution.bindings, &resolution.deleted_targets)?;
        if !resolution.deleted_targets.is_empty() {
            entries.retain(|(n, _)| !resolution.deleted_targets.iter().any(|d| d == n));
        }
        Ok(())
    })();
    if result.is_err() {
        *entries = snapshot;
    }
    result
}

fn patch_sheets_block(
    entries: &mut [(String, Vec<u8>)],
    bindings: &[SheetBinding],
) -> Result<(), String> {
    let Some(index) = entries.iter().position(|(n, _)| n == "xl/workbook.xml") else {
        return Ok(());
    };
    let xml = String::from_utf8_lossy(&entries[index].1).to_string();
    let mut scanner = XmlScanner::new(&xml);
    let mut open = None;
    let mut close = None;
    let mut original_sheets: Vec<String> = Vec::new();
    while let Some(tag) = scanner.next_tag()? {
        if is_spreadsheet_tag(&tag, "sheets") {
            if open.is_none() {
                open = Some(tag);
            }
        } else if tag.closing
            && tag.local == "sheets"
            && is_spreadsheet_ns(tag.ns.as_deref())
        {
            close = Some(tag);
            break;
        } else if open.is_some() && is_spreadsheet_tag(&tag, "sheet") {
            original_sheets.push(xml[tag.start..tag.end].to_string());
        }
    }
    let Some(open) = open else {
        return Ok(());
    };
    // A no-edit save (same sheets, order, names and visibility) keeps the
    // original `<sheets>` block byte-identical, including its whitespace and
    // namespace declarations (#4249).
    let unchanged = bindings.len() == original_sheets.len()
        && bindings
            .iter()
            .zip(original_sheets.iter())
            .all(|(binding, raw)| {
                !binding.is_new
                    && binding.orig_raw.as_deref() == Some(raw.as_str())
                    && patch_sheet_tag(raw, &binding.name, binding.sheet_state.as_deref())
                        .as_str()
                        == raw.as_str()
            });
    if unchanged {
        return Ok(());
    }
    let rel_prefix = relationship_prefix(&xml);
    let prefix = open.prefix.clone();
    let mut inner = String::new();
    for b in bindings {
        match &b.orig_raw {
            Some(raw) => inner.push_str(&patch_sheet_tag(raw, &b.name, b.sheet_state.as_deref())),
            None => {
                let qname = qualified(&prefix, "sheet");
                let id_qname = qualified(&rel_prefix, "id");
                let state = match &b.sheet_state {
                    Some(s) => format!(r#" state="{}""#, xml_escape(s, true)),
                    None => String::new(),
                };
                inner.push_str(&format!(
                    r#"<{qname} name="{}" sheetId="{}" {id_qname}="{}"{state}/>"#,
                    xml_escape(&b.name, true),
                    b.sheet_id,
                    b.rid
                ));
            }
        }
    }
    let out = if let Some(close) = close {
        if open.end > close.start {
            return Err("workbook <sheets> block has invalid bounds".to_string());
        }
        let mut out = String::with_capacity(xml.len() + inner.len());
        out.push_str(&xml[..open.end]);
        out.push_str(&inner);
        out.push_str(&xml[close.start..]);
        out
    } else if open.self_closing {
        let open_text = &xml[open.start..open.end];
        let body = open_text
            .trim_end_matches('>')
            .trim_end_matches('/')
            .trim_end();
        let qname = qualified(&prefix, "sheets");
        let mut out = String::with_capacity(xml.len() + inner.len());
        out.push_str(&xml[..open.start]);
        out.push_str(body);
        out.push('>');
        out.push_str(&inner);
        out.push_str(&format!("</{qname}>"));
        out.push_str(&xml[open.end..]);
        out
    } else {
        return Err("workbook <sheets> block is not closed".to_string());
    };
    if out != xml {
        entries[index].1 = out.into_bytes();
    }
    Ok(())
}

fn relationship_prefix(workbook_xml: &str) -> String {
    let mut scanner = XmlScanner::new(workbook_xml);
    while let Ok(Some(tag)) = scanner.next_tag() {
        for attr in &tag.attrs {
            if attr.prefix == "xmlns" && attr.value == RELATIONSHIP_NS {
                return attr.local.clone();
            }
        }
        if tag.local == "sheet" {
            for attr in &tag.attrs {
                if attr.ns.as_deref() == Some(RELATIONSHIP_NS) && !attr.prefix.is_empty() {
                    return attr.prefix.clone();
                }
            }
        }
    }
    "r".to_string()
}

fn qualified(prefix: &str, local: &str) -> String {
    if prefix.is_empty() {
        local.to_string()
    } else {
        format!("{prefix}:{local}")
    }
}

/// Renames a `<sheet>` tag and applies (or removes) its `state` visibility
/// while preserving the original prefix, namespace declarations and attribute
/// order (including multiline start tags).
fn patch_sheet_tag(raw: &str, name: &str, state: Option<&str>) -> String {
    let mut scanner = XmlScanner::new(raw);
    let tag = match scanner.next_tag() {
        Ok(Some(tag)) if !tag.closing => tag,
        _ => return raw.to_string(),
    };
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    let mut has_state = false;
    for attr in &tag.attrs {
        if attr.ns.is_some() {
            continue;
        }
        if attr.local == "name" && attr.value != name {
            edits.push((attr.value_start, attr.value_end, xml_escape(name, true)));
        }
        if attr.local == "state" {
            has_state = true;
            match state {
                Some(value) if attr.value != value => {
                    edits.push((
                        attr.value_start,
                        attr.value_end,
                        xml_escape(value, true),
                    ));
                }
                None if attr.value != "visible" => {
                    let start = raw[..attr.start]
                        .rfind(char::is_whitespace)
                        .unwrap_or(attr.start);
                    edits.push((start, attr.end, String::new()));
                }
                _ => {}
            }
        }
    }
    if let Some(value) = state {
        if !has_state {
            let insert = if tag.self_closing { tag.end - 2 } else { tag.end - 1 };
            edits.push((insert, insert, format!(r#" state="{}""#, xml_escape(value, true))));
        }
    }
    if edits.is_empty() {
        return raw.to_string();
    }
    edits.sort_by(|a, b| b.0.cmp(&a.0));
    let mut out = raw.to_string();
    for (start, end, replacement) in edits {
        if start <= end && end <= out.len() {
            out.replace_range(start..end, &replacement);
        }
    }
    out
}

fn patch_rels(
    entries: &mut [(String, Vec<u8>)],
    bindings: &[SheetBinding],
    deleted_targets: &[String],
) -> Result<(), String> {
    let Some(index) = entries
        .iter()
        .position(|(n, _)| n == "xl/_rels/workbook.xml.rels")
    else {
        return Ok(());
    };
    let xml = String::from_utf8_lossy(&entries[index].1).to_string();
    let mut scanner = XmlScanner::new(&xml);
    let mut open = None;
    let mut close = None;
    let mut tags = Vec::new();
    while let Some(tag) = scanner.next_tag()? {
        if tag.local == "Relationships"
            && is_package_relationship_ns(tag.ns.as_deref())
            && !tag.closing
        {
            open = Some(tag.clone());
        } else if tag.local == "Relationships"
            && is_package_relationship_ns(tag.ns.as_deref())
            && tag.closing
        {
            close = Some(tag.clone());
            break;
        } else if is_package_relationship_tag(&tag, "Relationship") {
            tags.push(tag);
        }
    }
    let Some(open) = open else {
        return Ok(());
    };
    let Some(close) = close else {
        return Ok(());
    };

    let kept_rids: HashSet<&str> = bindings
        .iter()
        .filter(|b| !b.is_new)
        .map(|b| b.rid.as_str())
        .collect();
    let deleted_parts: HashSet<String> = deleted_targets.iter().cloned().collect();
    let rel_qname = tags
        .first()
        .map(|tag| tag.qname.clone())
        .unwrap_or_else(|| qualified(&open.prefix, "Relationship"));

    let mut inner = String::new();
    let mut dropped_any = false;
    for tag in &tags {
        let id = plain_attr(tag, "Id").unwrap_or_default();
        let target = plain_attr(tag, "Target").unwrap_or_default();
        let resolved = resolve_package_target("xl", target);
        let drop = !kept_rids.contains(id)
            && resolved.is_some_and(|part| deleted_parts.contains(&part));
        if drop {
            dropped_any = true;
        } else {
            inner.push_str(&xml[tag.start..tag.end]);
        }
    }
    let adding = bindings.iter().any(|b| b.is_new);
    if !dropped_any && !adding {
        return Ok(());
    }
    for b in bindings.iter().filter(|b| b.is_new) {
        inner.push_str(&format!(
            r#"<{rel_qname} Id="{}" Type="{}" Target="{}"/>"#,
            xml_escape(&b.rid, true),
            WORKSHEET_REL_TYPE,
            xml_escape(b.target.trim_start_matches("xl/"), true)
        ));
    }
    let mut out = String::with_capacity(xml.len() + inner.len());
    out.push_str(&xml[..open.end]);
    out.push_str(&inner);
    out.push_str(&xml[close.start..]);
    if out != xml {
        entries[index].1 = out.into_bytes();
    }
    Ok(())
}

fn patch_content_types(
    entries: &mut [(String, Vec<u8>)],
    bindings: &[SheetBinding],
    deleted_targets: &[String],
) -> Result<(), String> {
    let Some(index) = entries.iter().position(|(n, _)| n == "[Content_Types].xml") else {
        return Ok(());
    };
    let xml = String::from_utf8_lossy(&entries[index].1).to_string();
    let mut scanner = XmlScanner::new(&xml);
    let mut open = None;
    let mut close = None;
    let mut overrides = Vec::new();
    while let Some(tag) = scanner.next_tag()? {
        if tag.local == "Types" && is_content_types_ns(tag.ns.as_deref()) && !tag.closing {
            open = Some(tag.clone());
        } else if tag.local == "Types" && is_content_types_ns(tag.ns.as_deref()) && tag.closing {
            close = Some(tag.clone());
            break;
        } else if tag.local == "Override"
            && is_content_types_ns(tag.ns.as_deref())
            && !tag.closing
        {
            overrides.push(tag);
        }
    }
    let Some(open) = open else { return Ok(()); };
    let Some(close) = close else { return Ok(()); };

    let deleted: HashSet<String> = deleted_targets.iter().map(|t| format!("/{t}")).collect();
    let kept: HashSet<String> = bindings
        .iter()
        .filter(|b| !b.is_new)
        .map(|b| format!("/{}", b.target))
        .collect();
    let mut inner = String::new();
    let mut dropped_any = false;
    for tag in &overrides {
        let part = plain_attr(tag, "PartName").unwrap_or_default();
        let drop = part.contains("/worksheets/sheet") && deleted.contains(part) && !kept.contains(part);
        if drop {
            dropped_any = true;
        } else {
            inner.push_str(&xml[tag.start..tag.end]);
        }
    }
    let adding = bindings.iter().any(|b| b.is_new);
    if !dropped_any && !adding {
        return Ok(());
    }
    let override_qname = overrides
        .first()
        .map(|tag| tag.qname.clone())
        .unwrap_or_else(|| qualified(&open.prefix, "Override"));
    for b in bindings.iter().filter(|b| b.is_new) {
        inner.push_str(&format!(
            r#"<{override_qname} PartName="/{}" ContentType="{}"/>"#,
            xml_escape(&b.target, true),
            WORKSHEET_CONTENT_TYPE
        ));
    }
    let mut out = String::with_capacity(xml.len() + inner.len());
    out.push_str(&xml[..open.end]);
    out.push_str(&inner);
    out.push_str(&xml[close.start..]);
    if out != xml {
        entries[index].1 = out.into_bytes();
    }
    Ok(())
}
