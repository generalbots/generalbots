use base64::Engine;
use botcore::{ImportSize, WorkClass};
use std::collections::HashMap;
use std::io::{Cursor, Read};
use zip::ZipArchive;

use crate::ooxml::paragraph_texts;
use crate::ooxml::plan::EMU_PER_PX;
use crate::types::{
    ElementContent, ElementStyle, Presentation, Slide, SlideBackground, SlideElement,
    TextParagraph, TextRun,
};

use super::geometry::shape_type_from_preset;
use super::paint::{attr_value, frame, shape_fill, FillColor, Frame, ShapePaint, ThemeColors};

/// The fill of a shape whose fill cannot be resolved (#3812). Only data the
/// importer cannot express (a gradient, or a scheme colour with no theme part)
/// gets this value; an authored solid fill is never replaced.
const FALLBACK_FILL: &str = "#cccccc";

/// Parse a `.pptx` into the internal model (text boxes, shapes and images).
///
/// The model has to line up with the package: slides come in presentation
/// order and every text element carries the same paragraphs the preserving
/// scan sees, because a save writes the model back into those very parts
/// (#2041). Any divergence here turns an untouched save into a rebuild.
pub fn load_pptx(bytes: &[u8]) -> Result<Presentation, String> {
    let reader = Cursor::new(bytes);
    let mut archive = ZipArchive::new(reader).map_err(|e| format!("open pptx: {e}"))?;

    let slide_order = crate::pptx::order::slide_order(bytes)?;

    // #2530 — shared pure budget gate, applied before any slide part is read
    // into a String. The slide count is available cheaply from the presentation
    // order, so both dimensions are known before the heap-heavy loop below.
    let budget = crate::handlers::admission::import_budget(WorkClass::SlidesImport);
    if let Err(error) = budget.check(ImportSize {
        bytes: bytes.len() as u64,
        pages: slide_order.len() as u64,
        ..ImportSize::default()
    }) {
        return Err(error.message());
    }

    // #4198 — the package's own theme and inheritance chain (layout/master)
    // drive imported page colours, placeholder geometry and typography.
    let master_chain = super::master::MasterChain::load(bytes).ok();
    let theme = master_chain
        .as_ref()
        .and_then(super::master::MasterChain::presentation_theme)
        .unwrap_or_else(crate::utils::create_default_theme);
    // #3812 — a themed fill (`a:schemeClr`) is only a slot name; the colour
    // lives in the deck's own theme part, so read it once for every slide.
    let source_theme = ThemeColors::load(&mut archive);
    let mut slides = Vec::new();
    for slide_ref in slide_order {
        let name = slide_ref.part.as_str();
        let mut content = String::new();
        {
            let mut file = archive
                .by_name(name)
                .map_err(|e| format!("open {name}: {e}"))?;
            file.read_to_string(&mut content)
                .map_err(|e| format!("read {name}: {e}"))?;
        }
        let rels = slide_rels(&mut archive, name);
        slides.push(parse_slide_xml(
            name,
            slide_ref.key(),
            &content,
            &mut archive,
            &rels,
            &source_theme,
            master_chain.as_ref(),
        ));
    }

    let sections = crate::pptx::order::slide_sections(bytes)?;
    let slide_size = read_slide_size(&mut archive);
    Ok(Presentation {
        id: uuid::Uuid::new_v4().to_string(),
        name: "Imported Presentation".to_string(),
        owner_id: String::new(),
        slides,
        theme,
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
        source_bucket: None,
        source_path: None,
        slide_size,
        // #3718 — keep the source package label with the model.
        classification: botsecurity_core::artifact_classification::read_ooxml_classification(bytes)
            .ok()
            .and_then(|classification| serde_json::to_value(classification).ok()),
        sections,
    })
}

/// #4192 — authored page size (`p:sldSz`) in editor pixels. A package with no
/// readable size keeps the default 16:9 model dimensions (None).
pub fn read_pptx_slide_size(bytes: &[u8]) -> Option<(f64, f64)> {
    let reader = Cursor::new(bytes);
    let mut archive = ZipArchive::new(reader).ok()?;
    read_slide_size(&mut archive).map(|size| (size.width, size.height))
}

fn read_slide_size(archive: &mut ZipArchive<Cursor<&[u8]>>) -> Option<crate::types::SlideSize> {
    let mut xml = String::new();
    archive
        .by_name("ppt/presentation.xml")
        .ok()?
        .read_to_string(&mut xml)
        .ok()?;
    let document = crate::ooxml::xml::Document::parse(&xml).ok()?;
    let (root_id, _) = document.root_in_ns("presentation", crate::ooxml::xml::PRESENTATION_NS)?;
    let (_, size) = document.child_in_ns(root_id, "sldSz", crate::ooxml::xml::PRESENTATION_NS)?;
    let cx = crate::ooxml::xml::attr_unprefixed(size, "cx")?
        .trim()
        .parse::<f64>()
        .ok()?;
    let cy = crate::ooxml::xml::attr_unprefixed(size, "cy")?
        .trim()
        .parse::<f64>()
        .ok()?;
    let (width, height) = (cx / EMU_PER_PX, cy / EMU_PER_PX);
    if width.is_finite() && height.is_finite() && width > 0.0 && height > 0.0 {
        Some(crate::types::SlideSize::new(width, height))
    } else {
        None
    }
}

/// A 2D affine transform `p' = A * p + t` mapping group child coordinates
/// into slide coordinates (#4189). A child inside nested `p:grpSp` elements
/// accumulates every enclosing `a:xfrm` (off/ext/chOff/chExt, rotation and
/// flips) instead of being flattened to the origin.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Affine {
    a: f64,
    b: f64,
    c: f64,
    d: f64,
    tx: f64,
    ty: f64,
}

impl Affine {
    fn identity() -> Self {
        Self {
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: 1.0,
            tx: 0.0,
            ty: 0.0,
        }
    }

    fn is_identity(&self) -> bool {
        (self.a - 1.0).abs() < 1e-9
            && self.b.abs() < 1e-9
            && self.c.abs() < 1e-9
            && (self.d - 1.0).abs() < 1e-9
            && self.tx.abs() < 1e-9
            && self.ty.abs() < 1e-9
    }

    fn map_point(&self, x: f64, y: f64) -> (f64, f64) {
        (
            self.a * x + self.b * y + self.tx,
            self.c * x + self.d * y + self.ty,
        )
    }

    /// Compose `self` (parent -> slide) with `child` (child -> parent).
    fn compose(&self, child: &Self) -> Self {
        Self {
            a: self.a * child.a + self.b * child.c,
            b: self.a * child.b + self.b * child.d,
            c: self.c * child.a + self.d * child.c,
            d: self.c * child.b + self.d * child.d,
            tx: self.a * child.tx + self.b * child.ty + self.tx,
            ty: self.c * child.tx + self.d * child.ty + self.ty,
        }
    }
}

/// The affine mapping of one `p:grpSp` from its child coordinate space into
/// its parent coordinate space, read from its own `p:grpSpPr/a:xfrm`.
fn group_affine(group_xml: &str) -> Affine {
    let Some(props_start) = find_tag(group_xml, "<p:grpSpPr") else {
        return Affine::identity();
    };
    let rest = &group_xml[props_start..];
    let Some(open_end) = rest.find('>') else {
        return Affine::identity();
    };
    if rest[..=open_end].trim_end().ends_with("/>") {
        return Affine::identity();
    }
    let body = &rest[open_end + 1..];
    let end = body.find("</p:grpSpPr>").unwrap_or(body.len());
    let properties = &body[..end];
    let Some(xfrm_start) = find_tag(properties, "<a:xfrm") else {
        return Affine::identity();
    };
    let xfrm_rest = &properties[xfrm_start..];
    let Some(xfrm_open_end) = xfrm_rest.find('>') else {
        return Affine::identity();
    };
    let xfrm_tag = &xfrm_rest[..=xfrm_open_end];
    let xfrm_body = &xfrm_rest[xfrm_open_end + 1..];
    let attr_px = |tag: &str, name: &str| -> Option<f64> {
        let start = find_tag(xfrm_body, tag)?;
        let rest = &xfrm_body[start..];
        let open_end = rest.find('>')?;
        attr_value(&rest[..=open_end], name).and_then(|value| parse_emu_px(&value))
    };
    let (
        Some(off_x),
        Some(off_y),
        Some(ext_w),
        Some(ext_h),
        Some(ch_off_x),
        Some(ch_off_y),
        Some(ch_ext_w),
        Some(ch_ext_h),
    ) = (
        attr_px("<a:off", "x"),
        attr_px("<a:off", "y"),
        attr_px("<a:ext", "cx"),
        attr_px("<a:ext", "cy"),
        attr_px("<a:chOff", "x"),
        attr_px("<a:chOff", "y"),
        attr_px("<a:chExt", "cx"),
        attr_px("<a:chExt", "cy"),
    )
    else {
        return Affine::identity();
    };
    if !(ch_ext_w > 0.0
        && ch_ext_h > 0.0
        && ext_w.is_finite()
        && ext_h.is_finite()
        && ch_ext_w.is_finite()
        && ch_ext_h.is_finite())
    {
        return Affine::identity();
    }
    let flip_h = attr_value(xfrm_tag, "flipH")
        .is_some_and(|value| value.trim() == "1" || value.trim().eq_ignore_ascii_case("true"));
    let flip_v = attr_value(xfrm_tag, "flipV")
        .is_some_and(|value| value.trim() == "1" || value.trim().eq_ignore_ascii_case("true"));
    let rotation = attr_value(xfrm_tag, "rot")
        .and_then(|value| value.trim().parse::<f64>().ok())
        .filter(|value| value.is_finite())
        .map(|value| value / 60_000.0)
        .unwrap_or(0.0);
    let scale_x = ext_w / ch_ext_w;
    let scale_y = ext_h / ch_ext_h;
    let signed_x = if flip_h { -scale_x } else { scale_x };
    let signed_y = if flip_v { -scale_y } else { scale_y };
    let pre_tx = if flip_h {
        off_x + ext_w + scale_x * ch_off_x
    } else {
        off_x - scale_x * ch_off_x
    };
    let pre_ty = if flip_v {
        off_y + ext_h + scale_y * ch_off_y
    } else {
        off_y - scale_y * ch_off_y
    };
    let radians = rotation.to_radians();
    let (sin, cos) = radians.sin_cos();
    let center_x = off_x + ext_w / 2.0;
    let center_y = off_y + ext_h / 2.0;
    let rot_tx = center_x - (cos * center_x - sin * center_y);
    let rot_ty = center_y - (sin * center_x + cos * center_y);
    Affine {
        a: cos * signed_x,
        b: -sin * signed_y,
        c: sin * signed_x,
        d: cos * signed_y,
        tx: cos * pre_tx - sin * pre_ty + rot_tx,
        ty: sin * pre_tx + cos * pre_ty + rot_ty,
    }
}

fn normalize_rotation(angle: f64) -> f64 {
    let mut value = angle % 360.0;
    if value > 180.0 {
        value -= 360.0;
    }
    if value <= -180.0 {
        value += 360.0;
    }
    value
}

/// Compose the accumulated enclosing group transform into an element frame.
/// The element's center moves through the affine map, its extents scale by
/// the map's axis lengths, and its rotation adds the map's rotation angle.
fn transform_bounds(
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    rotation: f64,
    transform: &Affine,
) -> Option<(f64, f64, f64, f64, f64)> {
    if transform.is_identity() {
        return Some((x, y, width, height, rotation));
    }
    let center_x = x + width / 2.0;
    let center_y = y + height / 2.0;
    let (new_center_x, new_center_y) = transform.map_point(center_x, center_y);
    let scale_x = transform.a.hypot(transform.c);
    let scale_y = transform.b.hypot(transform.d);
    let new_width = width * scale_x;
    let new_height = height * scale_y;
    if !(new_center_x.is_finite()
        && new_center_y.is_finite()
        && new_width.is_finite()
        && new_height.is_finite()
        && new_width >= 0.0
        && new_height >= 0.0)
    {
        return None;
    }
    let angle = transform.c.atan2(transform.a).to_degrees();
    Some((
        new_center_x - new_width / 2.0,
        new_center_y - new_height / 2.0,
        new_width,
        new_height,
        normalize_rotation(rotation + angle),
    ))
}

