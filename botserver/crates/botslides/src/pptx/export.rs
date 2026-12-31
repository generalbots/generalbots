use std::io::{Cursor, Write};
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

use super::chart::{self, ChartPart};
use super::geometry::preset_from_shape_type;
use super::static_parts::{self, ImagePart};
use super::table;
use crate::timeline::{plan_slide_timeline, TimelineEffectInput, TimelineElement, TimelineInput, TimelinePlan};
use crate::types::{ElementStyle, Presentation, Slide, SlideElement};

#[path = "picture_insert.rs"]
pub(crate) mod picture_insert;
#[path = "picture_png.rs"]
pub(crate) mod picture_png;

const PX_TO_EMU: f64 = 12_700.0; // 914400 / 72

pub(super) fn emu(px: f64) -> i64 {
    (px * PX_TO_EMU).round() as i64
}

pub(super) fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

pub(super) fn hex_color(c: Option<&String>, default: &str) -> String {
    c.map(|v| v.trim_start_matches('#').to_string())
        .filter(|v| v.len() == 6 && v.chars().all(|ch| ch.is_ascii_hexdigit()))
        .unwrap_or_else(|| default.to_string())
}

fn decode_data_uri(src: &str) -> Option<(String, Vec<u8>)> {
    let rest = src.strip_prefix("data:")?;
    let (mime, b64) = rest.split_once(',')?;
    let b64 = b64.split(';').next()?;
    let ext = match mime {
        _ if mime.contains("png") => "png",
        _ if mime.contains("jpeg") || mime.contains("jpg") => "jpg",
        _ if mime.contains("gif") => "gif",
        _ => return None,
    };
    use base64::{engine::general_purpose, Engine as _};
    let bytes = general_purpose::STANDARD.decode(b64).ok()?;
    Some((ext.to_string(), bytes))
}

pub(super) fn fill_xml(style: &ElementStyle, default: &str) -> String {
    let color = hex_color(style.fill.as_ref(), default);
    let alpha = style
        .opacity
        .filter(|value| value.is_finite())
        .map(|value| value.clamp(0.0, 1.0))
        .filter(|value| *value < 1.0)
        .map(|value| format!("<a:alpha val=\"{}\"/>", (value * 100_000.0).round() as i64))
        .unwrap_or_default();
    if alpha.is_empty() {
        format!("<a:solidFill><a:srgbClr val=\"{color}\"/></a:solidFill>")
    } else {
        // #3812 — the authored transparency travels with the colour, so a
        // rebuilt deck does not turn a translucent accent opaque.
        format!("<a:solidFill><a:srgbClr val=\"{color}\">{alpha}</a:srgbClr></a:solidFill>")
    }
}

/// Geometry with an authored rotation in degrees. Table frames keep their
/// summed grid extent, so they cannot go through `xfrm_xml` (which takes the
/// model's own width/height).
pub(super) fn xfrm_emu_xml_with_rotation(
    x: i64,
    y: i64,
    cx: i64,
    cy: i64,
    rotation: f64,
) -> String {
    xfrm_emu_xml_rot(x, y, cx, cy, &rotation_attr(rotation))
}

fn xfrm_emu_xml_rot(x: i64, y: i64, cx: i64, cy: i64, rot: &str) -> String {
    format!(
        "<a:xfrm{rot}><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/></a:xfrm>",
        x, y, cx, cy
    )
}

/// `a:xfrm/@rot` in 1/60 000 degree, or nothing for an unrotated frame.
fn rotation_attr(rotation: f64) -> String {
    if !rotation.is_finite() {
        return String::new();
    }
    let units = (rotation * 60_000.0).round() as i64;
    if units == 0 {
        String::new()
    } else {
        format!(" rot=\"{units}\"")
    }
}

