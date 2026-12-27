//! Stage one new top-level PNG transactionally; copy every unrelated ZIP entry.
use super::super::{alignment::align_slides, model::model_slides, source::SourceTexts};
use super::picture_png::validate_png;
use crate::ooxml::package::{part_names, read_part_text, rewrite_package_editing, PackageEdits};
use crate::ooxml::xml::{attr_unprefixed, element_matches, Document, DRAWING_NS, PRESENTATION_NS};
use crate::types::{Presentation, SlideElement};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use botslides_core::picture::{plan_picture_placement, PictureRequest, Rect, MAX_PNG_BYTES};
use std::collections::BTreeSet;

fn read(package: &[u8], name: &str) -> Result<String, String> {
    read_part_text(package, name)?.ok_or_else(|| "picture_source_unreadable".into())
}

fn append(xml: &str, local: &str, body: &str) -> Result<String, String> {
    let doc = Document::parse(xml).map_err(|_| "picture_source_unreadable")?;
    let node = doc
        .elements
        .iter()
        .find(|e| e.local == local)
        .ok_or("picture_source_unreadable")?;
    if node.self_closing {
        let head = xml[node.start..node.open_end]
            .strip_suffix("/>")
            .ok_or("picture_source_unreadable")?;
        return Ok(format!(
            "{}{}>{}</{}>{}",
            &xml[..node.start],
            head,
            body,
            node.qname,
            &xml[node.end..]
        ));
    }
    let at = node.close_start.ok_or("picture_source_unreadable")?;
    Ok(format!("{}{}{}", &xml[..at], body, &xml[at..]))
}

fn next_name(names: &BTreeSet<String>, prefix: &str, suffix: &str) -> Result<String, String> {
    for n in 1..=names.len().saturating_add(1) {
        let candidate = format!("{prefix}{n}{suffix}");
        if !names.contains(&candidate) {
            return Ok(candidate);
        }
    }
    Err("picture_id_budget".into())
}

fn bytes(element: &SlideElement) -> Result<Vec<u8>, String> {
    let source = element
        .content
        .src
        .as_deref()
        .ok_or("picture_source_unavailable")?;
    let encoded = source
        .strip_prefix("data:image/png;base64,")
        .ok_or("picture_unsupported_source")?;
    if encoded.len() > MAX_PNG_BYTES.div_ceil(3) * 4 {
        return Err("picture_byte_budget".into());
    }
    let decoded = STANDARD
        .decode(encoded)
        .map_err(|_| "picture_invalid_png")?;
    validate_png(&decoded)?;
    Ok(decoded)
}