fn apply_group_transform(element: &mut SlideElement, transform: &Affine) {
    if let Some((x, y, width, height, rotation)) = transform_bounds(
        element.x,
        element.y,
        element.width,
        element.height,
        element.rotation,
        transform,
    ) {
        element.x = x;
        element.y = y;
        element.width = width;
        element.height = height;
        element.rotation = rotation;
    }
}

/// One drawing object of a slide, in authored paint order, together with the
/// enclosing group transform that places it on the slide.
enum SlideBlock<'a> {
    Shape(&'a str),
    Picture(&'a str),
    GraphicFrame(&'a str),
    Connector(&'a str),
}

/// Find the end of a `p:grpSp` whose opening tag finishes at `from`, honouring
/// nested groups. Returns `(inner_end, after_close)`.
fn matching_group_end(xml: &str, from: usize) -> Option<(usize, usize)> {
    let mut depth: usize = 1;
    let mut cursor = from;
    loop {
        let next_open = crate::ooxml::scan::find_open(xml, cursor, "<p:grpSp");
        let next_close = xml[cursor..]
            .find("</p:grpSp>")
            .map(|offset| cursor + offset);
        match (next_open, next_close) {
            (Some(open), Some(close)) if close < open => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some((close, close + "</p:grpSp>".len()));
                }
                cursor = close + "</p:grpSp>".len();
            }
            (Some(open), _) => {
                let after_open = open + "<p:grpSp".len();
                let Some(end) = xml[after_open..].find('>').map(|end| after_open + end) else {
                    return None;
                };
                if !xml[open..=end].trim_end().ends_with("/>") {
                    depth = depth.saturating_add(1);
                }
                cursor = end + 1;
            }
            (None, Some(close)) => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some((close, close + "</p:grpSp>".len()));
                }
                cursor = close + "</p:grpSp>".len();
            }
            (None, None) => return None,
        }
    }
}