pub(super) fn xfrm_xml(x: f64, y: f64, w: f64, h: f64, rotation: f64) -> String {
    // Untrusted JSON can carry NaN/∞ or enormous coordinates; clamp before
    // converting so the generated XML never contains invalid EMU values.
    let clamped = |value: f64, floor: f64| {
        if value.is_finite() {
            value.clamp(floor, 20_000.0)
        } else {
            floor
        }
    };
    xfrm_emu_xml_rot(
        emu(clamped(x, -20_000.0)),
        emu(clamped(y, -20_000.0)),
        emu(clamped(w, 0.0)),
        emu(clamped(h, 0.0)),
        &rotation_attr(rotation),
    )
}

fn crop_units(fraction: f64) -> i64 {
    (fraction.clamp(0.0, 1.0) * 100_000.0).round() as i64
}

/// `a:srcRect` for a cropped picture (#4193), or empty for an uncropped one.
fn src_rect_xml(crop: Option<&crate::types::ImageCrop>) -> String {
    match crop {
        Some(crop) if crop.is_visible() && !crop.is_identity() => format!(
            "<a:srcRect l=\"{}\" t=\"{}\" r=\"{}\" b=\"{}\"/>",
            crop_units(crop.left),
            crop_units(crop.top),
            crop_units(crop.right),
            crop_units(crop.bottom)
        ),
        _ => String::new(),
    }
}

fn slide_shape_xml(element: &SlideElement, id: usize, images: &mut Vec<ImagePart>) -> String {
    let name = format!("Shape {id}");
    let xfrm = xfrm_xml(
        element.x,
        element.y,
        element.width,
        element.height,
        element.rotation,
    );

    if element.element_type == "image" {
        let src = element.content.src.as_deref().unwrap_or("");
        if let Some((ext, bytes)) = decode_data_uri(src) {
            let rel_id = images.len() + 2; // rId1 = slide layout
            images.push(ImagePart {
                ext,
                bytes,
                file_name: String::new(),
            });
            let crop = src_rect_xml(element.content.crop.as_ref());
            let alt = xml_escape(element.content.alt.as_deref().unwrap_or(""));
            return format!(
                "<p:pic><p:nvPicPr><p:cNvPr id=\"{id}\" name=\"{name}\" descr=\"{alt}\"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr>\
                 <p:blipFill><a:blip r:embed=\"rId{rel_id}\"/>{crop}<a:stretch><a:fillRect/></a:stretch></p:blipFill>\
                 <p:spPr>{xfrm}<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr></p:pic>"
            );
        }
        // Non-data-URI image sources are not embeddable offline; emit nothing.
        return String::new();
    }

    if element.element_type == "shape" {
        let shape_type = element.content.shape_type.as_deref().unwrap_or("rectangle");
        let geom = preset_from_shape_type(shape_type);
        let fill = fill_xml(&element.style, "cccccc");
        return format!(
            "<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"{name}\"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr>\
             <p:spPr>{xfrm}<a:prstGeom prst=\"{geom}\"><a:avLst/></a:prstGeom>{fill}</p:spPr>\
             <p:txBody><a:bodyPr/><a:lstStyle/><a:p/></p:txBody></p:sp>"
        );
    }

    // Text box (default for "text"/"title"/anything else with text content).
    // #4187 — rich paragraphs/runs, bullets, RTL, line spacing and a bearing
    // shape preset/fill are written into the rebuilt slide too.
    let text = element
        .content
        .text
        .as_deref()
        .or(element.content.html.as_deref())
        .unwrap_or("");
    let shape_type = element.content.shape_type.as_deref().unwrap_or("rect");
    let geom = preset_from_shape_type(shape_type);
    let sp_pr_fill = if element.style.fill.is_some() {
        fill_xml(&element.style, "FFFFFF")
    } else {
        "<a:noFill/>".to_string()
    };
    let paragraphs = rich_paragraphs_xml(element, text);
    let rtl_col = if element.style.rtl == Some(true)
        || element.content.paragraphs.iter().any(|paragraph| paragraph.rtl == Some(true))
    {
        " rtlCol=\"1\""
    } else {
        ""
    };

    format!(
        "<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"{name}\"/><p:cNvSpPr txBox=\"1\"/><p:nvPr/></p:nvSpPr>\
         <p:spPr>{xfrm}<a:prstGeom prst=\"{geom}\"><a:avLst/></a:prstGeom>{sp_pr_fill}</p:spPr>\
         <p:txBody><a:bodyPr wrap=\"square\"{rtl_col}><a:spAutoFit/></a:bodyPr><a:lstStyle/>{paragraphs}</p:txBody></p:sp>"
    )
}

