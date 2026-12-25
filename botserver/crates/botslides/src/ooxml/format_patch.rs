//! Rendering half of the formatting patch (#3268): the splices that rewrite an
//! `a:rPr`/`a:pPr` element from the canvas formatting, keeping every attribute
//! and child the model does not carry byte-identical.

use super::format::{
    block_ranges, changed_fields, normalize_color, ooxml_align, Changed, FormatEdit, ShapeFormat,
};
use super::plan::{FillEdit, TextFormat};
use super::scan::{escape_xml, find_open, find_open_tag, Shape};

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
        if changed.align || changed.rtl || changed.bullet {
            match paragraph.ppr {
                Some((start, end)) => {
                    if let Some(current) = xml.get(start..end) {
                        let replacement = render_ppr(Some(current), desired, changed);
                        if replacement.as_str() != current {
                            edits.push(FormatEdit {
                                start,
                                end,
                                replacement,
                            });
                        }
                    }
                }
                None => {
                    let replacement = render_ppr(None, desired, changed);
                    if !replacement.is_empty() {
                        edits.push(FormatEdit {
                            start: paragraph.insert_at,
                            end: paragraph.insert_at,
                            replacement,
                        });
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
    if changed.rtl {
        if let Some(body_pr) = &format.body_pr {
            if let Some(current) = xml.get(body_pr.open.0..body_pr.open.1) {
                let value = if desired.rtl == Some(true) { "1" } else { "0" };
                let self_closing = current.ends_with("/>");
                let attrs = set_attr(strip_tag_end(current), "rtlCol", Some(value));
                let replacement = if self_closing {
                    format!("{attrs}/>")
                } else {
                    format!("{attrs}>")
                };
                if replacement.as_str() != current {
                    edits.push(FormatEdit {
                        start: body_pr.open.0,
                        end: body_pr.open.1,
                        replacement,
                    });
                }
            }
        }
    }
    edits
}

/// Plans the `p:spPr` fill edit for one shape (#4194). Only the fill child of
/// the target shape changes; siblings, geometry, outline and effects stay
/// byte-identical. Shapes with no `p:spPr` cannot receive a fill safely and are
/// refused with the typed warning instead of pretending the colour was saved.
pub fn plan_shape_fill(
    xml: &str,
    shape: &Shape,
    fill: &FillEdit,
) -> Result<Option<FormatEdit>, String> {
    let (open_end, close_start, self_closing) =
        shape_properties_span(xml, shape.start, shape.end)
            .ok_or_else(|| "shape has no writable p:spPr".to_string())?;
    let rendered = render_fill(fill);
    if self_closing {
        let slash = open_end
            .checked_sub(2)
            .filter(|slash| xml.get(*slash..open_end) == Some("/>"))
            .ok_or_else(|| "shape p:spPr is not a valid self-closing element".to_string())?;
        return Ok(Some(FormatEdit {
            start: slash,
            end: open_end,
            replacement: format!(">{rendered}</p:spPr>"),
        }));
    }
    if let Some((start, end)) = find_existing_fill(xml, open_end, close_start) {
        return Ok(Some(FormatEdit {
            start,
            end,
            replacement: rendered,
        }));
    }
    let at = fill_insert_position(xml, open_end, close_start);
    Ok(Some(FormatEdit {
        start: at,
        end: at,
        replacement: rendered,
    }))
}

fn shape_properties_span(
    xml: &str,
    shape_start: usize,
    shape_end: usize,
) -> Option<(usize, usize, bool)> {
    let open = find_open_tag(xml, shape_start, "<p:spPr")?;
    if open >= shape_end {
        return None;
    }
    let tag_end = xml.get(open..shape_end)?.find('>')?.saturating_add(open);
    let open_end = tag_end.saturating_add(1);
    if xml.get(open..=tag_end)?.ends_with("/>") {
        return Some((open_end, open_end, true));
    }
    let close_start = xml
        .get(open_end..shape_end)?
        .find("</p:spPr>")?
        .saturating_add(open_end);
    Some((open_end, close_start, false))
}

const FILL_ELEMENTS: [(&str, &str); 6] = [
    ("<a:noFill", "</a:noFill>"),
    ("<a:solidFill", "</a:solidFill>"),
    ("<a:gradFill", "</a:gradFill>"),
    ("<a:blipFill", "</a:blipFill>"),
    ("<a:pattFill", "</a:pattFill>"),
    ("<a:grpFill", "</a:grpFill>"),
];

fn find_existing_fill(xml: &str, from: usize, to: usize) -> Option<(usize, usize)> {
    let skip = skipped_shape_children(xml, from, to);
    let mut cursor = from;
    while cursor < to {
        let mut earliest: Option<(usize, &'static str, &'static str)> = None;
        for (open, close) in FILL_ELEMENTS {
            if let Some(start) = find_open_tag(xml, cursor, open) {
                if start < to && earliest.map_or(true, |(best, _, _)| start < best) {
                    earliest = Some((start, open, close));
                }
            }
        }
        let (start, open, close) = earliest?;
        if let Some((_, skip_end)) = skip
            .iter()
            .find(|(skip_start, skip_to)| start >= *skip_start && start < *skip_to)
        {
            if *skip_end <= cursor {
                break;
            }
            cursor = *skip_end;
            continue;
        }
        return element_span(xml, start, to, open, close);
    }
    None
}

fn skipped_shape_children(xml: &str, from: usize, to: usize) -> Vec<(usize, usize)> {
    let mut ranges = Vec::new();
    for (open, close) in [("<a:ln", "</a:ln>"), ("<a:extLst", "</a:extLst>")] {
        let mut cursor = from;
        while let Some((start, end)) = element_span(xml, cursor, to, open, close) {
            if end <= cursor {
                break;
            }
            ranges.push((start, end));
            cursor = end;
        }
    }
    ranges
}

fn element_span(xml: &str, from: usize, to: usize, open: &str, close: &str) -> Option<(usize, usize)> {
    let start = find_open_tag(xml, from, open)?;
    if start >= to {
        return None;
    }
    let tag_end = xml.get(start..to)?.find('>')?.saturating_add(start);
    if xml.get(start..=tag_end)?.ends_with("/>") {
        return Some((start, tag_end.saturating_add(1)));
    }
    let end = xml
        .get(tag_end..to)?
        .find(close)?
        .saturating_add(tag_end)
        .saturating_add(close.len());
    if end > to {
        return None;
    }
    Some((start, end))
}

fn fill_insert_position(xml: &str, from: usize, to: usize) -> usize {
    [
        "<a:ln",
        "<a:effectLst",
        "<a:effectDag",
        "<a:scene3d",
        "<a:sp3d",
        "<a:extLst",
    ]
    .iter()
    .filter_map(|tag| find_open_tag(xml, from, tag))
    .filter(|at| *at < to)
    .min()
    .unwrap_or(to)
}

fn render_fill(fill: &FillEdit) -> String {
    match fill {
        FillEdit::None => "<a:noFill/>".to_string(),
        FillEdit::Solid { color, opacity } => {
            let hex = normalize_color(color)
                .unwrap_or_else(|| "000000".to_string())
                .to_ascii_uppercase();
            let alpha = opacity
                .filter(|value| value.is_finite())
                .map(|value| value.clamp(0.0, 1.0))
                .map(|value| {
                    format!(
                        "<a:alpha val=\"{}\"/>",
                        (value * 100_000.0).round() as i64
                    )
                });
            match alpha {
                Some(alpha) => format!(
                    "<a:solidFill><a:srgbClr val=\"{hex}\">{alpha}</a:srgbClr></a:solidFill>"
                ),
                None => format!(
                    "<a:solidFill><a:srgbClr val=\"{hex}\"/></a:solidFill>"
                ),
            }
        }
    }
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

fn render_ppr(current: Option<&str>, desired: &TextFormat, changed: Changed) -> String {
    let align = desired.align.as_deref().and_then(ooxml_align);
    let (open, inner) = match current {
        Some(element) => match split_element(element, "</a:pPr>") {
            Some((open, inner)) => (open, inner),
            None => return element.to_string(),
        },
        None => ("<a:pPr>", ""),
    };
    let mut attrs = strip_tag_end(open).to_string();
    let mut inner = inner.to_string();
    if changed.align {
        attrs = set_attr(&attrs, "algn", align);
    }
    if changed.rtl {
        let rtl = if desired.rtl == Some(true) { Some("1") } else { None };
        attrs = set_attr(&attrs, "rtl", rtl);
    }
    if changed.bullet {
        inner = apply_bullet(&inner, desired.bullet.as_deref());
    }
    let empty_inner = inner.is_empty();
    if empty_inner {
        if attrs.as_str() == "<a:pPr" {
            String::new()
        } else {
            format!("{attrs}/>")
        }
    } else {
        format!("{attrs}>{inner}</a:pPr>")
    }
}

const BULLET_ELEMENTS: [&str; 11] = [
    "<a:buClrTx",
    "<a:buClr",
    "<a:buSzTx",
    "<a:buSzPct",
    "<a:buSzPts",
    "<a:buFontTx",
    "<a:buFont",
    "<a:buNone",
    "<a:buAutoNum",
    "<a:buChar",
    "<a:buBlip",
];

fn apply_bullet(inner: &str, bullet: Option<&str>) -> String {
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    for tag in BULLET_ELEMENTS {
        let close = format!("</{}>", &tag[1..]);
        let mut cursor = 0usize;
        while let Some(start) = find_open_tag(inner, cursor, tag) {
            let Some(offset) = inner.get(start..).and_then(|rest| rest.find('>')) else {
                break;
            };
            let tag_end = start.saturating_add(offset);
            let end = if inner
                .get(start..=tag_end)
                .is_some_and(|element| element.ends_with("/>"))
            {
                tag_end.saturating_add(1)
            } else {
                inner
                    .get(tag_end..)
                    .and_then(|rest| rest.find(&close))
                    .map(|offset| tag_end.saturating_add(offset).saturating_add(close.len()))
                    .unwrap_or_else(|| tag_end.saturating_add(1))
            };
            if end <= start {
                break;
            }
            ranges.push((start, end));
            cursor = end;
        }
    }
    ranges.sort_by(|left, right| right.0.cmp(&left.0).then(right.1.cmp(&left.1)));
    let mut stripped = inner.to_string();
    for (start, end) in ranges {
        if start < stripped.len() && end <= stripped.len() && start < end {
            stripped.replace_range(start..end, "");
        }
    }
    let rendered = match bullet.filter(|value| !value.is_empty()) {
        Some("auto") => "<a:buAutoNum type=\"arabicPeriod\"/>".to_string(),
        Some(glyph) => format!(
            "<a:buFont typeface=\"Arial\"/><a:buChar char=\"{}\"/>",
            escape_xml(glyph)
        ),
        None => "<a:buNone/>".to_string(),
    };
    let at = ["<a:tabLst", "<a:defRPr", "<a:extLst"]
        .iter()
        .filter_map(|tag| find_open(&stripped, 0, tag))
        .min()
        .unwrap_or(stripped.len());
    stripped.insert_str(at, &rendered);
    stripped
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