fn collect_slide_blocks<'a>(
    xml: &'a str,
    transform: Affine,
    found: &mut Vec<(SlideBlock<'a>, Affine)>,
) {
    let mut cursor = 0;
    loop {
        let mut next: Option<(usize, &'static str)> = None;
        for (tag, kind) in [
            ("<p:sp", "shape"),
            ("<p:pic", "pic"),
            ("<p:graphicFrame", "frame"),
            ("<p:grpSp", "group"),
            ("<p:cxnSp", "connector"),
        ] {
            if let Some(position) = crate::ooxml::scan::find_open(xml, cursor, tag) {
                match next {
                    None => next = Some((position, kind)),
                    Some((best, _)) if position < best => next = Some((position, kind)),
                    _ => {}
                }
            }
        }
        let Some((start, kind)) = next else {
            break;
        };
        if kind == "group" {
            let Some(open_end) = xml[start..].find('>').map(|end| start + end) else {
                break;
            };
            if xml[start..=open_end].trim_end().ends_with("/>") {
                cursor = open_end + 1;
                continue;
            }
            let inner_start = open_end + 1;
            let Some((inner_end, after_close)) = matching_group_end(xml, inner_start) else {
                break;
            };
            let group_xml = &xml[start..after_close];
            let combined = transform.compose(&group_affine(group_xml));
            collect_slide_blocks(&xml[inner_start..inner_end], combined, found);
            cursor = after_close;
            continue;
        }
        let close = match kind {
            "shape" => "</p:sp>",
            "pic" => "</p:pic>",
            "connector" => "</p:cxnSp>",
            _ => "</p:graphicFrame>",
        };
        let Some(offset) = xml[start..].find(close) else {
            break;
        };
        let end = start + offset + close.len();
        let fragment = &xml[start..end];
        let block = match kind {
            "shape" => SlideBlock::Shape(fragment),
            "pic" => SlideBlock::Picture(fragment),
            "connector" => SlideBlock::Connector(fragment),
            _ => SlideBlock::GraphicFrame(fragment),
        };
        found.push((block, transform));
        cursor = end;
    }
}

fn slide_blocks(xml: &str) -> Vec<(SlideBlock<'_>, Affine)> {
    let mut found = Vec::new();
    collect_slide_blocks(xml, Affine::identity(), &mut found);
    found
}

fn apply_placeholder_inheritance(
    element: &mut SlideElement,
    shape_xml: &str,
    resolved: &super::master::ResolvedSlide,
) {
    let Some(placeholder) = resolved.placeholder_for_shape_xml(shape_xml) else {
        return;
    };
    if let Some(paint) = &placeholder.fill {
        apply_shape_paint(
            &mut element.style,
            paint.clone(),
            element.element_type == "shape",
        );
    }
    if !shape_xml.contains("<a:xfrm") {
        if let Some(frame) = placeholder.frame {
            element.x = frame.x;
            element.y = frame.y;
            element.width = frame.width;
            element.height = frame.height;
            if frame.rotation != 0.0 {
                element.rotation = frame.rotation;
            }
        }
    }
    let background = resolved.background.effective_color();
    let level = shape_xml
        .find("lvl=\"")
        .and_then(|start| {
            let rest = &shape_xml[start + 5..];
            let end = rest.find('"')?;
            rest[..end].trim().parse::<u8>().ok()
        })
        .map(|raw| raw.saturating_add(1).clamp(1, 9))
        .unwrap_or(1);
    if let Some(style) = placeholder.style_for_level_on_background(level, &background) {
        super::master::apply_inherited_text_style(&style, &mut element.style, &background);
    } else if element
        .style
        .color
        .as_deref()
        .map(str::trim)
        .unwrap_or("")
        .is_empty()
    {
        let (color, _) = super::master::resolve_text_color(None, &background);
        element.style.color = Some(color);
    }
    super::master::apply_inherited_body(&placeholder.body, &mut element.style);
}

fn slide_is_hidden(xml: &str) -> bool {
    let Ok(document) = crate::ooxml::xml::Document::parse(xml) else {
        return false;
    };
    let Some((_, root)) = document.root_in_ns("sld", crate::ooxml::xml::PRESENTATION_NS) else {
        return false;
    };
    matches!(
        crate::ooxml::xml::attr_unprefixed(root, "show")
            .map(|value| value.trim().to_ascii_lowercase())
            .as_deref(),
        Some("0" | "false" | "off")
    )
}

fn parse_slide_xml(
    slide_part: &str,
    slide_id: String,
    xml: &str,
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    rels: &HashMap<String, String>,
    fallback_theme: &ThemeColors,
    master_chain: Option<&super::master::MasterChain>,
) -> Slide {
    let resolved = master_chain.map(|chain| chain.resolve_slide(slide_part, xml));
    // #4263 — a mixed-template deck resolves each slide with the theme part
    // reached through its own layout and master, never a deck-wide theme1.
    let resolved_theme = master_chain
        .zip(resolved.as_ref())
        .and_then(|(chain, resolved)| chain.theme_colors_for_resolved(resolved));
    let theme = resolved_theme.as_ref().unwrap_or(fallback_theme);
    // #4189 — walk the drawing tree once in authored paint order so a picture
    // placed before a shape or page number keeps its stacking order.
    let mut elements: Vec<SlideElement> = Vec::new();
    let mut shape_to_element: HashMap<u32, String> = HashMap::new();
    let mut raw_connectors: Vec<RawConnector> = Vec::new();
    for (block, transform) in slide_blocks(xml) {
        let block_id = match &block {
            SlideBlock::Shape(fragment)
            | SlideBlock::Picture(fragment)
            | SlideBlock::GraphicFrame(fragment)
            | SlideBlock::Connector(fragment) => shape_id_of_xml(fragment),
        };
        let element = match block {
            SlideBlock::Shape(sp_xml) => parse_shape_element(sp_xml, theme).map(|mut element| {
                if let Some(resolved) = resolved.as_ref() {
                    apply_placeholder_inheritance(&mut element, sp_xml, resolved);
                }
                element
            }),
            SlideBlock::Picture(pic_xml) => parse_pic_element(pic_xml, rels, archive),
            SlideBlock::GraphicFrame(frame_xml) => parse_table_element(frame_xml, theme)
                .or_else(|| parse_chart_element(frame_xml, rels, archive, theme))
                .or_else(|| parse_unsupported_graphic(frame_xml)),
            SlideBlock::Connector(connector_xml) => {
                if let Some(connector) = connector_from_xml(connector_xml, &transform) {
                    raw_connectors.push(connector);
                }
                continue;
            }
        };
        if let Some(mut element) = element {
            apply_group_transform(&mut element, &transform);
            // Paint order is the order of the elements the reader emitted, so a
            // picture with a missing media part leaves no gap in the stack.
            element.z_index = elements.len() as i32;
            if let Some(id) = block_id {
                shape_to_element.entry(id).or_insert_with(|| element.id.clone());
            }
            elements.push(element);
        }
    }
    let (groups, connectors) = slide_groups_and_connectors(xml, &shape_to_element, raw_connectors);
    // #3268 — the speaker notes are part of the deck the user sees, so the
    // model must carry them: a notes edit is patched back into the notes part.
    let notes = slide_notes(archive, rels);
    let background = resolved
        .as_ref()
        .map(|resolved| {
            let mut background = resolved.background.to_slide_background();
            background.inherited_elements = resolved.inherited_elements.clone();
            background
        })
        .unwrap_or_else(|| inherited_slide_background(xml, archive, rels, theme));
    Slide {
        id: slide_id,
        layout: "blank".to_string(),
        elements,
        background,
        hidden: slide_is_hidden(xml),
        notes,
        transition: None,
        transition_config: None,
        media: None,
        diagrams: Vec::new(),
        groups,
        connectors,
    }
}

/// A parsed `p:cxnSp` before its persisted endpoint ids are resolved to the
/// editable element ids created for the same slide.
struct RawConnector {
    shape_id: u32,
    name: String,
    from_shape_id: Option<u32>,
    to_shape_id: Option<u32>,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    rotation: f64,
}

fn shape_id_of_xml(xml: &str) -> Option<u32> {
    let start = xml.find("<p:cNvPr")?;
    let rest = &xml[start..];
    let end = rest.find('>')?;
    let tag = &rest[..=end];
    attr_value(tag, "id")?.trim().parse::<u32>().ok()
}

fn shape_name_for_id(xml: &str, id: u32) -> String {
    let mut cursor = 0usize;
    while let Some(relative) = xml[cursor..].find("<p:cNvPr") {
        let start = cursor + relative;
        let rest = &xml[start..];
        let Some(open_end) = rest.find('>') else {
            break;
        };
        let tag = &rest[..=open_end];
        if attr_value(tag, "id")
            .and_then(|value| value.trim().parse::<u32>().ok())
            == Some(id)
        {
            return attr_value(tag, "name").unwrap_or_default();
        }
        cursor = start + open_end + 1;
    }
    String::new()
}

fn connector_from_xml(xml: &str, transform: &Affine) -> Option<RawConnector> {
    let shape_id = shape_id_of_xml(xml)?;
    let raw_frame = frame(xml);
    let (x, y, width, height, rotation) = transform_bounds(
        raw_frame.x,
        raw_frame.y,
        raw_frame.width,
        raw_frame.height,
        raw_frame.rotation,
        transform,
    )?;
    let endpoint_id = |tag: &str| -> Option<u32> {
        let start = find_tag(xml, tag)?;
        let rest = &xml[start..];
        let end = rest.find('>')?;
        attr_value(&rest[..=end], "id")?.trim().parse::<u32>().ok()
    };
    let name = xml
        .find("<p:cNvPr")
        .and_then(|start| {
            let rest = &xml[start..];
            let end = rest.find('>')?;
            attr_value(&rest[..=end], "name")
        })
        .unwrap_or_default();
    Some(RawConnector {
        shape_id,
        name,
        from_shape_id: endpoint_id("<a:stCxn"),
        to_shape_id: endpoint_id("<a:endCxn"),
        x,
        y,
        width,
        height,
        rotation,
    })
}

fn slide_groups_and_connectors(
    xml: &str,
    shape_to_element: &HashMap<u32, String>,
    raw_connectors: Vec<RawConnector>,
) -> (Vec<crate::types::SlideGroup>, Vec<crate::types::SlideConnector>) {
    let timing = crate::ooxml::timing::scan_timing(xml);
    if timing.shape_identity_issue.is_some() {
        // Duplicate/malformed shape ids make group/connector membership
        // ambiguous; leave the model ungrouped so the preserve path still
        // refuses the edit with its typed identity warning.
        return (Vec::new(), Vec::new());
    }
    let mut groups: Vec<crate::types::SlideGroup> = Vec::new();
    for (group_id, frame) in &timing.groups {
        let parent_id = frame.parent_groups.last().map(|id| id.to_string());
        let nested = !frame.parent_groups.is_empty()
            || timing
                .groups
                .values()
                .any(|candidate| candidate.parent_groups.contains(group_id));
        let mut children = Vec::new();
        for (shape_id, entry) in &timing.shape_index {
            if entry.parent_groups.last().copied() != Some(*group_id) {
                continue;
            }
            if entry.object_type == "sp" || entry.object_type == "pic" {
                if let Some(element_id) = shape_to_element.get(shape_id) {
                    children.push(element_id.clone());
                }
            }
        }
        groups.push(crate::types::SlideGroup {
            id: group_id.to_string(),
            shape_id: *group_id,
            name: shape_name_for_id(xml, *group_id),
            parent_id,
            children,
            x: frame.off_emu.0 as f64 / EMU_PER_PX,
            y: frame.off_emu.1 as f64 / EMU_PER_PX,
            width: frame.ext_emu.0 as f64 / EMU_PER_PX,
            height: frame.ext_emu.1 as f64 / EMU_PER_PX,
            rotation: frame.rotation_raw as f64 / 60_000.0,
            flip_h: frame.flip_h,
            flip_v: frame.flip_v,
            nested,
            top_level: frame.parent_groups.is_empty(),
            off_emu: [frame.off_emu.0, frame.off_emu.1],
            ext_emu: [frame.ext_emu.0, frame.ext_emu.1],
            ch_off_emu: [frame.ch_off_emu.0, frame.ch_off_emu.1],
            ch_ext_emu: [frame.ch_ext_emu.0, frame.ch_ext_emu.1],
            z_index: timing
                .shape_index
                .get(group_id)
                .map(|entry| entry.stacking_order as i32)
                .unwrap_or(0),
        });
    }
    let mut connectors = Vec::new();
    for raw in raw_connectors {
        let entry = timing.shape_index.get(&raw.shape_id);
        let parent_group = entry.and_then(|entry| entry.parent_groups.last().copied());
        let group_id = parent_group.map(|id| id.to_string());
        let resolve_target = |shape_id: Option<u32>| -> Option<String> {
            shape_id.map(|id| {
                shape_to_element
                    .get(&id)
                    .cloned()
                    .unwrap_or_else(|| id.to_string())
            })
        };
        let connector_id = raw.shape_id.to_string();
        if let Some(parent) = parent_group {
            if let Some(group) = groups
                .iter_mut()
                .find(|group| group.shape_id == parent)
            {
                group.children.push(connector_id.clone());
            }
        }
        connectors.push(crate::types::SlideConnector {
            id: connector_id,
            shape_id: raw.shape_id,
            name: raw.name,
            from_id: resolve_target(raw.from_shape_id),
            to_id: resolve_target(raw.to_shape_id),
            from_shape_id: raw.from_shape_id,
            to_shape_id: raw.to_shape_id,
            x: raw.x,
            y: raw.y,
            width: raw.width,
            height: raw.height,
            rotation: raw.rotation,
            group_id,
            z_index: entry
                .map(|entry| entry.stacking_order as i32)
                .unwrap_or(0),
        });
    }
    (groups, connectors)
}

fn background_color_from_xml(xml: &str, theme: &ThemeColors) -> Option<String> {
    let start = find_tag(xml, "<p:bg")?;
    let rest = &xml[start..];
    let open_end = rest.find('>')?;
    if rest[..=open_end].trim_end().ends_with("/>") {
        return None;
    }
    let body = &rest[open_end + 1..];
    let end = body.find("</p:bg>")?;
    let bg = &body[..end];
    if let Some(pos) = find_tag(bg, "<a:srgbClr") {
        let tag = &bg[pos..];
        let tag = tag.find('>').map_or(tag, |end| &tag[..=end]);
        return attr_value(tag, "val")
            .and_then(|value| crate::ooxml::format::normalize_color(&value))
            .map(|hex| format!("#{hex}"));
    }
    if let Some(pos) = find_tag(bg, "<a:schemeClr") {
        let tag = &bg[pos..];
        let tag = tag.find('>').map_or(tag, |end| &tag[..=end]);
        return attr_value(tag, "val").and_then(|name| theme.resolve(&name));
    }
    None
}

fn read_part_string(archive: &mut ZipArchive<Cursor<&[u8]>>, name: &str) -> Option<String> {
    let mut file = archive.by_name(name).ok()?;
    let mut content = String::new();
    file.read_to_string(&mut content).ok()?;
    Some(content)
}

fn rels_for_part(archive: &mut ZipArchive<Cursor<&[u8]>>, part_name: &str) -> Vec<String> {
    let Some((dir, file)) = part_name.rsplit_once('/') else {
        return Vec::new();
    };
    let rels_name = format!("{dir}/_rels/{file}.rels");
    let Some(content) = read_part_string(archive, &rels_name) else {
        return Vec::new();
    };
    parse_rels(content.as_str(), part_name)
}

fn parse_rels(content: &str, owner_part: &str) -> Vec<String> {
    let Ok(document) = crate::ooxml::xml::Document::parse(content) else {
        return Vec::new();
    };
    let mut targets = Vec::new();
    for element in &document.elements {
        if !crate::ooxml::xml::element_matches(
            element,
            "Relationship",
            crate::ooxml::xml::PACKAGE_REL_NS,
        ) {
            continue;
        }
        if crate::ooxml::xml::attr_unprefixed(element, "TargetMode")
            .is_some_and(|mode| mode.eq_ignore_ascii_case("External"))
        {
            continue;
        }
        let Some(target) = crate::ooxml::xml::attr_unprefixed(element, "Target")
            .or_else(|| crate::ooxml::xml::attr_any_local(element, "Target"))
        else {
            continue;
        };
        targets.push(crate::ooxml::xml::resolve_part_target(owner_part, target));
    }
    targets
}

/// #4198 — resolve the slide -> layout -> master background chain so imported
/// decks do not render a dark authored page as white.
fn inherited_slide_background(
    slide_xml: &str,
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    slide_rels: &HashMap<String, String>,
    theme: &ThemeColors,
) -> SlideBackground {
    if let Some(color) = background_color_from_xml(slide_xml, theme) {
        return SlideBackground {
            color: Some(color),
            ..SlideBackground::default()
        };
    }
    let layout = slide_rels
        .values()
        .find(|target| target.starts_with("ppt/slideLayouts/"))
        .cloned();
    if let Some(layout_name) = layout {
        if let Some(layout_xml) = read_part_string(archive, &layout_name) {
            if let Some(color) = background_color_from_xml(&layout_xml, theme) {
                return SlideBackground {
                    color: Some(color),
                    ..SlideBackground::default()
                };
            }
        }
        if let Some(master_name) = rels_for_part(archive, &layout_name)
            .into_iter()
            .find(|target| target.starts_with("ppt/slideMasters/"))
        {
            if let Some(master_xml) = read_part_string(archive, &master_name) {
                if let Some(color) = background_color_from_xml(&master_xml, theme) {
                    return SlideBackground {
                        color: Some(color),
                        ..SlideBackground::default()
                    };
                }
            }
        }
    }
    SlideBackground::default()
}

/// Speaker notes of a slide, read from the notes part its relationship names.
fn slide_notes(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    rels: &HashMap<String, String>,
) -> Option<String> {
    let name = rels
        .values()
        .find(|target| target.starts_with("ppt/notesSlides/"))?;
    let mut file = archive.by_name(name).ok()?;
    let mut content = Vec::new();
    file.read_to_end(&mut content).ok()?;
    let text = crate::ooxml::notes::notes_text(&String::from_utf8_lossy(&content));
    let text = text.trim();
    if text.is_empty() {
        None
    } else {
        Some(text.to_string())
    }
}

fn parse_shape_element(sp_xml: &str, theme: &ThemeColors) -> Option<SlideElement> {
    let frame = frame(sp_xml);
    let text = extract_drawing_text(sp_xml);
    let is_tx_box = sp_xml.contains("txBox=\"1\"");
    let id = uuid::Uuid::new_v4().to_string();

    // #4187 — paint and preset belong to the shape even when it carries text:
    // a blue `roundRect` callout is a text-bearing shape, not a plain unstyled
    // text box. Read them once for both branches.
    let mut style = text_style(sp_xml, theme);
    let paint = shape_fill(sp_xml, theme);
    style.fill = match paint.color {
        FillColor::Solid(color) => Some(color),
        FillColor::None => None,
        FillColor::Unresolved => Some(FALLBACK_FILL.to_string()),
    };
    style.opacity = paint.opacity;
    if let Some((color, width)) = shape_stroke(sp_xml, theme) {
        style.stroke = Some(color);
        style.stroke_width = Some(width);
    }
    let preset = sp_xml
        .find("<a:prstGeom")
        .and_then(|start| attr_value(&sp_xml[start..], "prst"))
        .unwrap_or_else(|| "rect".to_string());
    let shape_type = shape_type_from_preset(&preset).to_string();
    if shape_type == "rounded" {
        style.border_radius = Some(round_rect_radius(sp_xml, frame.width, frame.height));
    }
    if let Some(scale) = autofit_font_scale(sp_xml) {
        style.font_scale = Some(scale);
    }

    if !text.trim().is_empty() || is_tx_box {
        let paragraphs = extract_rich_paragraphs(sp_xml, theme, style.font_scale);
        if let Some(line_height) = paragraphs.iter().find_map(|p| p.line_height) {
            style.line_height = Some(line_height);
        }
        if paragraphs.iter().any(|p| p.rtl == Some(true)) {
            style.rtl = Some(true);
        }
        if let Some(bullet) = paragraphs.iter().find_map(|p| p.bullet.clone()) {
            style.bullet = Some(bullet);
        }
        let mut content = ElementContent {
            text: Some(text),
            ..Default::default()
        };
        content.paragraphs = paragraphs;
        // Keep the non-default authored preset so the canvas paints the same
        // rounded shape as PowerPoint instead of a sharp rectangle.
        if preset != "rect" && preset != "rectangle" {
            content.shape_type = Some(shape_type);
        }
        return Some(SlideElement {
            id,
            element_type: "text".to_string(),
            x: frame.x,
            y: frame.y,
            // #4187 — keep the authored frame bounds; the old minimum inflated
            // 93 of 131 real text frames and made them overflow.
            width: frame.width,
            height: frame.height,
            // #3812 — a rotated text box keeps its authored angle too.
            rotation: frame.rotation,
            content,
            style,
            animations: Vec::new(),
            z_index: 0,
            locked: false,
        });
    }

    // Fall back to a shape so non-text content is still represented. Its text
    // formatting is still mirrored from the package: the preserve path compares
    // every `p:sp` with a model shape, so an empty placeholder must carry the
    // alignment its source paragraph has or an untouched save would patch it.
    Some(SlideElement {
        id,
        element_type: "shape".to_string(),
        x: frame.x,
        y: frame.y,
        // #3812 — the authored frame, never a pointer-sized minimum: a 4.8 px
        // accent keeps its 45 720 EMU, and only a zero extent becomes a
        // hairline so a rule still paints.
        width: frame.width,
        height: frame.height,
        rotation: frame.rotation,
        content: ElementContent {
            shape_type: Some(shape_type),
            ..Default::default()
        },
        style,
        animations: Vec::new(),
        z_index: 0,
        locked: false,
    })
}

fn apply_shape_paint(style: &mut ElementStyle, paint: ShapePaint, fallback: bool) {
    style.fill = match paint.color {
        FillColor::Solid(color) => Some(color),
        FillColor::Unresolved if fallback => Some(FALLBACK_FILL.to_string()),
        FillColor::None | FillColor::Unresolved => None,
    };
    style.opacity = paint.opacity;
}

/// Geometry of a `p:graphicFrame` (table/chart/SmartArt frame).
fn graphic_frame_bounds(block: &str) -> Frame {
    let mut frame = Frame::default();
    let Some(start) = block.find("<p:xfrm") else {
        return frame;
    };
    let xfrm = &block[start..];
    if let Some(open_end) = xfrm.find('>') {
        if let Some(rot) = attr_value(&xfrm[..=open_end], "rot")
            .and_then(|value| value.trim().parse::<f64>().ok())
            .filter(|value| value.is_finite())
        {
            frame.rotation = rot / 60_000.0;
        }
    }
    if let Some(off_start) = find_tag(xfrm, "<a:off") {
        let off = &xfrm[off_start..];
        let off = off.find('>').map_or(off, |end| &off[..=end]);
        if let Some(value) = attr_value(off, "x") {
            if let Some(px) = parse_emu_px(&value) {
                frame.x = px;
            }
        }
        if let Some(value) = attr_value(off, "y") {
            if let Some(px) = parse_emu_px(&value) {
                frame.y = px;
            }
        }
    }
    if let Some(ext_start) = find_tag(xfrm, "<a:ext") {
        let ext = &xfrm[ext_start..];
        let ext = ext.find('>').map_or(ext, |end| &ext[..=end]);
        if let Some(value) = attr_value(ext, "cx") {
            if let Some(px) = parse_emu_px(&value) {
                frame.width = px.max(0.5);
            }
        }
        if let Some(value) = attr_value(ext, "cy") {
            if let Some(px) = parse_emu_px(&value) {
                frame.height = px.max(0.5);
            }
        }
    }
    frame
}

fn parse_emu_px(value: &str) -> Option<f64> {
    value
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
        .map(|value| value / EMU_PER_PX)
}

fn find_tag(xml: &str, tag: &str) -> Option<usize> {
    let mut cursor = 0;
    while let Some(offset) = xml[cursor..].find(tag) {
        let start = cursor + offset;
        let next = xml[start + tag.len()..].chars().next();
        if matches!(
            next,
            Some(' ')
                | Some('\t')
                | Some('\n')
                | Some('\r')
                | Some('>')
                | Some('/')
                | Some('=')
                | None
        ) {
            return Some(start);
        }
        cursor = start + tag.len();
    }
    None
}

fn block_ranges<'a>(xml: &'a str, open: &str, close: &str) -> Vec<&'a str> {
    let mut out = Vec::new();
    let mut cursor = 0;
    while let Some(start) = crate::ooxml::scan::find_open(xml, cursor, open) {
        let Some(offset) = xml[start..].find(close) else {
            break;
        };
        let end = start + offset + close.len();
        out.push(&xml[start..end]);
        cursor = end;
    }
    out
}

