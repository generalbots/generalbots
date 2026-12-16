use base64::Engine;
use botcore::{ImportSize, WorkClass};
use std::collections::HashMap;
use std::io::{Cursor, Read};
use zip::ZipArchive;

use crate::ooxml::plan::EMU_PER_PX;
use crate::ooxml::{paragraph_texts, shape_blocks};
use crate::types::{
    ElementContent, ElementStyle, Presentation, Slide, SlideBackground, SlideElement,
};

use super::geometry::shape_type_from_preset;
use super::paint::{attr_value, frame, shape_fill, FillColor, ThemeColors};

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

    let slide_names = super::order::slide_part_names(bytes)?;

    // #2530 — shared pure budget gate, applied before any slide part is read
    // into a String. The slide count is available cheaply from the presentation
    // order, so both dimensions are known before the heap-heavy loop below.
    let budget = crate::handlers::admission::import_budget(WorkClass::SlidesImport);
    if let Err(error) = budget.check(ImportSize {
        bytes: bytes.len() as u64,
        pages: slide_names.len() as u64,
        ..ImportSize::default()
    }) {
        return Err(error.message());
    }

    let theme = crate::utils::create_default_theme();
    // #3812 — a themed fill (`a:schemeClr`) is only a slot name; the colour
    // lives in the deck's own theme part, so read it once for every slide.
    let source_theme = ThemeColors::load(&mut archive);
    let mut slides = Vec::new();
    for name in slide_names {
        let mut content = String::new();
        {
            let mut file = archive
                .by_name(&name)
                .map_err(|e| format!("open {name}: {e}"))?;
            file.read_to_string(&mut content)
                .map_err(|e| format!("read {name}: {e}"))?;
        }
        let rels = slide_rels(&mut archive, &name);
        slides.push(parse_slide_xml(&content, &mut archive, &rels, &source_theme));
    }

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
    let start = xml.find("<p:sldSz")?;
    let tag = &xml[start..];
    let tag = &tag[..tag.find('>')?];
    let cx = super::paint::attr_value(tag, "cx")?.trim().parse::<f64>().ok()?;
    let cy = super::paint::attr_value(tag, "cy")?.trim().parse::<f64>().ok()?;
    let (width, height) = (cx / EMU_PER_PX, cy / EMU_PER_PX);
    if width.is_finite() && height.is_finite() && width > 0.0 && height > 0.0 {
        Some(crate::types::SlideSize::new(width, height))
    } else {
        None
    }
}

