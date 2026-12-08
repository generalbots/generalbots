//! Rendering half of the formatting patch (#3268): the splices that rewrite an
//! `a:rPr`/`a:pPr` element from the canvas formatting, keeping every attribute
//! and child the model does not carry byte-identical.

use super::format::{
    block_ranges, changed_fields, ooxml_align, Changed, FormatEdit, ShapeFormat,
};
use super::plan::TextFormat;
use super::scan::{escape_xml, find_open};

pub fn plan_shape_format(
    xml: &str,
    format: &ShapeFormat,
    desired: &TextFormat,
) -> Vec<FormatEdit> {
    let baseline = format.baseline();
    let changed = changed_fields(&baseline, desired);
    if !changed.any() {
        return Vec::new();
    }
    let mut edits = Vec::new();
    for paragraph in &format.paragraphs {
        if changed.align {
            let align = desired.align.as_deref().and_then(ooxml_align);
            if align.is_some() || desired.align.is_none() {
                match paragraph.ppr {
                    Some((start, end)) => {
                        if let Some(current) = xml.get(start..end) {
                            edits.push(FormatEdit {
                                start,
                                end,
                                replacement: render_ppr(Some(current), align),
                            });
                        }
                    }
                    None => {
                        if let Some(align) = align {
                            edits.push(FormatEdit {
                                start: paragraph.insert_at,
                                end: paragraph.insert_at,
                                replacement: format!("<a:pPr algn=\"{align}\"/>"),
                            });
                        }
                    }
                }
            }
        }
        if !changed.any_run() {
            continue;
        }
        for run in &paragraph.runs {
            match run.element {
                Some((start, end)) => {
                    if let Some(current) = xml.get(start..end) {
                        edits.push(FormatEdit {
                            start,
                            end,
                            replacement: render_rpr(Some(current), desired, changed),
                        });
                    }
                }
                None => edits.push(FormatEdit {
                    start: run.insert_at,
                    end: run.insert_at,
                    replacement: render_rpr(None, desired, changed),
                }),
            }
        }
    }
    edits
}

fn render_rpr(current: Option<&str>, desired: &TextFormat, changed: Changed) -> String {
    let (base_attrs, base_inner) = match current {
        Some(element) => match split_element(element, "</a:rPr>") {
            Some((open, inner)) => (strip_tag_end(open).to_string(), inner.to_string()),
            None => ("<a:rPr".to_string(), String::new()),
        },
        None => ("<a:rPr lang=\"en-US\"".to_string(), String::new()),
    };
    let mut attrs = base_attrs;
    if changed.bold {
        attrs = set_attr(&attrs, "b", desired.bold.map(flag_value));
    }
    if changed.italic {
        attrs = set_attr(&attrs, "i", desired.italic.map(flag_value));
    }
    if changed.size {
        let size = desired
            .size_px
            .map(|pixels| format!("{}", (pixels * 75.0).round() as i64));
        attrs = set_attr(&attrs, "sz", size.as_deref());
    }
    let mut inner = base_inner;
    if changed.color {
        let fill = desired.color.as_deref().map(|color| {
            format!(
                "<a:solidFill><a:srgbClr val=\"{}\"/></a:solidFill>",
                color.to_ascii_uppercase()
            )
        });
        let skip = block_ranges(&inner, "<a:ln", "</a:ln>");
        inner = set_child(&inner, "a:solidFill", fill, &skip);
    }
    if changed.font {
        let latin = desired
            .font
            .as_deref()
            .filter(|font| !font.trim().is_empty())
            .map(|font| format!("<a:latin typeface=\"{}\"/>", escape_xml(font)));
        inner = set_child(&inner, "a:latin", latin, &[]);
    }
    format!("{attrs}>{inner}</a:rPr>")
}

fn flag_value(value: bool) -> &'static str {
    if value {
        "1"
    } else {
        "0"
    }
}

fn render_ppr(current: Option<&str>, align: Option<&'static str>) -> String {
    let Some(element) = current else {
        return match align {
            Some(value) => format!("<a:pPr algn=\"{value}\"/>"),
            None => String::new(),
        };
    };
    let Some((open, inner)) = split_element(element, "</a:pPr>") else {
        return element.to_string();
    };
    let attrs = set_attr(strip_tag_end(open), "algn", align);
    format!("{attrs}>{inner}</a:pPr>")
}