fn rich_paragraphs_xml(element: &SlideElement, fallback_text: &str) -> String {
    let mut out = String::new();
    if element.content.paragraphs.is_empty() {
        let lines: Vec<&str> = fallback_text.split('\n').collect();
        if lines.is_empty() {
            return "<a:p><a:endParaRPr lang=\"en-US\"/></a:p>".to_string();
        }
        for line in lines {
            out.push_str(&render_export_paragraph(element, &crate::types::TextParagraph {
                runs: vec![crate::types::TextRun { text: line.to_string(), ..Default::default() }],
                ..Default::default()
            }));
        }
        return out;
    }
    for paragraph in &element.content.paragraphs {
        out.push_str(&render_export_paragraph(element, paragraph));
    }
    out
}

fn export_align(value: &str) -> Option<&'static str> {
    match value.trim().to_ascii_lowercase().as_str() {
        "left" | "start" | "l" => Some("l"),
        "center" | "centre" | "middle" | "ctr" => Some("ctr"),
        "right" | "end" | "r" => Some("r"),
        "justify" | "just" | "dist" => Some("just"),
        _ => None,
    }
}

fn export_run_xml(element: &SlideElement, run: &crate::types::TextRun) -> String {
    if run.text.is_empty() {
        return String::new();
    }
    let font_size = run
        .font_size
        .or(element.style.font_size)
        .filter(|value| value.is_finite() && *value > 0.0)
        .unwrap_or(18.0);
    let scale = run
        .font_scale
        .filter(|value| value.is_finite() && *value > 0.0)
        .unwrap_or(1.0);
    let sz = (font_size * scale * 75.0).round() as i32;
    let color = hex_color(run.color.as_ref().or(element.style.color.as_ref()), "000000");
    let font_family = xml_escape(&crate::identity::ppt_font(
        run.font_family
            .as_deref()
            .or(element.style.font_family.as_deref()),
    ));
    let bold = match run.bold {
        Some(true) => " b=\"1\"".to_string(),
        Some(false) => " b=\"0\"".to_string(),
        None => {
            if element.style.font_weight.as_deref() == Some("bold") {
                " b=\"1\"".to_string()
            } else {
                String::new()
            }
        }
    };
    let italic = match run.italic {
        Some(true) => " i=\"1\"".to_string(),
        Some(false) => " i=\"0\"".to_string(),
        None => {
            if element.style.font_style.as_deref() == Some("italic") {
                " i=\"1\"".to_string()
            } else {
                String::new()
            }
        }
    };
    let underline = if run.underline == Some(true) {
        " u=\"sng\""
    } else {
        ""
    };
    let mut xml = String::new();
    for (index, segment) in run.text.split('\n').enumerate() {
        if index > 0 {
            xml.push_str("<a:br/>");
        }
        if segment.is_empty() {
            continue;
        }
        xml.push_str(&format!(
            "<a:r><a:rPr lang=\"en-US\" sz=\"{sz}\"{bold}{italic}{underline}><a:solidFill><a:srgbClr val=\"{color}\"/></a:solidFill><a:latin typeface=\"{font_family}\"/></a:rPr><a:t>{}</a:t></a:r>",
            xml_escape(segment)
        ));
    }
    xml
}