fn drawing_paragraphs(xml: &str) -> Vec<String> {
    let mut paragraphs = Vec::new();
    for paragraph in block_ranges(xml, "<a:p", "</a:p>") {
        let mut text = String::new();
        let mut cursor = 0;
        while let Some(start) = crate::ooxml::scan::find_open(paragraph, cursor, "<a:t") {
            let Some(open_end) = paragraph[start..].find('>') else {
                break;
            };
            let body_start = start + open_end + 1;
            let Some(close) = paragraph[body_start..].find("</a:t>") else {
                break;
            };
            let end = body_start + close;
            text.push_str(&crate::ooxml::scan::unescape_xml(
                &paragraph[body_start..end],
            ));
            cursor = end + "</a:t>".len();
        }
        if !text.trim().is_empty() {
            paragraphs.push(text.trim().to_string());
        }
    }
    paragraphs
}

struct TableStyleSpec {
    first_row: bool,
    band_row: bool,
    header_fill: Option<String>,
    header_color: Option<String>,
    band_fill: Option<String>,
    border: Option<String>,
}

fn blend_hex(foreground: &str, background: &str, weight: f64) -> String {
    fn rgb(value: &str) -> Option<(u8, u8, u8)> {
        let hex = value.trim().trim_start_matches('#');
        let expanded = if hex.len() == 3 {
            hex.chars().flat_map(|ch| [ch, ch]).collect::<String>()
        } else {
            hex.to_string()
        };
        if expanded.len() != 6 || !expanded.chars().all(|ch| ch.is_ascii_hexdigit()) {
            return None;
        }
        let channel = |range: std::ops::Range<usize>| {
            u8::from_str_radix(&expanded[range], 16).ok()
        };
        Some((channel(0..2)?, channel(2..4)?, channel(4..6)?))
    }
    let (front, back) = (
        rgb(foreground).unwrap_or((79, 129, 189)),
        rgb(background).unwrap_or((255, 255, 255)),
    );
    let weight = weight.clamp(0.0, 1.0);
    let mix = |a: u8, b: u8| -> u8 {
        (f64::from(a) * weight + f64::from(b) * (1.0 - weight)).round() as u8
    };
    format!(
        "#{:02x}{:02x}{:02x}",
        mix(front.0, back.0),
        mix(front.1, back.1),
        mix(front.2, back.2)
    )
}

/// Read `<a:tblPr firstRow bandRow><a:tableStyleId>` into the cell paints the
/// model uses. Office's built-in table style GUIDs carry their intent in the
/// flags and accent slot, even when the package has no styles.xml part (#4186).
fn parse_table_style(block: &str, theme: &ThemeColors) -> TableStyleSpec {
    let mut spec = TableStyleSpec {
        first_row: false,
        band_row: false,
        header_fill: None,
        header_color: None,
        band_fill: None,
        border: None,
    };
    let mut style_id = String::new();
    if let Some(start) = find_tag(block, "<a:tblPr") {
        let rest = &block[start..];
        if let Some(open_end) = rest.find('>') {
            let tag = &rest[..=open_end];
            spec.first_row = attr_value(tag, "firstRow")
                .and_then(|value| ooxml_flag(&value))
                .unwrap_or(false);
            spec.band_row = attr_value(tag, "bandRow")
                .and_then(|value| ooxml_flag(&value))
                .unwrap_or(false);
            if !tag.trim_end().ends_with("/>") {
                let body = &rest[open_end + 1..];
                let end = body.find("</a:tblPr>").unwrap_or(body.len());
                let body = &body[..end];
                if let Some(id_start) = find_tag(body, "<a:tableStyleId") {
                    let id_rest = &body[id_start..];
                    if let Some(id_open_end) = id_rest.find('>') {
                        let after = &id_rest[id_open_end + 1..];
                        if let Some(close) = after.find("</a:tableStyleId>") {
                            style_id = after[..close].trim().to_string();
                        }
                    }
                }
            }
        }
    }
    let no_style = style_id.eq_ignore_ascii_case("{2D5ABB26-0587-4C30-8999-92F81FD0307C}");
    let grid_style = style_id.eq_ignore_ascii_case("{5940675A-B579-460E-94D1-54222C63F5DA}");
    if no_style {
        return spec;
    }
    if grid_style {
        spec.border = Some(
            theme
                .resolve("tx1")
                .or_else(|| theme.resolve("dk1"))
                .unwrap_or_else(|| "#000000".to_string()),
        );
        return spec;
    }
    if !spec.first_row && !spec.band_row && style_id.is_empty() {
        return spec;
    }
    let accent = theme
        .resolve("accent1")
        .unwrap_or_else(|| "#4f81bd".to_string());
    let light = theme
        .resolve("lt1")
        .unwrap_or_else(|| "#ffffff".to_string());
    if spec.first_row {
        spec.header_fill = Some(accent.clone());
        spec.header_color = Some(light.clone());
    }
    if spec.band_row {
        spec.band_fill = Some(blend_hex(&accent, &light, 0.20));
    }
    spec.border = Some(blend_hex(&accent, &light, 0.55));
    spec
}

fn table_cell_properties(cell: &str) -> Option<&str> {
    let start = find_tag(cell, "<a:tcPr")?;
    let rest = &cell[start..];
    let open_end = rest.find('>')?;
    if rest[..=open_end].trim_end().ends_with("/>") {
        return None;
    }
    let body = &rest[open_end + 1..];
    let end = body.find("</a:tcPr>")?;
    Some(&body[..end])
}

fn table_cell_style(
    cell: &str,
    row_index: usize,
    spec: &TableStyleSpec,
    theme: &ThemeColors,
) -> Option<ElementStyle> {
    let mut style = ElementStyle::default();
    let mut styled = false;
    if spec.first_row && row_index == 0 {
        if let Some(fill) = spec.header_fill.as_ref() {
            style.fill = Some(fill.clone());
            styled = true;
        }
        if let Some(color) = spec.header_color.as_ref() {
            style.color = Some(color.clone());
        }
        style.font_weight = Some("bold".to_string());
        styled = true;
    } else if spec.band_row {
        let data_row = if spec.first_row {
            row_index.saturating_sub(1)
        } else {
            row_index
        };
        if data_row % 2 == 0 {
            if let Some(fill) = spec.band_fill.as_ref() {
                style.fill = Some(fill.clone());
                styled = true;
            }
        }
    }
    if let Some(border) = spec.border.as_ref() {
        style.stroke = Some(border.clone());
        style.stroke_width = Some(1.0);
        styled = true;
    }
    if let Some(tcpr) = table_cell_properties(cell) {
        if let Some(start) = find_tag(tcpr, "<a:solidFill") {
            let rest = &tcpr[start..];
            let end = rest
                .find("</a:solidFill>")
                .map(|offset| offset + "</a:solidFill>".len())
                .unwrap_or(rest.len());
            if let Some(color) = fragment_color(&rest[..end], theme) {
                style.fill = Some(color);
                styled = true;
            }
        }
        for tag in ["<a:lnB", "<a:lnT", "<a:lnL", "<a:lnR"] {
            let Some(start) = find_tag(tcpr, tag) else {
                continue;
            };
            let rest = &tcpr[start..];
            let end = rest
                .find('>')
                .and_then(|open_end| {
                    rest[open_end + 1..]
                        .find("</a:ln")
                        .map(|close| open_end + 1 + close)
                })
                .unwrap_or(rest.len());
            if let Some(color) = fragment_color(&rest[..end], theme) {
                style.stroke = Some(color);
                style.stroke_width = Some(1.0);
                styled = true;
                break;
            }
        }
    }
    if styled {
        Some(style)
    } else {
        None
    }
}

