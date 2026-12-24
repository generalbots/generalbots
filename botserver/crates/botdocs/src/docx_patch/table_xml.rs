//! Targeted OOXML `<w:tblPr>`/`<w:tcPr>` splices for table edits (#4207).

use super::runs::Splice;
use super::table_edit::CellChanges;
use super::table_scan::XmlTable;
use crate::math_omml_scan::{next_tag, tag_attr};

pub(super) fn plan_cell_splice(xml: &str, cell: &XmlCell, changes: &CellChanges) -> Option<Splice> {
    let Some((start, end)) = cell.tcpr else {
        let mut pr = String::from("<w:tcPr></w:tcPr>");
        pr = apply_cell_changes(&pr, changes);
        let inner = &pr["<w:tcPr>".len()..pr.len() - "</w:tcPr>".len()];
        if inner.is_empty() {
            return None;
        }
        return Some(Splice {
            start: cell.open_end,
            end: cell.open_end,
            replacement: pr,
        });
    };
    let original = &xml[start..end];
    let updated = apply_cell_changes(original, changes);
    if updated == original {
        None
    } else {
        Some(Splice {
            start,
            end,
            replacement: updated,
        })
    }
}

pub(super) fn apply_cell_changes(pr: &str, changes: &CellChanges) -> String {
    let mut xml = pr.to_string();
    if let Some(shading) = &changes.shading {
        let replacement = shading.as_ref().map(|hex| {
            format!("<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{hex}\"/>")
        });
        xml = replace_child(&xml, "shd", replacement);
    }
    if !changes.borders.is_empty() {
        let mut borders = child_element(&xml, "tcBorders")
            .unwrap_or_else(|| "<w:tcBorders></w:tcBorders>".to_string());
        for (side, spec) in &changes.borders {
            let tag = if spec.style == "nil" {
                format!("<w:{side} w:val=\"nil\"/>")
            } else {
                format!(
                    "<w:{side} w:val=\"{}\" w:sz=\"{}\" w:space=\"0\" w:color=\"{}\"/>",
                    spec.style, spec.size, spec.color
                )
            };
            borders = replace_child(&borders, side, Some(tag));
        }
        xml = replace_child(&xml, "tcBorders", Some(borders));
    }
    if !changes.margins.is_empty() {
        let mut margins = child_element(&xml, "tcMar")
            .unwrap_or_else(|| "<w:tcMar></w:tcMar>".to_string());
        for (side, (value, kind)) in &changes.margins {
            let tag = format!("<w:{side} w:w=\"{value}\" w:type=\"{kind}\"/>");
            margins = replace_child(&margins, side, Some(tag));
        }
        xml = replace_child(&xml, "tcMar", Some(margins));
    }
    if let Some(v_align) = &changes.v_align {
        let replacement = v_align
            .as_ref()
            .map(|value| format!("<w:vAlign w:val=\"{value}\"/>"));
        xml = replace_child(&xml, "vAlign", replacement);
    }
    if let Some(no_wrap) = changes.no_wrap {
        let replacement = if no_wrap {
            "<w:noWrap/>".to_string()
        } else {
            "<w:noWrap w:val=\"0\"/>".to_string()
        };
        xml = replace_child(&xml, "noWrap", Some(replacement));
    }
    if let Some((value, kind)) = changes.width {
        xml = replace_child(
            &xml,
            "tcW",
            Some(format!("<w:tcW w:w=\"{value}\" w:type=\"{kind}\"/>")),
        );
    }
    xml
}

pub(super) fn table_props_range(xml: &str, table: &XmlTable) -> Option<(usize, usize)> {
    let mut pos = table.open_end;
    while let Some(tag) = next_tag(xml, pos) {
        if tag.start >= table.close_start {
            break;
        }
        pos = tag.end;
        if tag.local == "tblPr" && !tag.closing {
            if tag.self_closing {
                return Some((tag.start, tag.end));
            }
            return closing_end(xml, tag.start, tag.end, "tblPr", table.close_start);
        }
        if tag.local == "tr" || tag.local == "tblGrid" {
            break;
        }
    }
    None
}

pub(super) fn table_grid_range(xml: &str, table: &XmlTable) -> Option<(usize, usize)> {
    let mut pos = table.open_end;
    while let Some(tag) = next_tag(xml, pos) {
        if tag.start >= table.close_start {
            break;
        }
        pos = tag.end;
        if tag.local == "tblGrid" && !tag.closing {
            if tag.self_closing {
                return Some((tag.start, tag.end));
            }
            return closing_end(xml, tag.start, tag.end, "tblGrid", table.close_start);
        }
        if tag.local == "tr" {
            break;
        }
    }
    None
}