fn render_export_paragraph(element: &SlideElement, paragraph: &crate::types::TextParagraph) -> String {
    let align = paragraph
        .align
        .as_deref()
        .or(element.style.text_align.as_deref())
        .and_then(export_align);
    let rtl = paragraph.rtl.unwrap_or(element.style.rtl.unwrap_or(false));
    let bullet = paragraph.bullet.as_deref().or(element.style.bullet.as_deref());
    let line_height = paragraph.line_height.or(element.style.line_height);
    let mut ppr_attrs = String::new();
    if let Some(align) = align {
        ppr_attrs.push_str(&format!(" algn=\"{align}\""));
    }
    if rtl {
        ppr_attrs.push_str(" rtl=\"1\"");
    }
    let mut ppr_children = String::new();
    if let Some(value) = line_height.filter(|value| value.is_finite() && *value > 0.0) {
        let pct = (value * 100_000.0).round() as i64;
        ppr_children.push_str(&format!(
            "<a:lnSpc><a:spcPct val=\"{pct}\"/></a:lnSpc>"
        ));
    }
    if let Some(bullet) = bullet {
        if !bullet.is_empty() {
            if bullet == "auto" || paragraph.numbered == Some(true) {
                ppr_children.push_str("<a:buAutoNum type=\"arabicPeriod\"/>");
            } else {
                ppr_children.push_str(&format!(
                    "<a:buFont typeface=\"Arial\"/><a:buChar char=\"{}\"/>",
                    xml_escape(bullet)
                ));
            }
        }
    }
    let ppr = if ppr_attrs.is_empty() && ppr_children.is_empty() {
        String::new()
    } else if ppr_children.is_empty() {
        format!("<a:pPr{ppr_attrs}/>")
    } else {
        format!("<a:pPr{ppr_attrs}>{ppr_children}</a:pPr>")
    };
    let mut runs = String::new();
    for run in &paragraph.runs {
        runs.push_str(&export_run_xml(element, run));
    }
    runs.push_str("<a:endParaRPr lang=\"en-US\"/>");
    format!("<a:p>{ppr}{runs}</a:p>")
}

/// XML for one slide part. Also used by the add-slide surgery (#3268), so a
/// slide created in the editor has the same shapes as one exported whole.
pub(super) fn slide_xml(
    slide: &Slide,
    images: &mut Vec<ImagePart>,
    charts: &mut Vec<ChartPart>,
) -> String {
    let bg = hex_color(slide.background.color.as_ref(), "FFFFFF");
    let mut shapes = String::new();
    let mut emitted: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for (i, element) in slide.elements.iter().enumerate() {
        // The group root already owns nonvisual id 1; shapes start at 2 so
        // every drawing object on the slide has a unique p:cNvPr/@id.
        let id = i + 2;
        // #2457 — the old "Tables/charts have no native shape writer here"
        // degradation is gone: tables become native a:tbl graphicFrames and
        // charts become real chart parts with cached series, never text boxes.
        let shape_xml = if table::is_table_element(element) {
            table::table_shape_xml(element, id)
        } else if chart::is_chart_element(element) {
            chart::chart_frame_xml(element, id, charts)
        } else {
            if matches!(element.element_type.as_str(), "table" | "chart") {
                // No structured data to write: keep any title text visible and
                // say so in the log instead of inventing a flattened data dump.
                log::warn!(
                    "pptx export: {} element '{}' has no structured data",
                    element.element_type,
                    element.id
                );
            }
            slide_shape_xml(element, id, images)
        };
        if !shape_xml.is_empty() {
            emitted.insert(element.id.clone());
        }
        shapes.push_str(&shape_xml);
    }
    // #4850 — process diagrams follow ordinary elements as native shapes and
    // glued connectors, never flattened images or SmartArt parts.
    let first_diagram_id = slide.elements.len() + 2;
    if let Ok((diagram_xml, _used)) =
        super::diagram::slide_diagram_xml(slide, first_diagram_id)
    {
        shapes.push_str(&diagram_xml);
    }
    let transition = super::timing_export::transition_xml(slide);
    let plan = timing_plan_for_slide(slide, &emitted);
    let timing = super::timing_export::timing_xml(&plan);
    let hidden = if slide.hidden { " show=\"0\"" } else { "" };
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <p:sld xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\" xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"{hidden}>\
         <p:cSld><p:bg><p:bgPr><a:solidFill><a:srgbClr val=\"{bg}\"/></a:solidFill><a:effectLst/></p:bgPr></p:bg>\
         <p:spTree><p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>\
         <p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"0\" cy=\"0\"/></a:xfrm></p:grpSpPr>\
         {shapes}</p:spTree></p:cSld><p:clrMapOvr><a:overrideClrMapping/></p:clrMapOvr>{transition}{timing}</p:sld>"
    )
}