fn parse_table_element(block: &str, theme: &ThemeColors) -> Option<SlideElement> {
    if !block.contains("<a:tbl") {
        return None;
    }
    let frame = graphic_frame_bounds(block);
    let style_spec = parse_table_style(block, theme);
    let mut col_widths = Vec::new();
    if let Some(grid_start) = find_tag(block, "<a:tblGrid") {
        let grid = &block[grid_start..];
        let grid_end = grid.find("</a:tblGrid>").unwrap_or(grid.len());
        let grid = &grid[..grid_end];
        let mut offset = 0;
        while let Some(relative) = grid[offset..].find("<a:gridCol") {
            let start = offset + relative;
            let rest = &grid[start..];
            let Some(end) = rest.find('>') else {
                break;
            };
            let tag = &rest[..=end];
            let width = attr_value(tag, "w")
                .and_then(|value| value.trim().parse::<f64>().ok())
                .filter(|value| value.is_finite() && *value > 0.0)
                .map(|value| value / EMU_PER_PX);
            // A column without a readable width still occupies its grid slot.
            col_widths.push(width.unwrap_or(0.0));
            offset = start + end + 1;
            if offset >= grid.len() {
                break;
            }
        }
    }
    let mut rows: Vec<Vec<crate::types::TableCell>> = Vec::new();
    let mut row_heights = Vec::new();
    for row in block_ranges(block, "<a:tr", "</a:tr>") {
        let open_end = row.find('>').unwrap_or(0);
        let height = attr_value(&row[..=open_end], "h")
            .and_then(|value| value.trim().parse::<f64>().ok())
            .filter(|value| value.is_finite() && *value > 0.0)
            .map(|value| value / EMU_PER_PX);
        let row_index = rows.len();
        let mut cells = Vec::new();
        for cell in block_ranges(row, "<a:tc", "</a:tc>") {
            let cell_open_end = cell.find('>').unwrap_or(0);
            let open_tag = &cell[..=cell_open_end.min(cell.len().saturating_sub(1))];
            let colspan = attr_value(open_tag, "gridSpan")
                .and_then(|value| value.trim().parse::<usize>().ok())
                .unwrap_or(1)
                .max(1);
            let rowspan = attr_value(open_tag, "rowSpan")
                .and_then(|value| value.trim().parse::<usize>().ok())
                .unwrap_or(1)
                .max(1);
            let text = drawing_paragraphs(cell).join("\n");
            let style = table_cell_style(cell, row_index, &style_spec, theme);
            cells.push(crate::types::TableCell {
                content: text,
                colspan: if colspan > 1 { colspan } else { 0 },
                rowspan: if rowspan > 1 { rowspan } else { 0 },
                style,
            });
        }
        if !cells.is_empty() {
            // Keep the height positional with the row that was actually kept.
            row_heights.push(height.unwrap_or(0.0));
            rows.push(cells);
        }
    }
    if rows.is_empty() {
        return None;
    }
    let cols = rows
        .iter()
        .map(Vec::len)
        .max()
        .unwrap_or(0)
        .max(col_widths.len());
    let row_count = rows.len();
    // Clamp spans to the parsed grid so a hostile span cannot paint past it.
    for (row_index, row) in rows.iter_mut().enumerate() {
        for (col_index, cell) in row.iter_mut().enumerate() {
            if cell.colspan > 1 {
                let clamped = cell.colspan.min(cols.saturating_sub(col_index).max(1));
                cell.colspan = if clamped > 1 { clamped } else { 0 };
            }
            if cell.rowspan > 1 {
                let clamped = cell.rowspan.min(row_count.saturating_sub(row_index).max(1));
                cell.rowspan = if clamped > 1 { clamped } else { 0 };
            }
        }
    }
    Some(SlideElement {
        id: uuid::Uuid::new_v4().to_string(),
        element_type: "table".to_string(),
        x: frame.x,
        y: frame.y,
        width: frame.width,
        height: frame.height,
        rotation: frame.rotation,
        content: ElementContent {
            table_data: Some(crate::types::TableData {
                rows: rows.len(),
                cols,
                cells: rows,
                col_widths,
                row_heights,
            }),
            ..Default::default()
        },
        style: ElementStyle::default(),
        animations: Vec::new(),
        z_index: 0,
        locked: false,
    })
}

fn find_tag_attr(xml: &str, tag: &str, attr: &str) -> Option<String> {
    let start = find_tag(xml, tag)?;
    let rest = &xml[start..];
    let open_end = rest.find('>')?;
    attr_value(&rest[..=open_end], attr)
}

fn cached_values(fragment: &str) -> Vec<String> {
    let mut points: Vec<(usize, usize, String)> = Vec::new();
    let mut cursor = 0;
    let mut ordinal = 0usize;
    while let Some(start) = crate::ooxml::scan::find_open(fragment, cursor, "<c:pt") {
        let Some(open_end) = fragment[start..].find('>') else {
            break;
        };
        let tag_end = start + open_end;
        let open_tag = &fragment[start..=tag_end];
        if open_tag.trim_end().ends_with("/>") {
            cursor = tag_end + 1;
            continue;
        }
        let body_start = tag_end + 1;
        let Some(close) = fragment[body_start..].find("</c:pt>") else {
            break;
        };
        let body_end = body_start + close;
        if let Some(value) = first_v_text(&fragment[body_start..body_end]) {
            let index = attr_value(open_tag, "idx")
                .and_then(|value| value.trim().parse::<usize>().ok())
                .unwrap_or(ordinal);
            points.push((index, ordinal, value.trim().to_string()));
            ordinal = ordinal.saturating_add(1);
        }
        cursor = body_end + "</c:pt>".len();
    }
    if !points.is_empty() {
        points.sort_by_key(|(index, ordinal, _)| (*index, *ordinal));
        return points.into_iter().map(|(_, _, value)| value).collect();
    }
    let mut values = Vec::new();
    let mut cursor = 0;
    while let Some(start) = crate::ooxml::scan::find_open(fragment, cursor, "<c:v") {
        let Some(open_end) = fragment[start..].find('>') else {
            break;
        };
        let body_start = start + open_end + 1;
        let Some(close) = fragment[body_start..].find("</c:v>") else {
            break;
        };
        let end = body_start + close;
        values.push(
            crate::ooxml::scan::unescape_xml(&fragment[body_start..end])
                .trim()
                .to_string(),
        );
        cursor = end + "</c:v>".len();
    }
    values
}

fn first_v_text(fragment: &str) -> Option<String> {
    let start = find_tag(fragment, "<c:v")?;
    let open_end = fragment[start..].find('>')?;
    let body_start = start + open_end + 1;
    let close = fragment[body_start..].find("</c:v>")?;
    Some(
        crate::ooxml::scan::unescape_xml(&fragment[body_start..body_start + close])
            .trim()
            .to_string(),
    )
}

fn category_labels(fragment: &str) -> Vec<String> {
    let Some(start) = find_tag(fragment, "<c:cat") else {
        return Vec::new();
    };
    let cat = &fragment[start..];
    let end = cat.find("</c:cat>").unwrap_or(cat.len());
    cached_values(&cat[..end])
}

fn default_chart_labels(count: usize) -> Vec<String> {
    (0..count)
        .map(|index| {
            if index < 26 {
                char::from(b'A'.saturating_add(index as u8)).to_string()
            } else {
                (index + 1).to_string()
            }
        })
        .collect()
}

fn chart_title(chart_xml: &str) -> String {
    let scope_end = find_tag(chart_xml, "<c:plotArea").unwrap_or(chart_xml.len());
    let scope = &chart_xml[..scope_end];
    let Some(start) = find_tag(scope, "<c:title") else {
        return String::new();
    };
    let rest = &scope[start..];
    let Some(open_end) = rest.find('>') else {
        return String::new();
    };
    if rest[..=open_end].trim_end().ends_with("/>") {
        return String::new();
    }
    let body = &rest[open_end + 1..];
    let Some(end) = body.find("</c:title>") else {
        return String::new();
    };
    let fragment = &body[..end];
    let rich = drawing_paragraphs(fragment).join(" ");
    if !rich.trim().is_empty() {
        return rich.trim().to_string();
    }
    cached_values(fragment)
        .into_iter()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn chart_auto_title_enabled(chart_xml: &str) -> bool {
    let Some(start) = find_tag(chart_xml, "<c:autoTitleDeleted") else {
        return true;
    };
    !attr_value(color_open_attr(chart_xml, start), "val")
        .and_then(|value| ooxml_flag(&value))
        .unwrap_or(false)
}

fn color_open_attr<'a>(xml: &'a str, start: usize) -> &'a str {
    let tag = &xml[start..];
    tag.find('>').map_or(tag, |end| &tag[..=end])
}

const DEFAULT_SERIES_COLORS: [&str; 6] = [
    "#4F81BD", "#C0504D", "#9BBB59", "#8064A2", "#4BACC6", "#F79646",
];

/// The direct `<c:spPr>` body of a chart series. Shape properties nested in
/// data labels, points, trendlines or error bars describe those children, not
/// the series fill, so they must never become the series color (#4188).
fn series_properties_body(series: &str) -> Option<&str> {
    const NESTED: &[&str] = &[
        "<c:dPt",
        "<c:dLbls",
        "<c:trendline",
        "<c:errBars",
        "<c:cat",
        "<c:val",
        "<c:yVal",
        "<c:bubbleSize",
        "<c:pictureOptions",
        "<c:invertIfNegative",
        "<c:shape",
        "<c:extLst",
    ];
    let boundary = NESTED
        .iter()
        .filter_map(|tag| find_tag(series, tag))
        .min()
        .unwrap_or(series.len());
    let prefix = &series[..boundary];
    let start = find_tag(prefix, "<c:spPr")?;
    let rest = &prefix[start..];
    let open_end = rest.find('>')?;
    if rest[..=open_end].trim_end().ends_with("/>") {
        return None;
    }
    let body = &rest[open_end + 1..];
    let end = body.find("</c:spPr>")?;
    Some(&body[..end])
}

/// The first `<a:solidFill>` colour of a series shape properties fragment.
fn series_solid_fill_color(properties: &str, theme: &ThemeColors) -> Option<String> {
    let start = find_tag(properties, "<a:solidFill")?;
    let rest = &properties[start..];
    let open_end = rest.find('>')?;
    if rest[..=open_end].trim_end().ends_with("/>") {
        return None;
    }
    let body = &rest[open_end + 1..];
    let end = body.find("</a:solidFill>")?;
    fragment_color(&body[..end], theme)
}

fn chart_series_color(series: &str, theme: &ThemeColors, index: usize) -> String {
    // A series with no explicit fill inherits the source chart theme's accent
    // slot. Using one identity accent for every series made multi-series charts
    // monochrome and disagreed with PowerPoint/LibreOffice rendering (#4188).
    // Only the series' own shape fill may override that fallback: label text
    // colors such as `c:dLbls/c:txPr` are not series fills.
    series_properties_body(series)
        .and_then(|properties| series_solid_fill_color(properties, theme))
        .unwrap_or_else(|| {
            theme
                .resolve(&format!("accent{}", index % 6 + 1))
                .unwrap_or_else(|| {
                    DEFAULT_SERIES_COLORS[index % DEFAULT_SERIES_COLORS.len()].to_string()
                })
        })
}

fn fragment_color(fragment: &str, theme: &ThemeColors) -> Option<String> {
    if let Some(start) = find_tag(fragment, "<a:srgbClr") {
        attr_value(color_open_attr(fragment, start), "val")
            .and_then(|value| crate::ooxml::format::normalize_color(&value))
            .map(|hex| format!("#{hex}"))
    } else if let Some(start) = find_tag(fragment, "<a:schemeClr") {
        attr_value(color_open_attr(fragment, start), "val").and_then(|name| theme.resolve(&name))
    } else {
        None
    }
}

fn block_spans(xml: &str, open: &str, close: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut cursor = 0usize;
    while let Some(start) = crate::ooxml::scan::find_open(xml, cursor, open) {
        let Some(offset) = xml[start..].find(close) else {
            break;
        };
        let end = start + offset + close.len();
        out.push((start, end));
        cursor = end;
    }
    out
}