/// Replaces (or inserts, or removes) one attribute of an opening tag that the
/// final `>`/`/>` has already been stripped from.
fn set_attr(element: &str, name: &str, value: Option<&str>) -> String {
    let needle = format!("{name}=\"");
    let mut cursor = 0;
    let mut found = None;
    while let Some(offset) = element.get(cursor..).and_then(|rest| rest.find(&needle)) {
        let at = cursor.saturating_add(offset);
        let preceded_by_space = at > 0
            && element
                .as_bytes()
                .get(at - 1)
                .is_some_and(|byte| byte.is_ascii_whitespace());
        if preceded_by_space {
            found = Some(at);
            break;
        }
        cursor = at.saturating_add(needle.len());
    }
    let Some(at) = found else {
        return match value {
            Some(value) => format!("{element} {name}=\"{value}\""),
            None => element.to_string(),
        };
    };
    let value_start = at.saturating_add(needle.len());
    let Some(value_end) = element
        .get(value_start..)
        .and_then(|rest| rest.find('"'))
        .map(|offset| value_start.saturating_add(offset))
    else {
        return element.to_string();
    };
    match value {
        Some(value) => format!(
            "{}{}{}",
            &element[..value_start],
            value,
            &element[value_end..]
        ),
        None => format!("{}{}", &element[..at - 1], &element[value_end + 1..]),
    }
}

/// Replaces or removes one child element inside a fragment, inserting the
/// replacement at the schema position (`a:solidFill` before `a:latin`, and both
/// before `a:ea`/`a:cs`/the hyperlink/extension tail) when it is missing.
fn set_child(
    inner: &str,
    tag: &str,
    replacement: Option<String>,
    skip: &[(usize, usize)],
) -> String {
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    if let Some((start, end)) = element_range_skipping(inner, &open, &close, skip) {
        return match replacement {
            Some(rendered) => format!("{}{}{}", &inner[..start], rendered, &inner[end..]),
            None => format!("{}{}", &inner[..start], &inner[end..]),
        };
    }
    match replacement {
        Some(rendered) => {
            let at = child_insert(inner);
            format!("{}{}{}", &inner[..at], rendered, &inner[at..])
        }
        None => inner.to_string(),
    }
}

fn child_insert(inner: &str) -> usize {
    [
        "<a:latin",
        "<a:ea",
        "<a:cs",
        "<a:sym",
        "<a:hlinkClick",
        "<a:hlinkMouseOver",
        "<a:extLst",
    ]
    .iter()
    .filter_map(|tag| find_open(inner, 0, tag))
    .min()
    .unwrap_or(inner.len())
}

fn split_element<'a>(element: &'a str, close: &str) -> Option<(&'a str, &'a str)> {
    let open_end = element.find('>')?.saturating_add(1);
    let open = element.get(..open_end)?;
    if open.ends_with("/>") {
        return Some((open, ""));
    }
    let close_start = element.len().checked_sub(close.len())?;
    if close_start < open_end || element.get(close_start..)? != close {
        return None;
    }
    Some((open, element.get(open_end..close_start)?))
}

fn strip_tag_end(open: &str) -> &str {
    if let Some(stripped) = open.strip_suffix("/>") {
        stripped
    } else if let Some(stripped) = open.strip_suffix('>') {
        stripped
    } else {
        open
    }
}

fn element_range_skipping(
    xml: &str,
    open: &str,
    close: &str,
    skip: &[(usize, usize)],
) -> Option<(usize, usize)> {
    let mut cursor = 0;
    while let Some(start) = find_open(xml, cursor, open) {
        if skip.iter().any(|(from, to)| start >= *from && start < *to) {
            cursor = start.saturating_add(open.len());
            continue;
        }
        let tag_end = xml.get(start..)?.find('>')?;
        let tag_end = start.saturating_add(tag_end);
        if xml.get(start..=tag_end).is_some_and(|tag| tag.ends_with("/>")) {
            return Some((start, tag_end.saturating_add(1)));
        }
        let close_at = xml.get(tag_end..)?.find(close)?;
        return Some((
            start,
            tag_end.saturating_add(close_at).saturating_add(close.len()),
        ));
    }
    None
}
