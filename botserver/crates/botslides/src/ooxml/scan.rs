//! One paragraph scan shared by text extraction and text patching (#2041).
//!
//! Extraction and patching must agree on what a paragraph is and where its text
//! runs live. When they disagree by a single `<a:p>` — an empty one, a table
//! cell, a paragraph with two runs — a patch lands in the wrong shape and the
//! saved deck is corrupted. Both sides therefore walk the XML with the same
//! code and the same rule: a paragraph counts only when it carries visible
//! text, and its runs are addressed by byte range.
//!
//! Since #3268 the scan also reports, per shape, the byte ranges of its
//! geometry (`a:off`/`a:ext`) and whether it lives inside a `p:grpSp`, so a
//! moved text box can be written back into the original package and a grouped
//! one can be refused instead of silently flattened.

use super::format::{scan_format, ShapeFormat};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paragraph {
    /// Unescaped concatenation of every `<a:t>` run in the paragraph.
    pub text: String,
    /// Byte ranges of the run *contents* (not the tags) inside the scanned XML.
    pub runs: Vec<(usize, usize)>,
    /// True when the paragraph contains an `a:fld` field. Its `a:t` text is a
    /// cached field value, not editable plain text.
    pub field: bool,
    /// Byte lengths of each run's unescaped text, in `runs` order. Their sum
    /// is `text.len()`; used to map a minimal edit onto one run.
    pub run_lengths: Vec<usize>,
    /// Byte range of the whole `<a:p …>…</a:p>` element.
    pub start: usize,
    pub end: usize,
}

/// The rectangle of one shape, as the package holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShapeGeometry {
    /// Byte ranges of the `x` and `y` attribute *values* of `<a:off>`.
    pub off: ((usize, usize), (usize, usize)),
    /// Byte ranges of the `cx` and `cy` attribute *values* of `<a:ext>`.
    pub ext: ((usize, usize), (usize, usize)),
    /// The current rectangle in EMU: x, y, cx, cy.
    pub emu: (i64, i64, i64, i64),
}

/// One `<p:sp>` of a slide, in document order.
///
/// `PartialEq` only: the scanned formatting carries floating point sizes.
#[derive(Debug, Clone, PartialEq)]
pub struct Shape {
    pub start: usize,
    pub end: usize,
    /// Import turns this shape into a text element (visible text, or an
    /// explicit `txBox="1"` box); otherwise it becomes a plain shape element.
    pub text_shape: bool,
    /// Visible paragraphs, in document order — the model's alignment unit.
    pub paragraphs: Vec<Paragraph>,
    /// `None` when the shape has no readable `a:xfrm`; geometry is then left
    /// untouched instead of being guessed.
    pub geometry: Option<ShapeGeometry>,
    /// Nested inside a `p:grpSp`: its offsets are group coordinates, so a
    /// model rectangle must not be written here (#3268).
    pub grouped: bool,
    /// First `p:ph` placeholder type of the shape. `None` when the shape is not
    /// a placeholder at all; `Some("")` is a body placeholder with no explicit
    /// type. Notes pages use it to tell speaker text from the generated slide
    /// image / slide number placeholders (#3268).
    pub placeholder: Option<String>,
    /// Run and paragraph formatting of the shape, with the byte ranges a
    /// formatting patch rewrites (#3268).
    pub format: ShapeFormat,
    /// Authored rotation in degrees (`a:xfrm/@rot`), for change detection.
    pub rotation: f64,
    /// Nonvisual shape id (`p:cNvPr/@id`) when present (#4260).
    pub id: Option<u32>,
}

/// Every paragraph of a slide (or of a shape fragment) in document order.
pub fn paragraphs(xml: &str) -> Vec<Paragraph> {
    paragraphs_between(xml, 0, xml.len())
}

/// Pictures (`p:pic`) of a slide: content the shape scan does not model, so a
/// picture added by the editor makes the patch refuse instead of dropping it.
pub fn count_pictures(xml: &str) -> usize {
    if let Ok(document) = super::xml::Document::parse(xml) {
        return document
            .elements
            .iter()
            .filter(|element| {
                super::xml::element_matches(element, "pic", super::xml::PRESENTATION_NS)
            })
            .count();
    }
    block_ranges(xml, "<p:pic", "</p:pic>").len()
}

/// Chart references (`c:chart`) of a slide, counted the same way.
pub fn count_charts(xml: &str) -> usize {
    if let Ok(document) = super::xml::Document::parse(xml) {
        return document
            .elements
            .iter()
            .filter(|element| {
                super::xml::element_matches(element, "chart", super::xml::CHART_NS)
            })
            .count();
    }
    xml.matches("<c:chart ").count()
}