/// Spans of every chart-type group inside a chart part, in document order.
/// Combination charts carry several groups (`c:barChart` + `c:lineChart`), so
/// each series needs its own family instead of collapsing to the first group.
fn chart_group_spans(chart_xml: &str) -> Vec<(usize, usize, &'static str)> {
    const TAGS: &[&str] = &[
        "barChart",
        "bar3DChart",
        "lineChart",
        "line3DChart",
        "areaChart",
        "area3DChart",
        "pieChart",
        "pie3DChart",
        "doughnutChart",
        "scatterChart",
        "bubbleChart",
        "radarChart",
        "surfaceChart",
        "surface3DChart",
        "stockChart",
    ];
    let mut out = Vec::new();
    for &tag in TAGS {
        let open = format!("<c:{tag}");
        let close = format!("</c:{tag}>");
        let mut cursor = 0usize;
        while let Some(start) = crate::ooxml::scan::find_open(chart_xml, cursor, &open) {
            let Some(offset) = chart_xml[start..].find(&close) else {
                break;
            };
            let end = start + offset + close.len();
            out.push((start, end, tag));
            cursor = end;
        }
    }
    out.sort_by_key(|(start, _, _)| *start);
    out
}

fn chart_group_family(tag: &str, block: &str) -> &'static str {
    match tag {
        "barChart" | "bar3DChart" => match find_tag_attr(block, "<c:barDir", "val").as_deref() {
            Some(value) if value.trim() == "bar" => "horizontal",
            Some(value) if value.trim() == "col" => "column",
            _ => "bar",
        },
        "lineChart" | "line3DChart" => "line",
        "areaChart" | "area3DChart" => "area",
        "pieChart" | "pie3DChart" => "pie",
        "doughnutChart" => "doughnut",
        "scatterChart" => "scatter",
        "bubbleChart" => "bubble",
        "radarChart" => "radar",
        "surfaceChart" | "surface3DChart" => "surface",
        "stockChart" => "stock",
        _ => "unsupported",
    }
}

fn secondary_value_axis_ids(chart_xml: &str) -> Vec<String> {
    let mut ids = Vec::new();
    for block in block_ranges(chart_xml, "<c:valAx", "</c:valAx>") {
        let position = find_tag_attr(block, "<c:axPos", "val").unwrap_or_default();
        if position.trim() != "r" {
            continue;
        }
        if let Some(id) = find_tag_attr(block, "<c:axId", "val") {
            let id = id.trim().to_string();
            if !id.is_empty() && !ids.contains(&id) {
                ids.push(id);
            }
        }
    }
    ids
}

fn group_uses_secondary_axis(group: &str, secondary_ids: &[String]) -> bool {
    if secondary_ids.is_empty() {
        return false;
    }
    let mut cursor = 0usize;
    while let Some(start) = crate::ooxml::scan::find_open(group, cursor, "<c:axId") {
        let rest = &group[start..];
        let Some(open_end) = rest.find('>') else {
            break;
        };
        let tag = &rest[..=open_end];
        if let Some(value) = attr_value(tag, "val") {
            if secondary_ids.iter().any(|id| id == value.trim()) {
                return true;
            }
        }
        cursor = start + open_end + 1;
    }
    false
}

fn parse_chart_element(
    block: &str,
    rels: &HashMap<String, String>,
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    theme: &ThemeColors,
) -> Option<SlideElement> {
    let chart_start = find_tag(block, "<c:chart")?;
    let rest = &block[chart_start..];
    let tag_end = rest.find('>')?;
    let r_id =
        attr_value(&rest[..=tag_end], "r:id").or_else(|| attr_value(&rest[..=tag_end], "id"))?;
    let path = rels.get(&r_id)?;
    let mut chart_xml = String::new();
    {
        let mut file = archive.by_name(path).ok()?;
        file.read_to_string(&mut chart_xml).ok()?;
    }
    let frame = graphic_frame_bounds(block);
    let fallback_type = if chart_xml.contains("<c:doughnutChart") {
        "doughnut"
    } else if chart_xml.contains("<c:pieChart") || chart_xml.contains("<c:pie3DChart") {
        "pie"
    } else if chart_xml.contains("<c:lineChart") || chart_xml.contains("<c:line3DChart") {
        "line"
    } else if chart_xml.contains("<c:areaChart") || chart_xml.contains("<c:area3DChart") {
        "area"
    } else {
        match find_tag_attr(&chart_xml, "<c:barDir", "val").as_deref() {
            Some(value) if value.trim() == "bar" => "horizontal",
            Some(value) if value.trim() == "col" => "column",
            _ => "bar",
        }
    };
    let groups = chart_group_spans(&chart_xml);
    let secondary_ids = secondary_value_axis_ids(&chart_xml);
    let mut families: Vec<String> = Vec::new();
    for (start, end, tag) in &groups {
        let family = chart_group_family(*tag, &chart_xml[*start..*end]).to_string();
        if !families.contains(&family) {
            families.push(family);
        }
    }
    let chart_type = if families.is_empty() {
        fallback_type.to_string()
    } else if families.len() == 1 {
        families[0].clone()
    } else {
        "combo".to_string()
    };
    let supported_families = [
        "bar",
        "column",
        "horizontal",
        "line",
        "area",
        "pie",
        "doughnut",
        "scatter",
        "bubble",
    ];
    let combo_families = ["bar", "column", "horizontal", "line", "area"];
    let boundary = if groups.is_empty() {
        None
    } else if families.len() > 1
        && families
            .iter()
            .all(|family| combo_families.contains(&family.as_str()))
    {
        None
    } else if families.len() > 1 {
        Some(format!(
            "Unsupported chart combination: {} (cached values shown, preserved read-only)",
            families.join(" + ")
        ))
    } else if !families.is_empty()
        && !supported_families.contains(&families[0].as_str())
    {
        Some(format!(
            "Unsupported chart family: {} (cached values shown, preserved read-only)",
            families[0]
        ))
    } else {
        None
    };
    let locked = boundary.is_some();
    let mut labels = Vec::new();
    let mut datasets = Vec::new();
    for (series_start, series_end) in block_spans(&chart_xml, "<c:ser", "</c:ser>") {
        let series = &chart_xml[series_start..series_end];
        let mut series_family = chart_type.clone();
        let mut secondary = false;
        for (group_start, group_end, tag) in &groups {
            if series_start >= *group_start && series_end <= *group_end {
                let group = &chart_xml[*group_start..*group_end];
                series_family = chart_group_family(*tag, group).to_string();
                secondary = group_uses_secondary_axis(group, &secondary_ids);
                break;
            }
        }
        let label = find_tag(series, "<c:tx")
            .and_then(|start| {
                let tx = &series[start..];
                let end = tx.find("</c:tx").unwrap_or(tx.len());
                first_v_text(&tx[..end])
            })
            .unwrap_or_default();
        let values_fragment = find_tag(series, "<c:val")
            .or_else(|| find_tag(series, "<c:yVal"))
            .map(|start| {
                let val = &series[start..];
                let end = val
                    .find("</c:val>")
                    .or_else(|| val.find("</c:yVal>"))
                    .unwrap_or(val.len());
                &val[..end]
            })
            .unwrap_or(series);
        let data: Vec<f64> = cached_values(values_fragment)
            .into_iter()
            .filter_map(|value| value.trim().parse::<f64>().ok())
            .filter(|value| value.is_finite())
            .collect();
        if data.is_empty() {
            continue;
        }
        if labels.is_empty() {
            labels = category_labels(series);
        }
        let series_index = datasets.len();
        let color = chart_series_color(series, theme, series_index);
        datasets.push(crate::types::ChartDataset {
            label,
            data,
            color,
            series_type: Some(series_family),
            axis: Some(if secondary {
                "secondary".to_string()
            } else {
                "primary".to_string()
            }),
        });
    }
    if datasets.is_empty() {
        return parse_unsupported_graphic(block);
    }
    if labels.is_empty() {
        labels = default_chart_labels(datasets[0].data.len());
    }
    let mut title = chart_title(&chart_xml);
    if title.trim().is_empty() && chart_auto_title_enabled(&chart_xml) {
        if let Some(dataset) = datasets.iter().find(|dataset| !dataset.label.trim().is_empty()) {
            title = dataset.label.trim().to_string();
        }
    }
    Some(SlideElement {
        id: uuid::Uuid::new_v4().to_string(),
        element_type: "chart".to_string(),
        x: frame.x,
        y: frame.y,
        width: frame.width,
        height: frame.height,
        rotation: frame.rotation,
        content: ElementContent {
            text: if title.is_empty() { None } else { Some(title) },
            chart_data: Some(crate::types::ChartData {
                chart_type,
                labels,
                datasets,
                boundary,
            }),
            ..Default::default()
        },
        style: ElementStyle::default(),
        animations: Vec::new(),
        z_index: 0,
        locked,
    })
}

/// #4188 — a diagram, embedded object or unsupported chart stays visible as a
/// named placeholder instead of being silently dropped.
fn parse_unsupported_graphic(block: &str) -> Option<SlideElement> {
    if !block.contains("<a:graphicData") && !block.contains("<p:graphicFrame") {
        return None;
    }
    let frame = graphic_frame_bounds(block);
    let (label, media_type) = if block.contains("<dgm:") || block.contains("diagram") {
        ("SmartArt diagram (preserved, read-only)", None)
    } else if block.contains("oleObj")
        || block.contains("oleObject")
        || block.contains("/ole")
        || block.contains(":ole")
    {
        (
            "Embedded object (preserved, read-only)",
            Some("embedded_object"),
        )
    } else {
        ("Unsupported object (preserved, read-only)", None)
    };
    Some(SlideElement {
        id: uuid::Uuid::new_v4().to_string(),
        element_type: "unsupported".to_string(),
        x: frame.x,
        y: frame.y,
        width: frame.width,
        height: frame.height,
        rotation: frame.rotation,
        content: ElementContent {
            text: Some(label.to_string()),
            shape_type: media_type.map(str::to_string),
            ..Default::default()
        },
        style: ElementStyle {
            fill: Some("#f1f5f9".to_string()),
            color: Some("#475569".to_string()),
            font_size: Some(14.0),
            text_align: Some("center".to_string()),
            ..Default::default()
        },
        animations: Vec::new(),
        z_index: 0,
        locked: true,
    })
}

/// The `<p:spPr>` body, so a shape outline is never read from a text run's
/// outline or from a following sibling element.
fn shape_properties_body(xml: &str) -> Option<&str> {
    let start = find_tag(xml, "<p:spPr")?;
    let rest = &xml[start..];
    let open_end = rest.find('>')?;
    if rest[..=open_end].trim_end().ends_with("/>") {
        return None;
    }
    let body = &rest[open_end + 1..];
    let end = body.find("</p:spPr>")?;
    Some(&body[..end])
}

/// Authored outline (`a:ln`) colour and width in editor pixels (#4189).
fn shape_stroke(xml: &str, theme: &ThemeColors) -> Option<(String, f64)> {
    if let Some(properties) = shape_properties_body(xml) {
        if let Some(start) = find_tag(properties, "<a:ln") {
            let rest = &properties[start..];
            let open_end = rest.find('>')?;
            let open_tag = &rest[..=open_end];
            if open_tag.trim_end().ends_with("/>") {
                return None;
            }
            let width = attr_value(open_tag, "w")
                .and_then(|value| value.trim().parse::<f64>().ok())
                .filter(|value| value.is_finite())
                .map(|emu| (emu / EMU_PER_PX).clamp(0.25, 1000.0))
                .unwrap_or(1.0);
            let body_rest = &rest[open_end + 1..];
            let body_end = body_rest.find("</a:ln>").unwrap_or(body_rest.len());
            let body = &body_rest[..body_end];
            if find_tag(body, "<a:noFill").is_some() {
                return None;
            }
            return fragment_color(body, theme).map(|color| (color, width));
        }
    }
    // A shape without an explicit `a:ln` can still take its outline from the
    // theme line reference PowerPoint writes under `p:style`.
    let start = find_tag(xml, "<a:lnRef")?;
    let rest = &xml[start..];
    let open_end = rest.find('>')?;
    let open_tag = &rest[..=open_end];
    let index = attr_value(open_tag, "idx")
        .and_then(|value| value.trim().parse::<i64>().ok())
        .unwrap_or(1);
    if index == 0 || open_tag.trim_end().ends_with("/>") {
        return None;
    }
    let body_rest = &rest[open_end + 1..];
    let body_end = body_rest.find("</a:lnRef>").unwrap_or(body_rest.len());
    fragment_color(&body_rest[..body_end], theme).map(|color| (color, 1.0))
}