fn animation_ms(value: f64, duration: bool) -> Option<i64> {
    if !value.is_finite() {
        return None;
    }
    let ms = (value * 1000.0).round();
    if !ms.is_finite() || ms < 0.0 || ms > crate::timeline::MAX_MS as f64 {
        return None;
    }
    if duration && ms <= 0.0 {
        return None;
    }
    Some(ms as i64)
}

/// Builds the shared planner input from the slide's current paint order and
/// resolves every target element id to its emitted `p:cNvPr` shape id.
fn timing_plan_for_slide(
    slide: &Slide,
    emitted: &std::collections::BTreeSet<String>,
) -> TimelinePlan {
    let elements: Vec<TimelineElement> = slide
        .elements
        .iter()
        .enumerate()
        .map(|(index, element)| TimelineElement {
            id: element.id.clone(),
            shape_id: (index + 2) as u32,
        })
        .collect();
    let mut effects = Vec::new();
    for (element_index, element) in slide.elements.iter().enumerate() {
        if !emitted.contains(&element.id) {
            continue;
        }
        for (animation_index, animation) in element.animations.iter().enumerate() {
            if crate::timeline::normalize_effect(&animation.animation_type).is_none()
                || crate::timeline::normalize_trigger(&animation.trigger).is_none()
            {
                continue;
            }
            let Some(duration_ms) = animation_ms(animation.duration, true) else {
                continue;
            };
            let Some(delay_ms) = animation_ms(animation.delay, false) else {
                continue;
            };
            effects.push(TimelineEffectInput {
                id: format!("fx_{element_index}_{animation_index}"),
                target_id: element.id.clone(),
                effect: animation.animation_type.clone(),
                trigger: animation.trigger.clone(),
                duration_ms,
                delay_ms,
            });
        }
    }
    match plan_slide_timeline(&TimelineInput { elements, effects }) {
        Ok(plan) => plan,
        Err(_) => TimelinePlan {
            total_ms: 0,
            elements: Vec::new(),
            effects: Vec::new(),
        },
    }
}