/// Byte ranges of every shape (`p:sp`) in the XML, in document order.
///
/// Import and the text patch both walk these blocks, so the model and the
/// package can never disagree about which shape a paragraph belongs to. A
/// plain `find("<p:sp")` would also match `p:spPr` and swallow the following
/// shapes into one fragment.
pub fn shape_blocks(xml: &str) -> Vec<(usize, usize)> {
    block_ranges(xml, "<p:sp", "</p:sp>")
}

/// Byte ranges of every block that opens with `open` and closes with `close`,
/// in document order. `find_open` rejects longer names sharing the prefix, so
/// `<p:spPr>` is not a shape and `<a:trPr>` is not a table row.
fn block_ranges(xml: &str, open: &str, close: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut cursor = 0;
    while let Some(start) = find_open(xml, cursor, open) {
        let Some(offset) = xml[start..].find(close) else {
            break;
        };
        let end = start + offset + close.len();
        out.push((start, end));
        cursor = end;
    }
    out
}

/// Every shape of a slide, with its visible paragraphs and its geometry.
pub fn scan_shapes(xml: &str) -> Vec<Shape> {
    shape_blocks(xml)
        .into_iter()
        .map(|(start, end)| {
            let block = &xml[start..end];
            let paragraphs: Vec<Paragraph> = paragraphs_between(xml, start, end)
                .into_iter()
                .filter(|paragraph| !paragraph.text.trim().is_empty())
                .collect();
            let text_shape = !paragraphs.is_empty() || block.contains("txBox=\"1\"");
            Shape {
                start,
                end,
                text_shape,
                paragraphs,
                geometry: shape_geometry(xml, start, end),
                grouped: group_depth_before(xml, start) > 0,
                placeholder: placeholder_type(block),
                format: scan_format(xml, start, end),
                rotation: shape_rotation(block),
                id: shape_id(block),
            }
        })
        .collect()
}

fn shape_id(block: &str) -> Option<u32> {
    super::xml::Document::parse(block)
        .ok()
        .and_then(|document| {
            document
                .elements
                .iter()
                .find(|element| element.local == "cNvPr")
                .and_then(|element| super::xml::attr_unprefixed(element, "id"))
                .and_then(|value| value.trim().parse::<u32>().ok())
        })
}

fn shape_rotation(block: &str) -> f64 {
    // A `p:sp` carries `a:xfrm`; a picture / table / chart graphic frame
    // carries `p:xfrm` (or `a:xfrm` for the picture's own `p:spPr`).
    let open = match (find_open(block, 0, "<a:xfrm"), find_open(block, 0, "<p:xfrm")) {
        (Some(a), Some(p)) => Some(a.min(p)),
        (Some(a), None) => Some(a),
        (None, Some(p)) => Some(p),
        (None, None) => None,
    };
    let Some(start) = open else {
        return 0.0;
    };
    let Some(tag_end) = block[start..].find('>') else {
        return 0.0;
    };
    attribute_text(&block[start..start + tag_end + 1], "rot")
        .and_then(|value| value.trim().parse::<f64>().ok())
        .filter(|value| value.is_finite())
        .map(|value| value / 60_000.0)
        .unwrap_or(0.0)
}

pub(super) fn xfrm_rotation(block: &str) -> f64 {
    shape_rotation(block)
}

/// Authored rotation of every picture (`p:pic`) in a slide, in document order.
pub fn scan_picture_rotations(xml: &str) -> Vec<f64> {
    block_ranges(xml, "<p:pic", "</p:pic>")
        .into_iter()
        .map(|(start, end)| shape_rotation(&xml[start..end]))
        .collect()
}

/// Authored rotation of every chart frame (`p:graphicFrame` with `c:chart`) in
/// a slide, in document order.
pub fn scan_chart_rotations(xml: &str) -> Vec<f64> {
    block_ranges(xml, "<p:graphicFrame", "</p:graphicFrame>")
        .into_iter()
        .map(|(start, end)| &xml[start..end])
        .filter(|block| block.contains("<c:chart"))
        .map(shape_rotation)
        .collect()
}

/// Authored frames of every picture (`p:pic`) in a slide, in document order.
pub fn scan_picture_frames(xml: &str) -> Vec<crate::ooxml::GeometryPx> {
    let mut frames = Vec::new();
    for (start, end) in block_ranges(xml, "<p:pic", "</p:pic>") {
        let block = &xml[start..end];
        let Some(x) = picture_coord(block, "<a:off", "x") else {
            continue;
        };
        let Some(y) = picture_coord(block, "<a:off", "y") else {
            continue;
        };
        let Some(cx) = picture_coord(block, "<a:ext", "cx") else {
            continue;
        };
        let Some(cy) = picture_coord(block, "<a:ext", "cy") else {
            continue;
        };
        frames.push(crate::ooxml::GeometryPx {
            x: x / crate::ooxml::EMU_PER_PX,
            y: y / crate::ooxml::EMU_PER_PX,
            width: extent_px(cx),
            height: extent_px(cy),
        });
    }
    frames
}