/// Radius of a `roundRect` in editor pixels from its `a:avLst` adjustment
/// (PowerPoint's default is 16667 = one sixth of the shorter side).
fn round_rect_radius(sp_xml: &str, width: f64, height: f64) -> f64 {
    let mut adjustment = 16_667.0_f64;
    if let Some(start) = find_tag(sp_xml, "<a:avLst") {
        let rest = &sp_xml[start..];
        let end = rest.find("</a:avLst>").unwrap_or(rest.len());
        let list = &rest[..end];
        if let Some(gd) = find_tag(list, "<a:gd") {
            let tag = color_open_attr(list, gd);
            if attr_value(tag, "name").as_deref() == Some("adj") {
                if let Some(value) = attr_value(tag, "fmla")
                    .and_then(|formula| formula.split_whitespace().last().map(str::to_string))
                    .and_then(|value| value.parse::<f64>().ok())
                {
                    if value.is_finite() {
                        adjustment = value.clamp(0.0, 50_000.0);
                    }
                }
            }
        }
    }
    let short = width.abs().min(height.abs());
    if short.is_finite() && short > 0.0 {
        (short * adjustment / 100_000.0).max(0.0)
    } else {
        0.0
    }
}

/// Auto-fit font scale from `<a:normAutofit fontScale="90000"/>` (1/1000 %).
fn autofit_font_scale(sp_xml: &str) -> Option<f64> {
    let start = find_tag(sp_xml, "<a:normAutofit")?;
    let tag = color_open_attr(sp_xml, start);
    let raw = attr_value(tag, "fontScale")?.trim().parse::<f64>().ok()?;
    if raw.is_finite() && raw > 0.0 {
        Some((raw / 100_000.0).clamp(0.1, 2.0))
    } else {
        None
    }
}

fn rich_run_color(run_props: &str, theme: &ThemeColors) -> Option<String> {
    let start = find_tag(run_props, "<a:solidFill")?;
    let rest = &run_props[start..];
    let end = rest
        .find("</a:solidFill>")
        .map(|offset| offset + "</a:solidFill>".len())
        .unwrap_or(rest.len());
    fragment_color(&rest[..end], theme)
        .and_then(|color| crate::ooxml::format::normalize_color(&color))
}

fn rich_run_highlight(run_props: &str, theme: &ThemeColors) -> Option<String> {
    let start = find_tag(run_props, "<a:highlight")?;
    let rest = &run_props[start..];
    let end = rest
        .find("</a:highlight>")
        .map(|offset| offset + "</a:highlight>".len())
        .unwrap_or(rest.len());
    fragment_color(&rest[..end], theme)
        .and_then(|color| crate::ooxml::format::normalize_color(&color))
}

fn rich_run_text(inner: &str) -> String {
    let mut out = String::new();
    let mut cursor = 0usize;
    while let Some(start) = crate::ooxml::scan::find_open(inner, cursor, "<a:t") {
        let Some(open_end) = inner[start..].find('>') else {
            break;
        };
        let body_start = start + open_end + 1;
        let Some(close) = inner[body_start..].find("</a:t>") else {
            break;
        };
        let end = body_start + close;
        out.push_str(&crate::ooxml::scan::unescape_xml(&inner[body_start..end]));
        cursor = end + "</a:t>".len();
    }
    out
}

fn parse_rich_run(run: &str, theme: &ThemeColors, font_scale: Option<f64>) -> TextRun {
    let text = rich_run_text(run);
    let props = find_tag(run, "<a:rPr")
        .map(|start| {
            let rest = &run[start..];
            let end = rest.find("</a:rPr>").unwrap_or(rest.len());
            tag_with_body(rest, end)
        })
        .unwrap_or("");
    let open = props.find('>').map_or(props, |end| &props[..=end]);
    let raw_size = attr_value(open, "sz")
        .and_then(|value| value.trim().parse::<f64>().ok())
        .filter(|value| value.is_finite() && *value > 0.0)
        .map(|value| value / 75.0);
    let font_family = find_tag(props, "<a:latin")
        .map(|start| color_open_attr(props, start))
        .and_then(|tag| attr_value(tag, "typeface"));
    let bold = attr_value(open, "b").and_then(|value| ooxml_flag(&value));
    let italic = attr_value(open, "i").and_then(|value| ooxml_flag(&value));
    let underline = attr_value(open, "u").map(|value| !value.trim().eq_ignore_ascii_case("none"));
    TextRun {
        text,
        bold,
        italic,
        underline,
        font_size: raw_size,
        font_family,
        color: rich_run_color(props, theme),
        highlight: rich_run_highlight(props, theme),
        font_scale,
    }
}

fn tag_with_body(rest: &str, end: usize) -> &str {
    // `end` may point at the opening tag of the close; include the whole tag
    // body so children such as a:solidFill/a:latin are visible to the readers.
    let capped = end.min(rest.len());
    &rest[..capped]
}

fn ooxml_flag(value: &str) -> Option<bool> {
    match value.trim() {
        "1" | "true" | "on" => Some(true),
        "0" | "false" | "off" => Some(false),
        _ => None,
    }
}

fn extract_rich_paragraphs(
    sp_xml: &str,
    theme: &ThemeColors,
    font_scale: Option<f64>,
) -> Vec<TextParagraph> {
    let Some(body_start) = find_tag(sp_xml, "<p:txBody") else {
        return Vec::new();
    };
    let rest = &sp_xml[body_start..];
    let body_end = rest.find("</p:txBody>").unwrap_or(rest.len());
    let body = &rest[..body_end];
    let mut paragraphs = Vec::new();
    for paragraph in block_ranges(body, "<a:p", "</a:p>") {
        let mut out = TextParagraph::default();
        if let Some(ppr_start) = find_tag(paragraph, "<a:pPr") {
            let ppr_rest = &paragraph[ppr_start..];
            let ppr_end = ppr_rest.find("</a:pPr>").unwrap_or(ppr_rest.len());
            let ppr = tag_with_body(ppr_rest, ppr_end);
            let open = ppr.find('>').map_or(ppr, |end| &ppr[..=end]);
            out.align = attr_value(open, "algn").and_then(|value| match value.trim() {
                "l" => Some("left".to_string()),
                "ctr" => Some("center".to_string()),
                "r" => Some("right".to_string()),
                "just" | "dist" => Some("justify".to_string()),
                _ => None,
            });
            out.level = attr_value(open, "lvl")
                .and_then(|value| value.trim().parse::<u8>().ok());
            out.rtl = attr_value(open, "rtl").and_then(|value| ooxml_flag(&value));
            out.margin_left = attr_value(open, "marL")
                .and_then(|value| value.trim().parse::<f64>().ok())
                .filter(|value| value.is_finite())
                .map(|value| value / EMU_PER_PX);
            out.indent = attr_value(open, "indent")
                .and_then(|value| value.trim().parse::<f64>().ok())
                .filter(|value| value.is_finite())
                .map(|value| value / EMU_PER_PX);
            if let Some(ln_start) = find_tag(ppr, "<a:lnSpc") {
                let ln_rest = &ppr[ln_start..];
                let ln_end = ln_rest.find("</a:lnSpc>").unwrap_or(ln_rest.len());
                let ln = &ln_rest[..ln_end];
                if let Some(pct_start) = find_tag(ln, "<a:spcPct") {
                    let tag = color_open_attr(ln, pct_start);
                    if let Some(value) = attr_value(tag, "val")
                        .and_then(|value| value.trim().parse::<f64>().ok())
                        .filter(|value| value.is_finite() && *value > 0.0)
                    {
                        out.line_height = Some((value / 100_000.0).clamp(0.1, 10.0));
                    }
                }
            }
            if let Some(bu_start) = find_tag(ppr, "<a:buChar") {
                out.bullet = attr_value(color_open_attr(ppr, bu_start), "char")
                    .filter(|value| !value.is_empty())
                    .or_else(|| Some("•".to_string()));
            } else if find_tag(ppr, "<a:buAutoNum").is_some() {
                out.bullet = Some("auto".to_string());
                out.numbered = Some(true);
            } else if find_tag(ppr, "<a:buNone").is_some() {
                out.bullet = None;
            }
        }

        let mut cursor = 0usize;
        loop {
            let run_at = crate::ooxml::scan::find_open(paragraph, cursor, "<a:r");
            let br_at = crate::ooxml::scan::find_open(paragraph, cursor, "<a:br");
            let fld_at = crate::ooxml::scan::find_open(paragraph, cursor, "<a:fld");
            let next = [run_at.map(|v| (v, 0u8)), br_at.map(|v| (v, 1u8)), fld_at.map(|v| (v, 2u8))]
                .into_iter()
                .flatten()
                .min_by_key(|(v, _)| *v);
            let Some((start, kind)) = next else {
                break;
            };
            match kind {
                0 => {
                    let Some(close) = paragraph[start..].find("</a:r>") else {
                        break;
                    };
                    let end = start + close + "</a:r>".len();
                    let run = parse_rich_run(&paragraph[start..end], theme, font_scale);
                    if !run.text.is_empty() {
                        out.runs.push(run);
                    }
                    cursor = end;
                }
                1 => {
                    // `<a:br>` is a soft line break inside the paragraph.
                    out.runs.push(TextRun { text: "\n".to_string(), ..Default::default() });
                    cursor = start + "<a:br".len();
                }
                _ => {
                    let Some(close) = paragraph[start..].find("</a:fld>") else {
                        break;
                    };
                    let end = start + close + "</a:fld>".len();
                    let run = parse_rich_run(&paragraph[start..end], theme, font_scale);
                    if !run.text.is_empty() {
                        out.runs.push(run);
                    }
                    cursor = end;
                }
            }
        }
        // Preserve authored paragraph structure even when it is empty.
        paragraphs.push(out);
    }
    paragraphs
}

/// The formatting the source shape already carries, so an untouched deck hands
/// the package back byte-identical (#3268). Sizes are stored in editor pixels
/// (`a:rPr/@sz` hundredths of a point = px * 75).
fn text_style(sp_xml: &str, theme: &ThemeColors) -> ElementStyle {
    let format = crate::ooxml::format::scan_format(sp_xml, 0, sp_xml.len()).baseline();
    // A locally overridden run can state its colour as `a:schemeClr`; resolve
    // it with this slide's own master theme so the explicit override is not
    // replaced by the inherited colour (#4263).
    let color = format
        .color
        .or_else(|| first_run_scheme_color(sp_xml, theme));
    ElementStyle {
        font_size: format.size_px,
        font_weight: format.bold.map(weight_name),
        font_style: format.italic.map(style_name),
        color,
        font_family: format.font,
        text_align: format.align,
        bullet: format.bullet,
        rtl: format.rtl,
        ..Default::default()
    }
}

fn first_run_scheme_color(sp_xml: &str, theme: &ThemeColors) -> Option<String> {
    let start = find_tag(sp_xml, "<a:rPr")?;
    let rest = &sp_xml[start..];
    let open_end = rest.find('>')?;
    if rest[..=open_end].trim_end().ends_with("/>") {
        return None;
    }
    let body = &rest[open_end + 1..];
    let end = body.find("</a:rPr>").unwrap_or(body.len());
    let rpr = &body[..end];
    let fill_start = find_tag(rpr, "<a:solidFill")?;
    let fill = &rpr[fill_start..];
    let fill_end = fill
        .find("</a:solidFill>")
        .map(|offset| offset + "</a:solidFill>".len())
        .unwrap_or(fill.len());
    let hex = fragment_color(&fill[..fill_end], theme)?;
    crate::ooxml::format::normalize_color(&hex)
}

fn weight_name(bold: bool) -> String {
    if bold {
        "bold".to_string()
    } else {
        "normal".to_string()
    }
}

