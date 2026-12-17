//! Sheet-rename reference rewriting (E4, #4251).
//!
//! Renaming a worksheet changes its name in `xl/workbook.xml`, but every local
//! reference to that sheet — worksheet formulas, conditional-formatting and
//! validation formulas, internal links, workbook/scoped defined names, chart
//! series formulas and local pivot worksheet sources — must be updated too.
//! The rewrite is transactional: a part that cannot be parsed fails the save
//! before any entry is committed, so a workbook is never half-renamed.

use super::xlsx_formula::{referenced_local_sheets, rename_formula_sheet_refs};
use super::xlsx_xml::{
    attr_by_local, is_spreadsheet_tag, xml_escape, xml_unescape, XmlScanner, XmlTag,
};

const EXCEL_2006_MAIN_NS: &str = "http://schemas.microsoft.com/office/excel/2006/main";
const EXCEL_2006_STRICT_NS: &str = "http://purl.oclc.org/ooxml/office/excel/2006/main";

/// Rewrites local sheet references in every reference-bearing part.
pub fn rename_sheet_references(
    entries: &mut [(String, Vec<u8>)],
    renames: &[(String, String)],
) -> Result<(), String> {
    if renames.is_empty() {
        return Ok(());
    }
    let mut updates: Vec<(usize, Vec<u8>)> = Vec::new();
    for (index, (name, data)) in entries.iter().enumerate() {
        let kind = part_kind(name);
        if kind == PartKind::None {
            continue;
        }
        let text = std::str::from_utf8(data)
            .map_err(|_| format!("{name}: reference-bearing part is not UTF-8"))?;
        let rewritten = rewrite_part(name, text, kind, renames)?;
        if rewritten != text {
            updates.push((index, rewritten.into_bytes()));
        }
    }
    for (index, data) in updates {
        entries[index].1 = data;
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PartKind {
    None,
    Worksheet,
    WorksheetRels,
    Workbook,
    Chart,
    Pivot,
}

fn part_kind(name: &str) -> PartKind {
    if name.starts_with("xl/worksheets/_rels/") && name.ends_with(".xml.rels") {
        PartKind::WorksheetRels
    } else if name.starts_with("xl/worksheets/") && name.ends_with(".xml") {
        PartKind::Worksheet
    } else if name == "xl/workbook.xml" {
        PartKind::Workbook
    } else if name.starts_with("xl/charts/") && name.ends_with(".xml") {
        PartKind::Chart
    } else if name.starts_with("xl/pivotCache/") && name.ends_with(".xml") {
        PartKind::Pivot
    } else {
        PartKind::None
    }
}

fn is_worksheet_formula_tag(tag: &XmlTag) -> bool {
    if tag.closing {
        return false;
    }
    match tag.local.as_str() {
        "formula" => is_spreadsheet_tag(tag, "formula"),
        "f" => {
            is_spreadsheet_tag(tag, "f")
                || matches!(
                    tag.ns.as_deref(),
                    Some(EXCEL_2006_MAIN_NS) | Some(EXCEL_2006_STRICT_NS)
                )
        }
        _ => false,
    }
}

fn rewrite_part(
    part: &str,
    xml: &str,
    kind: PartKind,
    renames: &[(String, String)],
) -> Result<String, String> {
    let mut scanner = XmlScanner::new(xml);
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    let mut open_text: Vec<(String, usize)> = Vec::new();
    loop {
        let tag = scanner
            .next_tag()
            .map_err(|reason| format!("{part}: unsafe reference-bearing XML: {reason}"))?;
        let Some(tag) = tag else {
            break;
        };
        if tag.closing {
            if let Some(position) = open_text.iter().rposition(|(name, _)| *name == tag.local) {
                let (_, body_start) = open_text.remove(position);
                if body_start <= tag.start {
                    let decoded = xml_unescape(&xml[body_start..tag.start]);
                    let changed = rename_formula_sheet_refs(&decoded, renames);
                    if changed != decoded {
                        edits.push((body_start, tag.start, xml_escape(&changed, false)));
                    }
                }
            }
            continue;
        }
        let target_text = match kind {
            PartKind::Worksheet => is_worksheet_formula_tag(&tag),
            PartKind::Workbook => is_spreadsheet_tag(&tag, "definedName"),
            PartKind::Chart => tag.local == "f",
            PartKind::WorksheetRels | PartKind::Pivot | PartKind::None => false,
        };
        if target_text && !tag.self_closing {
            open_text.push((tag.local.clone(), tag.end));
        }
        match kind {
            PartKind::Worksheet if tag.local == "hyperlink" => {
                rewrite_formula_attr(&tag, "location", renames, &mut edits);
            }
            PartKind::Worksheet if tag.local == "dataValidation" => {
                rewrite_formula_attr(&tag, "formula1", renames, &mut edits);
                rewrite_formula_attr(&tag, "formula2", renames, &mut edits);
            }
            PartKind::WorksheetRels if tag.local == "Relationship" => {
                rewrite_internal_link_rel(&tag, renames, &mut edits);
            }
            PartKind::Pivot if tag.local == "worksheetSource" => {
                rewrite_plain_sheet_attr(&tag, "sheet", renames, &mut edits);
            }
            _ => {}
        }
    }
    if edits.is_empty() {
        return Ok(xml.to_string());
    }
    edits.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    let mut out = xml.to_string();
    for (start, end, replacement) in edits {
        if start > end || end > out.len() {
            return Err(format!("{part}: reference rewrite produced an invalid range"));
        }
        out.replace_range(start..end, &replacement);
    }
    Ok(out)
}

fn rewrite_formula_attr(
    tag: &XmlTag,
    local: &str,
    renames: &[(String, String)],
    edits: &mut Vec<(usize, usize, String)>,
) {
    let Some(attr) = attr_by_local(tag, local) else {
        return;
    };
    let changed = rename_formula_sheet_refs(&attr.value, renames);
    if changed != attr.value {
        edits.push((
            attr.value_start,
            attr.value_end,
            xml_escape(&changed, true),
        ));
    }
}

fn rewrite_internal_link_rel(
    tag: &XmlTag,
    renames: &[(String, String)],
    edits: &mut Vec<(usize, usize, String)>,
) {
    let is_hyperlink = attr_by_local(tag, "Type")
        .map(|attr| attr.value.ends_with("/hyperlink"))
        .unwrap_or(false);
    let external = attr_by_local(tag, "TargetMode")
        .map(|attr| attr.value.eq_ignore_ascii_case("External"))
        .unwrap_or(false);
    if !is_hyperlink || external {
        return;
    }
    let Some(target) = attr_by_local(tag, "Target") else {
        return;
    };
    let Some(fragment) = target.value.strip_prefix('#') else {
        return;
    };
    let changed = rename_internal_fragment(fragment, renames);
    if changed != fragment {
        edits.push((
            target.value_start,
            target.value_end,
            xml_escape(&format!("#{changed}"), true),
        ));
    }
}

fn rename_internal_fragment(fragment: &str, renames: &[(String, String)]) -> String {
    let direct = rename_formula_sheet_refs(fragment, renames);
    if direct != fragment || !fragment.contains('%') {
        return direct;
    }
    let Some(decoded) = percent_decode(fragment) else {
        return direct;
    };
    let changed = rename_formula_sheet_refs(&decoded, renames);
    if changed == decoded {
        return direct;
    }
    percent_encode_fragment(&changed)
}

fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0usize;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            if let (Some(high), Some(low)) = (hex_value(bytes[index + 1]), hex_value(bytes[index + 2]))
            {
                out.push((high << 4) | low);
                index += 3;
                continue;
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8(out).ok()
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn percent_encode_fragment(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    for byte in text.bytes() {
        let safe = byte.is_ascii_alphanumeric()
            || matches!(
                byte,
                b'-' | b'_'
                    | b'.'
                    | b'~'
                    | b'\''
                    | b'!'
                    | b'$'
                    | b'&'
                    | b'('
                    | b')'
                    | b'*'
                    | b'+'
                    | b','
                    | b';'
                    | b'='
                    | b':'
                    | b'@'
                    | b'/'
                    | b'?'
            );
        if safe {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn rewrite_plain_sheet_attr(
    tag: &XmlTag,
    local: &str,
    renames: &[(String, String)],
    edits: &mut Vec<(usize, usize, String)>,
) {
    let Some(attr) = attr_by_local(tag, local) else {
        return;
    };
    if let Some((_, new_name)) = renames
        .iter()
        .find(|(old, _)| old.eq_ignore_ascii_case(&attr.value))
    {
        if new_name != &attr.value {
            edits.push((
                attr.value_start,
                attr.value_end,
                xml_escape(new_name, true),
            ));
        }
    }
}

/// Rejects chart formulas that still name a local worksheet missing from the
/// workbook after a rename. Cached `numCache`/`strCache` points are ignored: a
/// stale reference fails even when cached pixels would render plausible data.
pub(crate) fn validate_chart_sheet_references(
    entries: &[(String, Vec<u8>)],
    sheet_names: &[String],
) -> Result<(), String> {
    for (name, data) in entries {
        if part_kind(name) != PartKind::Chart {
            continue;
        }
        let text = std::str::from_utf8(data)
            .map_err(|_| format!("{name}: chart part is not UTF-8"))?;
        let mut scanner = XmlScanner::new(text);
        let mut open_formula: Option<usize> = None;
        loop {
            let tag = scanner
                .next_tag()
                .map_err(|reason| format!("{name}: unsafe chart XML: {reason}"))?;
            let Some(tag) = tag else {
                break;
            };
            if tag.local != "f" {
                continue;
            }
            if tag.closing {
                let Some(start) = open_formula.take() else {
                    continue;
                };
                if start <= tag.start {
                    let decoded = xml_unescape(&text[start..tag.start]);
                    for reference in referenced_local_sheets(&decoded) {
                        let exists = sheet_names
                            .iter()
                            .any(|sheet_name| sheet_name.eq_ignore_ascii_case(&reference));
                        if !exists {
                            return Err(format!(
                                "{name}: stale chart reference {reference}! in `{decoded}`: worksheet '{reference}' does not exist"
                            ));
                        }
                    }
                }
            } else if !tag.self_closing {
                open_formula = Some(tag.end);
            }
        }
    }
    Ok(())
}