/// One `a:off`/`a:ext` coordinate of a picture, in raw EMU. Callers convert
/// offsets to pixels and extents through `extent_px` once, never twice.
fn picture_coord(block: &str, tag: &str, attr: &str) -> Option<f64> {
    let start = find_open(block, 0, tag)?;
    let tag_end = block[start..].find('>')?;
    let value = attribute_text(&block[start..start + tag_end + 1], attr)?
        .trim()
        .parse::<f64>()
        .ok()?;
    Some(value)
}

fn extent_px(emu: f64) -> f64 {
    let px = emu / crate::ooxml::EMU_PER_PX;
    if px > 0.0 {
        px
    } else {
        crate::ooxml::MIN_EXTENT_PX
    }
}

/// The visible paragraph texts, trimmed, in document order. Empty paragraphs
/// are formatting artifacts the editor model cannot represent, so they are
/// dropped here — and skipped by the patch for the same reason.
///
/// Only paragraphs inside shapes are returned: table cells, chart frames and
/// SmartArt are addressed by their own parts, so they are neither extracted
/// nor patched into the shape text the editor model holds.
pub fn paragraph_texts(xml: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (start, end) in shape_blocks(xml) {
        for paragraph in paragraphs_between(xml, start, end) {
            let text = paragraph.text.trim();
            if !text.is_empty() {
                out.push(text.to_string());
            }
        }
    }
    out
}

fn paragraphs_between(xml: &str, from: usize, to: usize) -> Vec<Paragraph> {
    let mut out = Vec::new();
    let mut cursor = from;
    while let Some(start) = find_open(xml, cursor, "<a:p") {
        if start >= to {
            break;
        }
        let Some(close) = xml[start..].find("</a:p>") else {
            break;
        };
        let end = start + close + "</a:p>".len();
        out.push(scan_paragraph(xml, start, end));
        cursor = end;
    }
    out
}

/// Finds an opening tag, rejecting longer names that share the prefix
/// (`<a:pPr>` and `<a:pic>` are not paragraphs, `<a:tbl>`/`<a:tc>` are not
/// text runs).
pub fn find_open(xml: &str, from: usize, tag: &str) -> Option<usize> {
    let mut cursor = from;
    while let Some(offset) = xml[cursor..].find(tag) {
        let start = cursor + offset;
        let after = start + tag.len();
        match xml[after..].chars().next() {
            Some('>') | Some(' ') | Some('\t') | Some('\n') | Some('\r') => return Some(start),
            _ => cursor = after,
        }
    }
    None
}

fn scan_paragraph(xml: &str, start: usize, end: usize) -> Paragraph {
    let body = &xml[start..end];
    let mut runs = Vec::new();
    let mut run_lengths = Vec::new();
    let mut text = String::new();
    let mut cursor = 0;

    while let Some(run) = find_open(body, cursor, "<a:t") {
        let Some(open_end) = body[run..].find('>') else {
            break;
        };
        let content_start = run + open_end + 1;
        let Some(close) = body[content_start..].find("</a:t>") else {
            break;
        };
        let content_end = content_start + close;

        runs.push((start + content_start, start + content_end));
        let unescaped = unescape_xml(&body[content_start..content_end]);
        run_lengths.push(unescaped.len());
        text.push_str(&unescaped);
        cursor = content_end + "</a:t>".len();
    }

    Paragraph {
        text,
        runs,
        field: find_open(body, 0, "<a:fld").is_some(),
        run_lengths,
        start,
        end,
    }
}

/// The first repeated `p:cNvPr/@id` in a slide part, or `None` when every id
/// is unique. Shape identity is scoped to one slide, so a duplicate makes an
/// edit target ambiguous.
pub fn duplicate_shape_id(xml: &str) -> Option<u32> {
    let document = super::xml::Document::parse(xml).ok()?;
    let mut seen = std::collections::HashSet::new();
    for element in &document.elements {
        if element.local != "cNvPr" {
            continue;
        }
        let Some(id) = super::xml::attr_unprefixed(element, "id")
            .or_else(|| super::xml::attr_any_local(element, "id"))
            .and_then(|value| value.trim().parse::<u32>().ok())
        else {
            continue;
        };
        if !seen.insert(id) {
            return Some(id);
        }
    }
    None
}