/// Serialize a presentation to a valid `.pptx` byte stream.
pub fn export_to_pptx(presentation: &Presentation) -> Result<Vec<u8>, String> {
    for (index, slide) in presentation.slides.iter().enumerate() {
        super::diagram::validate_slide(slide).map_err(|error| {
            format!(
                "slide {} diagram is invalid ({}): {error}",
                index + 1,
                error.code()
            )
        })?;
    }
    let sections = crate::sections::normalize_requested(&presentation.slides, &presentation.sections)?;
    let slide_count = presentation.slides.len();
    let notes: Vec<bool> = presentation
        .slides
        .iter()
        .map(|s| {
            s.notes
                .as_deref()
                .map(|n| !n.trim().is_empty())
                .unwrap_or(false)
        })
        .collect();
    let chart_count = presentation
        .slides
        .iter()
        .flat_map(|slide| slide.elements.iter())
        .filter(|element| chart::is_chart_element(*element))
        .count();
    let any_notes = notes.iter().any(|flag| *flag);

    let mut buf = Cursor::new(Vec::new());
    {
        let mut zip = ZipWriter::new(&mut buf);
        let opts =
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

        let write_part = |zip: &mut ZipWriter<&mut Cursor<Vec<u8>>>,
                          name: &str,
                          data: &str|
         -> Result<(), String> {
            zip.start_file(name, opts)
                .map_err(|e| format!("zip start {name}: {e}"))?;
            zip.write_all(data.as_bytes())
                .map_err(|e| format!("zip write {name}: {e}"))?;
            Ok(())
        };

        write_part(
            &mut zip,
            "[Content_Types].xml",
            &super::notes_export::ensure_notes_content_types(
                static_parts::content_types_xml(slide_count, &notes, chart_count),
                slide_count,
                &notes,
            ),
        )?;
        write_part(&mut zip, "_rels/.rels", &static_parts::root_rels_xml())?;
        let mut presentation_manifest = static_parts::presentation_xml_with_sections(
            slide_count,
            crate::layouts::page_for_presentation(presentation),
            &sections,
        );
        if any_notes {
            presentation_manifest =
                super::notes_export::insert_notes_master_id(presentation_manifest);
        }
        write_part(&mut zip, "ppt/presentation.xml", &presentation_manifest)?;
        let mut presentation_rels = static_parts::presentation_rels_xml(slide_count, &[]);
        if any_notes {
            presentation_rels = super::notes_export::attach_notes_master(presentation_rels);
            write_part(
                &mut zip,
                "ppt/notesMasters/notesMaster1.xml",
                &super::notes_export::notes_master_xml(),
            )?;
            write_part(
                &mut zip,
                "ppt/notesMasters/_rels/notesMaster1.xml.rels",
                &super::notes_export::notes_master_rels_xml(),
            )?;
        }
        write_part(
            &mut zip,
            "ppt/_rels/presentation.xml.rels",
            &presentation_rels,
        )?;
        write_part(&mut zip, "ppt/theme/theme1.xml", &static_parts::theme_xml())?;
        write_part(
            &mut zip,
            "ppt/slideMasters/slideMaster1.xml",
            &static_parts::slide_master_xml(),
        )?;
        write_part(
            &mut zip,
            "ppt/slideMasters/_rels/slideMaster1.xml.rels",
            &static_parts::slide_master_rels_xml(),
        )?;
        write_part(
            &mut zip,
            "ppt/slideLayouts/slideLayout1.xml",
            &static_parts::slide_layout_xml(),
        )?;
        write_part(
            &mut zip,
            "ppt/slideLayouts/_rels/slideLayout1.xml.rels",
            &static_parts::slide_layout_rels_xml(),
        )?;

        let mut chart_sequence = 0usize;
        for (i, slide) in presentation.slides.iter().enumerate() {
            let mut images: Vec<ImagePart> = Vec::new();
            let mut charts: Vec<ChartPart> = Vec::new();
            let slide_xml = slide_xml(slide, &mut images, &mut charts);
            for (offset, chart) in charts.iter_mut().enumerate() {
                chart.file_name = format!("chart{}.xml", chart_sequence + offset + 1);
            }
            chart_sequence += charts.len();
            let n = i + 1;
            // Media names are package-wide; suffixing the slide keeps two
            // slides from writing the same `ppt/media/image1.*` zip entry.
            for (j, img) in images.iter_mut().enumerate() {
                img.file_name = format!("image{n}_{}.{}", j + 1, img.ext);
            }
            write_part(&mut zip, &format!("ppt/slides/slide{n}.xml"), &slide_xml)?;
            let mut slide_rels = static_parts::slide_rels_xml(&images, &charts);
            if notes[i] {
                slide_rels = super::notes_export::attach_notes_to_slide(slide_rels, n);
            }
            write_part(
                &mut zip,
                &format!("ppt/slides/_rels/slide{n}.xml.rels"),
                &slide_rels,
            )?;

            for img in &images {
                let name = format!("ppt/media/{}", img.file_name);
                zip.start_file(&name, opts)
                    .map_err(|e| format!("zip start {name}: {e}"))?;
                zip.write_all(&img.bytes)
                    .map_err(|e| format!("zip write {name}: {e}"))?;
            }

            for chart in &charts {
                let name = format!("ppt/charts/{}", chart.file_name);
                write_part(&mut zip, &name, &chart.xml)?;
            }

            if notes[i] {
                if let Some(ref note_text) = slide.notes {
                    write_part(
                        &mut zip,
                        &format!("ppt/notesSlides/notesSlide{n}.xml"),
                        &super::notes_export::notes_slide_xml(note_text),
                    )?;
                    write_part(
                        &mut zip,
                        &format!("ppt/notesSlides/_rels/notesSlide{n}.xml.rels"),
                        &super::notes_export::notes_slide_rels_xml(n),
                    )?;
                }
            }
        }

        zip.finish().map_err(|e| format!("zip finish: {e}"))?;
    }

    Ok(buf.into_inner())
}