fn closing_end(
    xml: &str,
    start: usize,
    open_end: usize,
    local: &str,
    limit: usize,
) -> Option<(usize, usize)> {
    let mut depth = 1usize;
    let mut pos = open_end;
    while let Some(tag) = next_tag(xml, pos) {
        if tag.start >= limit {
            break;
        }
        pos = tag.end;
        if tag.local != local {
            continue;
        }
        if tag.closing {
            depth -= 1;
            if depth == 0 {
                return Some((start, tag.end));
            }
        } else if tag.opening {
            depth += 1;
        }
    }
    None
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum VMerge {
    None,
    Restart,
    Continue,
}

#[derive(Clone)]
pub(super) struct XmlCell {
    pub(super) open_end: usize,
    pub(super) close_start: usize,
    pub(super) tcpr: Option<(usize, usize)>,
    pub(super) continuation: bool,
    pub(super) grid_span: u32,
    pub(super) v_merge: VMerge,
}

struct CellBuilder {
    open_end: usize,
    tcpr: Option<(usize, usize)>,
}

pub(super) fn xml_table_cells(xml: &str, table: &XmlTable) -> Vec<Vec<XmlCell>> {
    let mut rows: Vec<Vec<XmlCell>> = Vec::new();
    let mut row: Option<Vec<XmlCell>> = None;
    let mut cell: Option<CellBuilder> = None;
    let mut nested_tables = 0usize;
    let mut pos = table.open_end;
    while let Some(tag) = next_tag(xml, pos) {
        if tag.start >= table.close_start {
            break;
        }
        pos = tag.end;
        if tag.local == "tbl" {
            if tag.opening {
                nested_tables += 1;
            } else if tag.closing && nested_tables > 0 {
                nested_tables -= 1;
            }
            continue;
        }
        if nested_tables > 0 {
            continue;
        }
        match tag.local {
            "tr" => {
                if tag.opening {
                    row = Some(Vec::new());
                } else if tag.closing {
                    if let Some(finished) = row.take() {
                        rows.push(finished);
                    }
                }
            }
            "tc" => {
                if tag.opening {
                    cell = Some(CellBuilder {
                        open_end: tag.end,
                        tcpr: None,
                    });
                } else if tag.closing {
                    if let Some(builder) = cell.take() {
                        let (grid_span, v_merge) = match builder.tcpr {
                            Some((start, end)) => parse_tcpr_merge(&xml[start..end]),
                            None => (1, VMerge::None),
                        };
                        let continuation = v_merge == VMerge::Continue;
                        if let Some(current) = row.as_mut() {
                            current.push(XmlCell {
                                open_end: builder.open_end,
                                close_start: tag.start,
                                tcpr: builder.tcpr,
                                continuation,
                                grid_span,
                                v_merge,
                            });
                        }
                    }
                }
            }
            "tcPr" => {
                if let Some(builder) = cell.as_mut() {
                    if tag.closing {
                        continue;
                    }
                    if tag.self_closing {
                        builder.tcpr = Some((tag.start, tag.end));
                    } else if let Some(range) =
                        closing_end(xml, tag.start, tag.end, "tcPr", table.close_start)
                    {
                        builder.tcpr = Some(range);
                    }
                }
            }
            _ => {}
        }
    }
    if let Some(finished) = row.take() {
        rows.push(finished);
    }
    rows
}

fn parse_tcpr_merge(tcpr: &str) -> (u32, VMerge) {
    let mut grid_span = 1u32;
    let mut v_merge = VMerge::None;
    let mut pos = 0usize;
    while let Some(tag) = next_tag(tcpr, pos) {
        pos = tag.end;
        if tag.closing {
            continue;
        }
        match tag.local {
            "gridSpan" => {
                if let Some(value) = tag_attr(tag.body, "w:val") {
                    if let Ok(span) = value.trim().parse::<u32>() {
                        if span > 0 {
                            grid_span = span;
                        }
                    }
                }
            }
            "vMerge" => {
                let value = tag_attr(tag.body, "w:val").unwrap_or_default();
                v_merge = if value.eq_ignore_ascii_case("restart") {
                    VMerge::Restart
                } else {
                    VMerge::Continue
                };
            }
            _ => {}
        }
    }
    (grid_span, v_merge)
}

fn child_element(xml: &str, target: &str) -> Option<String> {
    let (start, end) = find_child_range(xml, target)?;
    Some(xml[start..end].to_string())
}

fn find_child_range(xml: &str, target: &str) -> Option<(usize, usize)> {
    let root = next_tag(xml, 0)?;
    if root.closing || root.self_closing {
        return None;
    }
    let mut depth = 0usize;
    let mut target_start: Option<usize> = None;
    let mut pos = root.end;
    while let Some(tag) = next_tag(xml, pos) {
        pos = tag.end;
        if tag.self_closing {
            if depth == 0 && tag.local == target {
                return Some((tag.start, tag.end));
            }
            continue;
        }
        if tag.closing {
            if depth == 0 {
                break;
            }
            if depth == 1 && tag.local == target {
                if let Some(start) = target_start.take() {
                    return Some((start, tag.end));
                }
            }
            depth = depth.saturating_sub(1);
        } else if tag.opening {
            if depth == 0 && tag.local == target {
                target_start = Some(tag.start);
            }
            depth += 1;
        }
    }
    None
}

pub(super) fn replace_child(root_xml: &str, target: &str, replacement: Option<String>) -> String {
    let Some(root) = next_tag(root_xml, 0) else {
        return root_xml.to_string();
    };
    if root.closing {
        return root_xml.to_string();
    }
    if root.self_closing {
        let Some(replacement) = replacement else {
            return root_xml.to_string();
        };
        let body = root.body.trim_end();
        let body = body.strip_suffix('/').unwrap_or(body).trim_end();
        let qualified = body.split_whitespace().next().unwrap_or("");
        return format!("<{body}>{replacement}</{qualified}>");
    }
    let close_start = root_xml
        .rfind("</")
        .unwrap_or(root_xml.len());
    if let Some((start, end)) = find_child_range(root_xml, target) {
        let mut out = String::with_capacity(root_xml.len() + 64);
        out.push_str(&root_xml[..start]);
        if let Some(replacement) = replacement {
            out.push_str(&replacement);
        }
        out.push_str(&root_xml[end..]);
        return out;
    }
    let Some(replacement) = replacement else {
        return root_xml.to_string();
    };
    let insert_at = close_start.max(root.end);
    let mut out = String::with_capacity(root_xml.len() + replacement.len());
    out.push_str(&root_xml[..insert_at]);
    out.push_str(&replacement);
    out.push_str(&root_xml[insert_at..]);
    out
}