fn style_name(italic: bool) -> String {
    if italic {
        "italic".to_string()
    } else {
        "normal".to_string()
    }
}

fn extract_drawing_text(xml: &str) -> String {
    // One line per visible paragraph — the same rule the preserving scan uses,
    // so `slide_paragraphs` reads back exactly what the package holds.
    paragraph_texts(xml).join("\n")
}

/// Map `rId` -> package part name for one slide.
fn slide_rels(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    slide_name: &str,
) -> HashMap<String, String> {
    let base = slide_name.rsplit('/').next().unwrap_or(slide_name);
    let rels_name = format!("ppt/slides/_rels/{base}.rels");
    let mut map = HashMap::new();
    let Ok(mut file) = archive.by_name(&rels_name) else {
        return map;
    };
    let mut content = String::new();
    if file.read_to_string(&mut content).is_err() {
        return map;
    }
    let Ok(document) = crate::ooxml::xml::Document::parse(&content) else {
        return map;
    };
    for element in &document.elements {
        if !crate::ooxml::xml::element_matches(
            element,
            "Relationship",
            crate::ooxml::xml::PACKAGE_REL_NS,
        ) {
            continue;
        }
        if crate::ooxml::xml::attr_unprefixed(element, "TargetMode")
            .is_some_and(|mode| mode.eq_ignore_ascii_case("External"))
        {
            continue;
        }
        let id = crate::ooxml::xml::attr_unprefixed(element, "Id")
            .or_else(|| crate::ooxml::xml::attr_any_local(element, "Id"));
        let target = crate::ooxml::xml::attr_unprefixed(element, "Target")
            .or_else(|| crate::ooxml::xml::attr_any_local(element, "Target"));
        if let (Some(id), Some(target)) = (id, target) {
            map.insert(
                id.to_string(),
                crate::ooxml::xml::resolve_part_target(slide_name, target),
            );
        }
    }
    map
}

/// Authored picture crop (`a:srcRect`), normalised to edge fractions (#4193).
/// The OOXML attributes are in 1/1000 percent (100_000 = the whole image), so
/// slide 6's independent `t="25758" b="25758"` and `t="37090" b="37090"` crops
/// stay distinct on their own pictures.
fn picture_crop(pic_xml: &str) -> Option<crate::types::ImageCrop> {
    let start = find_tag(pic_xml, "<a:srcRect")?;
    let rest = &pic_xml[start..];
    let open_end = rest.find('>')?;
    let tag = &rest[..=open_end];
    let fraction = |name: &str| {
        attr_value(tag, name)
            .and_then(|value| value.trim().parse::<f64>().ok())
            .filter(|value| value.is_finite())
            .map(|value| (value / 100_000.0).clamp(0.0, 1.0))
            .unwrap_or(0.0)
    };
    let crop = crate::types::ImageCrop {
        left: fraction("l"),
        top: fraction("t"),
        right: fraction("r"),
        bottom: fraction("b"),
    };
    (crop.is_visible() && !crop.is_identity()).then_some(crop)
}

fn read_part_bytes(archive: &mut ZipArchive<Cursor<&[u8]>>, path: &str) -> Option<Vec<u8>> {
    let mut file = archive.by_name(path).ok()?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

fn open_tag_at<'a>(xml: &'a str, tag: &str) -> Option<&'a str> {
    let start = find_tag(xml, tag)?;
    let rest = &xml[start..];
    let end = rest.find('>')?;
    Some(&rest[..=end])
}

fn attr_from_any(tag: &str, names: &[&str]) -> Option<String> {
    names.iter().find_map(|name| attr_value(tag, name))
}

/// The image relationship of a picture (`a:blipFill/a:blip`), never a
/// `p14:media` or video/audio link that precedes it in the same `p:pic`.
fn picture_blip_embed(pic_xml: &str) -> Option<String> {
    let blip = open_tag_at(pic_xml, "<a:blip")?;
    attr_from_any(blip, &["r:embed", "embed"])
}

/// The video/audio relationship of a media picture (#4186).
fn picture_media_reference(pic_xml: &str) -> Option<(String, Option<&'static str>)> {
    for (tag, hint) in [
        ("<a:videoFile", Some("video")),
        ("<a:audioFile", Some("audio")),
        ("<a:wavAudioFile", Some("audio")),
        ("<p14:media", None),
    ] {
        let Some(open) = open_tag_at(pic_xml, tag) else {
            continue;
        };
        let Some(id) = attr_from_any(open, &["r:link", "r:embed", "link", "embed"]) else {
            continue;
        };
        if !id.trim().is_empty() {
            return Some((id, hint));
        }
    }
    None
}

/// Video/audio signature in the bytes themselves, independent of extension.
fn media_kind_from_bytes(bytes: &[u8]) -> Option<&'static str> {
    if bytes.len() >= 12 && &bytes[4..8] == b"ftyp" {
        return Some("video");
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"AVI " {
        return Some("video");
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WAVE" {
        return Some("audio");
    }
    if bytes.len() >= 4 && (&bytes[0..4] == b"OggS" || bytes.starts_with(b"fLaC")) {
        return Some("audio");
    }
    if bytes.len() >= 3 && bytes.starts_with(b"ID3") {
        return Some("audio");
    }
    None
}

fn media_kind_for(path: &str, bytes: &[u8]) -> Option<&'static str> {
    let ext = path
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    let from_ext = match ext.as_str() {
        "mp4" | "m4v" | "mov" | "webm" | "avi" | "mkv" | "wmv" | "mpg" | "mpeg" | "3gp" => {
            Some("video")
        }
        "mp3" | "wav" | "m4a" | "aac" | "ogg" | "flac" | "wma" => Some("audio"),
        _ => None,
    };
    from_ext.or_else(|| media_kind_from_bytes(bytes))
}

fn image_mime_for(path: &str, bytes: &[u8]) -> Option<&'static str> {
    // An mp4/audio payload is never a picture, even if the part extension
    // claims `.png`; keep it out of data:image data URIs (#4186).
    if media_kind_from_bytes(bytes).is_some() {
        return None;
    }
    let ext = path
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    let from_ext = match ext.as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "gif" => Some("image/gif"),
        "svg" => Some("image/svg+xml"),
        "webp" => Some("image/webp"),
        _ => None,
    };
    if from_ext.is_some() {
        return from_ext;
    }
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.len() >= 3 && bytes[0] == 0xff && bytes[1] == 0xd8 && bytes[2] == 0xff {
        Some("image/jpeg")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else if bytes.starts_with(b"<svg") || bytes.starts_with(b"<?xml") {
        Some("image/svg+xml")
    } else {
        None
    }
}

fn media_placeholder_label(kind: &str) -> &'static str {
    match kind {
        "video" => "Video (preserved, read-only)",
        "audio" => "Audio (preserved, read-only)",
        _ => "Unsupported media (preserved, read-only)",
    }
}

fn media_placeholder(
    id: String,
    frame: Frame,
    alt: Option<String>,
    name: Option<String>,
    kind: &str,
    media_name: Option<String>,
    poster: Option<String>,
) -> SlideElement {
    SlideElement {
        id,
        element_type: "media".to_string(),
        x: frame.x,
        y: frame.y,
        width: frame.width,
        height: frame.height,
        rotation: frame.rotation,
        content: ElementContent {
            text: Some(media_placeholder_label(kind).to_string()),
            // #4186 — `shape_type` carries the media kind (`video`/`audio`/
            // `media`/`embedded_object`), `alt` the source media name and
            // `src` only a validated poster image (never raw media bytes).
            alt: media_name.or(alt).or(name),
            src: poster,
            shape_type: Some(kind.to_string()),
            ..Default::default()
        },
        style: ElementStyle {
            fill: Some("#f1f5f9".to_string()),
            color: Some("#475569".to_string()),
            font_size: Some(14.0),
            text_align: Some("center".to_string()),
            ..Default::default()
        },
        animations: Vec::new(),
        z_index: 0,
        locked: true,
    }
}

fn parse_pic_element(
    pic_xml: &str,
    rels: &HashMap<String, String>,
    archive: &mut ZipArchive<Cursor<&[u8]>>,
) -> Option<SlideElement> {
    let frame = frame(pic_xml);
    let document = crate::ooxml::xml::Document::parse(pic_xml).ok()?;
    let properties = document.elements.iter().find(|element| {
        crate::ooxml::xml::element_matches(element, "cNvPr", crate::ooxml::xml::PRESENTATION_NS)
    });
    let name = properties
        .and_then(|element| crate::ooxml::xml::attr_unprefixed(element, "name"))
        .map(str::to_string);
    let id = name
        .as_deref()
        .and_then(|name| name.strip_prefix("gb-picture:"))
        .filter(|id| !id.is_empty() && id.len() <= 256)
        .map(str::to_string)
        .or_else(|| {
            properties
                .and_then(|element| crate::ooxml::xml::attr_unprefixed(element, "id"))
                .and_then(|id| id.parse::<u32>().ok())
                .map(|id| format!("pptx-picture-{id}"))
        })
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let alt = properties
        .and_then(|element| crate::ooxml::xml::attr_unprefixed(element, "descr"))
        .map(str::to_string);

    let blip_path = picture_blip_embed(pic_xml)
        .and_then(|id| rels.get(&id).cloned());
    // A video/audio picture keeps its media part untouched and only carries the
    // real poster image, when one exists (#4186).
    if let Some((media_id, hint)) = picture_media_reference(pic_xml) {
        let resolved = rels.get(&media_id).cloned();
        let bytes = resolved
            .as_deref()
            .and_then(|path| read_part_bytes(archive, path))
            .unwrap_or_default();
        let kind = hint
            .or_else(|| resolved.as_deref().and_then(|path| media_kind_for(path, &bytes)))
            .unwrap_or("media");
        let mut poster = None;
        if let Some(path) = blip_path.as_deref() {
            if resolved.as_deref() != Some(path) {
                if let Some(image_bytes) = read_part_bytes(archive, path) {
                    if let Some(mime) = image_mime_for(path, &image_bytes) {
                        poster = Some(format!(
                            "data:{mime};base64,{}",
                            base64::engine::general_purpose::STANDARD.encode(&image_bytes)
                        ));
                    }
                }
            }
        }
        let media_name = resolved
            .as_deref()
            .and_then(|path| path.rsplit('/').next())
            .filter(|value| !value.trim().is_empty())
            .map(str::to_string)
            .or_else(|| name.clone())
            .unwrap_or_else(|| "media".to_string());
        return Some(media_placeholder(
            id,
            frame,
            alt,
            name,
            kind,
            Some(media_name),
            poster,
        ));
    }

    let media_path = blip_path?;
    let bytes = read_part_bytes(archive, &media_path)?;
    if let Some(kind) = media_kind_for(&media_path, &bytes) {
        let media_name = media_path
            .rsplit('/')
            .next()
            .filter(|value| !value.trim().is_empty())
            .map(str::to_string)
            .or_else(|| name.clone());
        return Some(media_placeholder(
            id,
            frame,
            alt,
            name,
            kind,
            media_name,
            None,
        ));
    }
    let Some(mime) = image_mime_for(&media_path, &bytes) else {
        let media_name = media_path
            .rsplit('/')
            .next()
            .filter(|value| !value.trim().is_empty())
            .map(str::to_string)
            .or_else(|| name.clone());
        return Some(media_placeholder(
            id,
            frame,
            alt,
            name,
            "media",
            media_name,
            None,
        ));
    };
    let src = format!(
        "data:{mime};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(&bytes)
    );

    Some(SlideElement {
        id,
        element_type: "image".to_string(),
        x: frame.x,
        y: frame.y,
        // #3812 — an icon or hairline image keeps its authored extent too.
        width: frame.width,
        height: frame.height,
        rotation: frame.rotation,
        content: ElementContent {
            src: Some(src),
            crop: picture_crop(pic_xml),
            alt,
            ..Default::default()
        },
        style: ElementStyle::default(),
        animations: Vec::new(),
        z_index: 0,
        locked: false,
    })
}