/// Must run only after authorized source/deck reads, before preserve_pptx. The
/// result is staged memory, never published here. A caller must refuse the
/// whole save on error and retain the prior source and recoverable draft.
pub fn stage_picture_insertions(
    original: &[u8],
    presentation: &Presentation,
) -> Result<Vec<u8>, String> {
    // This operation is an additive PNG capability, not a replacement source
    // validator. Leave legacy import/alignment diagnostics to the preserve
    // path until an actual additional embedded PNG has been established.
    let Ok(baseline) = super::super::import::load_pptx(original) else {
        return Ok(original.to_vec());
    };
    let old_images: Vec<_> = baseline
        .slides
        .iter()
        .flat_map(|s| &s.elements)
        .filter(|e| e.element_type == "image")
        .collect();
    let new_images: Vec<_> = presentation
        .slides
        .iter()
        .flat_map(|s| &s.elements)
        .filter(|e| e.element_type == "image")
        .collect();
    if new_images.len() <= old_images.len() {
        return Ok(original.to_vec());
    }
    let mut matched = vec![false; old_images.len()];
    let mut png_intent = false;
    for image in new_images {
        if let Some(index) = old_images
            .iter()
            .enumerate()
            .position(|(index, old)| !matched[index] && same_image(old, image))
        {
            matched[index] = true;
        } else if image
            .content
            .src
            .as_deref()
            .is_some_and(|s| s.starts_with("data:image/png;base64,"))
        {
            png_intent = true;
        }
    }
    if !png_intent {
        return Ok(original.to_vec());
    }
    let Ok(parsed) = crate::ooxml::load_pptx_preserving(original) else {
        return Ok(original.to_vec());
    };
    let source = SourceTexts::of(&parsed);
    let models = model_slides(presentation);
    let aligned = align_slides(&source, &models);
    if aligned.is_ambiguous() {
        return Err("picture_slide_ambiguous".into());
    }
    let mut staged = None;
    for (model_index, source_index) in &aligned.pairs {
        let slide = &presentation.slides[*model_index];
        let old = &baseline.slides[*source_index];
        let images: Vec<_> = slide
            .elements
            .iter()
            .filter(|e| e.element_type == "image")
            .collect();
        let prior: Vec<_> = old
            .elements
            .iter()
            .filter(|e| e.element_type == "image")
            .collect();
        if images.len() <= prior.len() {
            continue;
        }
        if staged.is_some() || images.len() != prior.len() + 1 {
            return Err("picture_insert_budget".into());
        }
        // Old image order, bytes and geometry must survive. Only one new image
        // may be interleaved; otherwise refuse rather than guess at identity.
        let mut cursor = 0;
        let mut added = None;
        for image in images {
            if prior.get(cursor).is_some_and(|p| same_image(p, image)) {
                cursor += 1;
            } else if added.replace(image).is_some() {
                return Err("picture_source_changed".into());
            }
        }
        if cursor != prior.len() {
            return Err("picture_source_changed".into());
        }
        let image = added.ok_or("picture_source_changed")?;
        if image.rotation != 0.0
            || image
                .content
                .crop
                .as_ref()
                .is_some_and(|c| !c.is_identity())
        {
            return Err("picture_transform_unsupported".into());
        }
        let png = bytes(image)?;
        let (sw, sh) =
            super::super::import::read_pptx_slide_size(original).ok_or("picture_invalid_bounds")?;
        let plan = plan_picture_placement(&PictureRequest {
            header: png[..33].to_vec(),
            byte_len: png.len(),
            slide_width: sw,
            slide_height: sh,
            bounds: Rect {
                x: image.x,
                y: image.y,
                width: image.width,
                height: image.height,
            },
            exact: true,
        })?;
        let part = &source.slides[*source_index].part;
        let xml = read(original, part)?;
        let doc = Document::parse(&xml).map_err(|_| "picture_source_unreadable")?;
        let (tree_i, tree) = doc
            .elements
            .iter()
            .enumerate()
            .find(|(_, e)| element_matches(e, "spTree", PRESENTATION_NS))
            .ok_or("picture_source_unreadable")?;
        let draws: Vec<_> = doc
            .children(tree_i)
            .filter(|(_, e)| {
                matches!(
                    e.local.as_str(),
                    "sp" | "pic" | "graphicFrame" | "grpSp" | "cxnSp"
                )
            })
            .collect();
        if draws.iter().any(|(_, e)| e.local == "grpSp") || slide.elements.len() != draws.len() + 1
        {
            return Err("picture_stacking_unsupported".into());
        }
        let index = slide
            .elements
            .iter()
            .position(|e| std::ptr::eq(e, image))
            .ok_or("picture_stacking_unsupported")?;
        let at = draws
            .get(index)
            .map(|(_, e)| e.start)
            .or(tree.close_start)
            .ok_or("picture_source_unreadable")?;
        let used_ids: BTreeSet<String> = doc
            .elements
            .iter()
            .filter(|e| e.local == "cNvPr")
            .filter_map(|e| attr_unprefixed(e, "id").map(str::to_string))
            .collect();
        let id = next_name(&used_ids, "", "")?;
        let names: BTreeSet<_> = part_names(original)?.into_iter().collect();
        let media = next_name(&names, "ppt/media/image", ".png")?;
        let base = part.rsplit('/').next().ok_or("picture_source_unreadable")?;
        let directory = part.rsplit_once('/').ok_or("picture_source_unreadable")?.0;
        let rel_part = format!("{directory}/_rels/{base}.rels");
        let rel_xml = read_part_text(original, &rel_part)?.unwrap_or_else(|| "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"/>".into());
        let rel_doc = Document::parse(&rel_xml).map_err(|_| "picture_source_unreadable")?;
        let rel_ids = rel_doc
            .elements
            .iter()
            .filter_map(|e| attr_unprefixed(e, "Id").map(str::to_string))
            .collect();
        let rid = next_name(&rel_ids, "rId", "")?;
        let alt = image.content.alt.as_deref().unwrap_or("");
        let escape = super::xml_escape;
        let picture = format!("<p:pic xmlns:p=\"{PRESENTATION_NS}\" xmlns:a=\"{DRAWING_NS}\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><p:nvPicPr><p:cNvPr id=\"{id}\" name=\"{}\" descr=\"{}\"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed=\"{rid}\"/><a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr><a:xfrm><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr></p:pic>", escape(&format!("gb-picture:{}", image.id)), escape(alt), plan.x, plan.y, plan.cx, plan.cy);
        let mut new_xml = xml.clone();
        new_xml.insert_str(at, &picture);
        let relation = format!("<Relationship xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\" Id=\"{rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"../media/{}\"/>", media.rsplit('/').next().ok_or("picture_id_budget")?);
        let rels = append(&rel_xml, "Relationships", &relation)?;
        let types = read(original, "[Content_Types].xml")?;
        let type_doc = Document::parse(&types).map_err(|_| "picture_source_unreadable")?;
        let png_default = type_doc.elements.iter().any(|entry| {
            entry.local == "Default"
                && attr_unprefixed(entry, "Extension").is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
                && attr_unprefixed(entry, "ContentType") == Some("image/png")
        });
        let mut edits = PackageEdits::new();
        edits.put(part, new_xml.into_bytes());
        if !png_default {
            let override_xml = format!("<Override xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\" PartName=\"/{media}\" ContentType=\"image/png\"/>");
            let updated = append(&types, "Types", &override_xml)?;
            edits.put("[Content_Types].xml", updated.into_bytes());
        }
        if names.contains(&rel_part) {
            edits.put(&rel_part, rels.into_bytes());
        } else {
            edits.add(&rel_part, rels.into_bytes());
        }
        edits.add(&media, png);
        let candidate = rewrite_package_editing(original, &edits)?;
        let reopened =
            super::super::import::load_pptx(&candidate).map_err(|_| "picture_reopen_failed")?;
        let reopened_slide = reopened
            .slides
            .get(*source_index)
            .ok_or("picture_reopen_failed")?;
        let reopened_images: Vec<_> = reopened_slide
            .elements
            .iter()
            .filter(|e| e.element_type == "image")
            .collect();
        if reopened_images.len() != prior.len() + 1
            || reopened_images
                .iter()
                .filter(|e| same_image(e, image))
                .count()
                != 1
        {
            return Err("picture_reference_invalid".into());
        }
        staged = Some(candidate);
    }
    Ok(staged.unwrap_or_else(|| original.to_vec()))
}

fn same_image(a: &SlideElement, b: &SlideElement) -> bool {
    a.content.src == b.content.src
        && (a.x - b.x).abs() < 0.01
        && (a.y - b.y).abs() < 0.01
        && (a.width - b.width).abs() < 0.01
        && (a.height - b.height).abs() < 0.01
        && (a.rotation - b.rotation).abs() < 0.01
        && a.content.crop == b.content.crop
}

#[cfg(test)]
#[path = "picture_insert_tests.rs"]
mod tests;