/// True when `p:grpSp` open/close tags do not nest cleanly, so group
/// membership cannot be trusted for an edit.
pub fn group_nesting_unresolved(xml: &str) -> bool {
    let mut depth: usize = 0;
    let mut cursor = 0usize;
    loop {
        let next_open = find_open(xml, cursor, "<p:grpSp");
        let next_close = xml[cursor..]
            .find("</p:grpSp>")
            .map(|offset| cursor + offset);
        match (next_open, next_close) {
            (Some(open), close) if open < close.unwrap_or(usize::MAX) => {
                depth = depth.saturating_add(1);
                cursor = open + "<p:grpSp".len();
            }
            (_, Some(close)) => {
                if depth == 0 {
                    return true;
                }
                depth -= 1;
                cursor = close + "</p:grpSp>".len();
            }
            _ => break,
        }
    }
    depth != 0
}

/// The rectangle of a shape block, addressed by the byte ranges of the four
/// numbers that carry it, so a patch rewrites only `x`, `y`, `cx` and `cy`.
fn shape_geometry(xml: &str, start: usize, end: usize) -> Option<ShapeGeometry> {
    let block = &xml[start..end];
    let xfrm = find_open(block, 0, "<a:xfrm")?;
    let xfrm_close = block[xfrm..].find("</a:xfrm>")? + xfrm;
    let xfrm_xml = &block[xfrm..xfrm_close];
    let off = find_open(xfrm_xml, 0, "<a:off")?;
    let ext = find_open(xfrm_xml, 0, "<a:ext")?;
    let off_x = attribute_value_range(xfrm_xml, off, "x")?;
    let off_y = attribute_value_range(xfrm_xml, off, "y")?;
    let ext_cx = attribute_value_range(xfrm_xml, ext, "cx")?;
    let ext_cy = attribute_value_range(xfrm_xml, ext, "cy")?;

    let shift = |range: (usize, usize)| (start + xfrm + range.0, start + xfrm + range.1);
    let x = parse_emu(xfrm_xml, off_x)?;
    let y = parse_emu(xfrm_xml, off_y)?;
    let cx = parse_emu(xfrm_xml, ext_cx)?;
    let cy = parse_emu(xfrm_xml, ext_cy)?;

    Some(ShapeGeometry {
        off: (shift(off_x), shift(off_y)),
        ext: (shift(ext_cx), shift(ext_cy)),
        emu: (x, y, cx, cy),
    })
}

/// Byte range of an attribute value inside the opening tag that starts at
/// `tag_start`. `None` when the tag does not carry the attribute.
pub(crate) fn attribute_value_range(
    xml: &str,
    tag_start: usize,
    name: &str,
) -> Option<(usize, usize)> {
    let tag_end = xml[tag_start..].find('>')? + tag_start;
    let tag = &xml[tag_start..tag_end];
    let needle = format!("{name}=\"");
    // `tag.find` is relative to the opening tag; every range this module
    // reports is absolute, so the tag's own offset goes back in.
    let value_start = tag.find(&needle)? + needle.len() + tag_start;
    let value_end = xml[value_start..tag_end].find('"')? + value_start;
    Some((value_start, value_end))
}

/// The `type` attribute of the shape's first `p:ph`, or `None` when the shape
/// carries no placeholder element.
fn placeholder_type(block: &str) -> Option<String> {
    let start = find_open(block, 0, "<p:ph")?;
    let tag_end = block[start..].find('>')? + start;
    attribute_text(&block[start..tag_end], "type")
}

/// Value of an attribute inside one opening tag, or `None` when it is absent.
pub fn attribute_text(tag: &str, name: &str) -> Option<String> {
    let needle = format!("{name}=\"");
    let start = tag.find(&needle)? + needle.len();
    let end = tag[start..].find('"')? + start;
    Some(tag[start..end].to_string())
}

fn parse_emu(xml: &str, range: (usize, usize)) -> Option<i64> {
    xml.get(range.0..range.1)?.trim().parse::<i64>().ok()
}

/// How many `p:grpSp` blocks are open at `position`.
///
/// Only used to decide whether a shape's offsets are slide coordinates or
/// group coordinates; a malformed package simply reads as ungrouped.
fn group_depth_before(xml: &str, position: usize) -> usize {
    let mut depth: usize = 0;
    let mut cursor = 0;
    while cursor < position {
        let next_open = find_open(xml, cursor, "<p:grpSp");
        let next_close = xml[cursor..]
            .find("</p:grpSp>")
            .map(|offset| cursor + offset);
        match (next_open, next_close) {
            (Some(open), close) if open < close.unwrap_or(usize::MAX) => {
                if open >= position {
                    break;
                }
                depth = depth.saturating_add(1);
                cursor = open + "<p:grpSp".len();
            }
            (_, Some(close)) => {
                if close >= position {
                    break;
                }
                depth = depth.saturating_sub(1);
                cursor = close + "</p:grpSp>".len();
            }
            _ => break,
        }
    }
    depth
}

pub fn unescape_xml(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

pub fn escape_xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}