fn parse_slide_xml(
    xml: &str,
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    rels: &HashMap<String, String>,
    theme: &ThemeColors,
) -> Slide {
    // One fragment per shape, from the same scan the preserving save uses, so
    // element order and paragraph order agree with the package (#2041).
    let mut elements: Vec<SlideElement> = shape_blocks(xml)
        .into_iter()
        .filter_map(|(start, end)| parse_shape_element(&xml[start..end], theme))
        .collect();
    // Pictures are a separate element type in OOXML (`p:pic`) and used to be
    // dropped entirely, so every imported photo became a grey rectangle
    // (#2151). Resolve each one against the slide rels and embed the bytes as
    // a data URL so the Slides app can render it without a Drive round-trip.
    let mut cursor = 0;
    while let Some(start) = crate::ooxml::scan::find_open(xml, cursor, "<p:pic") {
        let Some(close) = xml[start..].find("</p:pic>") else {
            break;
        };
        let end = start + close + "</p:pic>".len();
        if let Some(element) = parse_pic_element(&xml[start..end], rels, archive) {
            elements.push(element);
        }
        cursor = end;
    }
    // #3268 — the speaker notes are part of the deck the user sees, so the
    // model must carry them: a notes edit is patched back into the notes part.
    let notes = slide_notes(archive, rels);
    Slide {
        id: uuid::Uuid::new_v4().to_string(),
        layout: "blank".to_string(),
        elements,
        background: SlideBackground::default(),
        notes,
        transition: None,
        transition_config: None,
        media: None,
    }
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

    if !text.trim().is_empty() || is_tx_box {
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
            content: ElementContent {
                text: Some(text),
                ..Default::default()
            },
            style: text_style(sp_xml),
            animations: Vec::new(),
            z_index: 0,
            locked: false,
        });
    }

    // Fall back to a shape so non-text content is still represented. Its text
    // formatting is still mirrored from the package: the preserve path compares
    // every `p:sp` with a model shape, so an empty placeholder must carry the
    // alignment its source paragraph has or an untouched save would patch it.
    let mut style = text_style(sp_xml);
    // #3812 — paint with the colour the deck authored: an explicit `a:srgbClr`,
    // a theme `a:schemeClr` resolved through the theme part, or a `p:style`
    // `a:fillRef`. Gray is only for a fill the package states but this model
    // cannot express, never an override for one it can.
    let paint = shape_fill(sp_xml, theme);
    style.fill = match paint.color {
        FillColor::Solid(color) => Some(color),
        FillColor::None => None,
        FillColor::Unresolved => Some(FALLBACK_FILL.to_string()),
    };
    style.opacity = paint.opacity;
    // #3812 — a `roundRect` accent is not a rectangle: keep the authored preset
    // so the canvas and a rebuild draw the shape the author chose.
    let shape_type = sp_xml
        .find("<a:prstGeom")
        .and_then(|start| attr_value(&sp_xml[start..], "prst"))
        .map(|preset| shape_type_from_preset(&preset).to_string())
        .unwrap_or_else(|| "rectangle".to_string());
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

/// The formatting the source shape already carries, so an untouched deck hands
/// the package back byte-identical (#3268). Sizes are stored in editor pixels
/// (`a:rPr/@sz` hundredths of a point = px * 75).
fn text_style(sp_xml: &str) -> ElementStyle {
    let format = crate::ooxml::format::scan_format(sp_xml, 0, sp_xml.len()).baseline();
    ElementStyle {
        font_size: format.size_px,
        font_weight: format.bold.map(weight_name),
        font_style: format.italic.map(style_name),
        color: format.color,
        font_family: format.font,
        text_align: format.align,
        ..Default::default()
    }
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

/// Map `rId` -> `ppt/media/...` for one slide.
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
    let mut cursor = 0;
    while let Some(pos) = content[cursor..].find("<Relationship ") {
        let start = cursor + pos;
        let Some(tag_end) = content[start..].find('>') else {
            break;
        };
        let tag = &content[start..start + tag_end + 1];
        let id = attr_value(tag, "Id");
        let target = attr_value(tag, "Target");
        if let (Some(id), Some(target)) = (id, target) {
            let normalised = if target.starts_with("../") {
                format!("ppt/{}", target.trim_start_matches("../"))
            } else if target.starts_with('/') {
                target.trim_start_matches('/').to_string()
            } else {
                format!("ppt/slides/{target}")
            };
            map.insert(id, normalised);
        }
        cursor = start + tag_end + 1;
    }
    map
}

fn parse_pic_element(
    pic_xml: &str,
    rels: &HashMap<String, String>,
    archive: &mut ZipArchive<Cursor<&[u8]>>,
) -> Option<SlideElement> {
    let frame = frame(pic_xml);
    let id = uuid::Uuid::new_v4().to_string();

    // r:embed="rId1" → the relationship id carrying the media part.
    let r_id = attr_value(pic_xml, "r:embed").or_else(|| attr_value(pic_xml, "embed"))?;
    let media_path = rels.get(&r_id)?;
    let mut file = archive.by_name(media_path).ok()?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).ok()?;

    let mime = match media_path
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "webp" => "image/webp",
        _ => "image/png",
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
            ..Default::default()
        },
        style: ElementStyle::default(),
        animations: Vec::new(),
        z_index: 0,
        locked: false,
    })
}
