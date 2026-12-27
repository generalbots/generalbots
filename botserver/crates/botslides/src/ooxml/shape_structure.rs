//! Shape insert/remove structural surgery for one slide part (#3268, #4695).
//!
//! Insert anchors and removals are addressed by persisted `p:cNvPr/@id` when
//! the source names one; missing or duplicated ids fail closed, and the
//! positional fallback is used only when the id is explicitly absent.

use super::edits::{apply_edits, emu_value, Edit};
use super::format_patch::{plan_shape_fill, plan_shape_format};
use super::paragraphs::render_paragraph;
use super::plan::{GeometryPx, ShapeInsert, ShapeStructure};
use super::scan::{attribute_text, escape_xml, find_open, Shape};
use super::xml::Document;

/// Applies the shape removals and insertions of one slide part.
pub(crate) fn apply_shape_structure(
    xml: &str,
    shapes: &[Shape],
    timing: &super::timing::TimingInfo,
    structure: &ShapeStructure,
    part: &str,
    edits: &mut Vec<Edit>,
    seq: &mut usize,
) -> Result<(), String> {
    if let Some(issue) = super::scan::shape_identity_issue(xml) {
        return Err(format!("{part}: {}", issue.describe()));
    }
    for removed in &structure.removed {
        let shape_index =
            resolve_shape_index(part, shapes, removed.shape, removed.shape_id, "remove")?;
        let shape = shapes.get(shape_index).ok_or_else(|| {
            format!("{part}: shape {shape_index} is not in the source package")
        })?;
        let dependency = shape
            .id
            .map(|id| timing.dependency_summary(id))
            .filter(|summary| summary.referenced);
        if let Some(summary) = dependency {
            let kind = summary.object_type.unwrap_or("shape");
            let content: String = summary.content_signature.unwrap_or("").chars().take(64).collect();
            return Err(format!(
                "{part}: shape {shape_index} ({kind}, stack {:?}, groups {:?}, build {:?}, transitions {}, triggers {}, timing links {}) with content {content:?} is referenced by slide timing or connector dependencies and cannot be removed",
                summary.stacking_order,
                summary.parent_groups,
                summary.build_order,
                summary.transition_count,
                summary.trigger_count,
                summary.timing_node_link_count
            ));
        }
        edits.push(Edit::new(shape.start, shape.end, String::new(), *seq));
        *seq = seq.saturating_add(1);
    }
    let first_id = next_shape_id(xml, timing)?;
    for (index, insert) in structure.inserted.iter().enumerate() {
        let offset = u32::try_from(index)
            .map_err(|_| format!("{part}: too many inserted shapes"))?;
        let id = first_id.checked_add(offset).ok_or_else(|| {
            format!("{part}: no free nonvisual shape id remains")
        })?;
        let (rendered, position) = if insert.anchor == usize::MAX && insert.anchor_id.is_none() {
            let template = fresh_text_template();
            let rendered = render_shape(&template, insert, id)?;
            let position = sp_tree_insert_position(xml)?;
            (rendered, position)
        } else {
            let anchor_index = resolve_shape_index(
                part,
                shapes,
                insert.anchor,
                insert.anchor_id,
                "insert anchor",
            )?;
            let anchor = shapes.get(anchor_index).ok_or_else(|| {
                format!("{part}: no shape {anchor_index} to clone for a new shape")
            })?;
            let template = xml.get(anchor.start..anchor.end).ok_or_else(|| {
                format!("{part}: shape {anchor_index} is outside the slide XML")
            })?;
            let rendered = render_shape(template, insert, id)?;
            let position = if insert.after {
                anchor.end
            } else {
                anchor.start
            };
            (rendered, position)
        };
        edits.push(Edit::insert(position, rendered, *seq));
        *seq = seq.saturating_add(1);
    }
    Ok(())
}

/// Resolves a persisted shape id first; positional fallback is only for
/// explicitly id-less (legacy) plans. Missing or duplicate ids fail closed.
fn resolve_shape_index(
    part: &str,
    shapes: &[Shape],
    shape_index: usize,
    shape_id: Option<u32>,
    role: &str,
) -> Result<usize, String> {
    if let Some(id) = shape_id {
        let mut matches = shapes
            .iter()
            .enumerate()
            .filter(|(_, shape)| shape.id == Some(id))
            .map(|(index, _)| index);
        let first = matches.next();
        if matches.next().is_some() {
            return Err(format!(
                "{part}: {role} shape id {id} is ambiguous because it appears more than once"
            ));
        }
        return first.ok_or_else(|| {
            format!("{part}: {role} shape id {id} is not in the source package")
        });
    }
    if shape_index < shapes.len() {
        Ok(shape_index)
    } else {
        Err(format!(
            "{part}: {role} shape {shape_index} is not in the source package"
        ))
    }
}

/// The first free nonvisual shape id of the part: above every shape/group id
/// and every timing/build/connector/trigger reference, so a cloned shape can
/// neither repeat an id nor inherit an effect (#4260). Ids are scoped per slide.
fn next_shape_id(xml: &str, timing: &super::timing::TimingInfo) -> Result<u32, String> {
    let mut highest = timing.highest_shape_id().unwrap_or(1).max(1);
    highest = highest.max(next_shape_id_legacy(xml));
    highest
        .checked_add(1)
        .ok_or_else(|| "no free nonvisual shape id remains on the slide".to_string())
}

fn next_shape_id_legacy(xml: &str) -> u32 {
    let mut highest = 1u32;
    let mut cursor = 0;
    while let Some(at) = find_open(xml, cursor, "<p:cNvPr") {
        let Some(tag_end) = xml[at..].find('>') else {
            break;
        };
        let tag = &xml[at..=at + tag_end];
        if let Some(id) = attribute_text(tag, "id").and_then(|id| id.trim().parse::<u32>().ok()) {
            highest = highest.max(id);
        }
        cursor = at + tag_end + 1;
    }
    highest
}

fn fresh_text_template() -> String {
    "<p:sp><p:nvSpPr><p:cNvPr id=\"1\" name=\"Shape\"/><p:cNvSpPr txBox=\"1\"/><p:nvPr/></p:nvSpPr>\
     <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"12700\" cy=\"12700\"/></a:xfrm>\
     <a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom><a:noFill/></p:spPr>\
     <p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t></a:t></a:r></a:p></p:txBody></p:sp>"
        .to_string()
}

fn sp_tree_insert_position(xml: &str) -> Result<usize, String> {
    if let Ok(document) = Document::parse(xml) {
        for element in &document.elements {
            if element.local == "spTree" {
                if let Some(close) = element.close_start {
                    return Ok(close);
                }
                return Ok(element.end);
            }
        }
    }
    xml.rfind("</p:spTree>")
        .ok_or_else(|| "the slide has no p:spTree to insert a shape into".to_string())
}

/// A clone of `template` carrying the model's paragraphs and rectangle.
fn render_shape(template: &str, insert: &ShapeInsert, id: u32) -> Result<String, String> {
    let mut clone = render_text_body(template, &insert.paragraphs)?;
    if let Some(geometry) = insert.geometry {
        clone = write_geometry(&clone, geometry)?;
    }
    if let Some(desired) = &insert.format {
        // The clone starts with the anchor's formatting: the canvas value is
        // written over it so the new shape looks like the editor shows it.
        if let Some(format) = super::scan::scan_shapes(&clone).first().map(|s| s.format.clone()) {
            let edits: Vec<Edit> = plan_shape_format(&clone, &format, desired)
                .into_iter()
                .map(|edit| Edit::new(edit.start, edit.end, edit.replacement, 0))
                .collect();
            if !edits.is_empty() {
                clone = apply_edits(&clone, edits)?;
            }
        }
    }
    if let Some(fill) = &insert.fill {
        let scanned = super::scan::scan_shapes(&clone);
        let shape = scanned
            .first()
            .ok_or_else(|| "a new shape clone could not be scanned for fill".to_string())?;
        if let Some(edit) = plan_shape_fill(&clone, shape, fill)? {
            let edits = vec![Edit::new(edit.start, edit.end, edit.replacement, 0)];
            clone = apply_edits(&clone, edits)?;
        }
    }
    Ok(assign_id(&clone, id))
}

/// Replaces the paragraphs of a `p:sp` clone, keeping `a:bodyPr`, `a:lstStyle`
/// and every property of the paragraph the clone borrows.
fn render_text_body(template: &str, lines: &[String]) -> Result<String, String> {
    let texts: Vec<&str> = if lines.is_empty() {
        vec![""]
    } else {
        lines.iter().map(|line| line.as_str()).collect()
    };
    let Some(open) = find_open(template, 0, "<p:txBody") else {
        // A shape without a text body (a plain rectangle) gains one; a
        // `p:txBody` is the last child of `p:sp` by schema.
        let close = template
            .rfind("</p:sp>")
            .ok_or_else(|| "a shape clone does not close with </p:sp>".to_string())?;
        let body: String = texts
            .iter()
            .map(|text| format!("<a:p><a:r><a:t>{}</a:t></a:r></a:p>", escape_xml(text)))
            .collect();
        return Ok(format!(
            "{}<p:txBody><a:bodyPr/>{body}</p:txBody>{}",
            template.get(..close).unwrap_or(template),
            template.get(close..).unwrap_or("")
        ));
    };
    let Some(tag_end) = template[open..].find('>') else {
        return Err("a shape clone has an unterminated p:txBody".to_string());
    };
    let head_end = open + tag_end + 1;
    let close = template
        .rfind("</p:txBody>")
        .ok_or_else(|| "a shape clone has no closing p:txBody".to_string())?;
    if close < head_end {
        return Err("a shape clone has an empty p:txBody".to_string());
    }
    let head = template.get(..head_end).unwrap_or(template);
    let inner = template.get(head_end..close).unwrap_or("");
    // Everything before the first paragraph (`a:bodyPr`, `a:lstStyle`) is kept.
    let prefix = match find_open(inner, 0, "<a:p") {
        Some(at) => inner.get(..at).unwrap_or(""),
        None => inner,
    };
    let paragraph_template = inner
        .get(prefix.len()..)
        .and_then(|rest| find_open(rest, 0, "<a:p").map(|at| &rest[at..]));
    let rendered: String = texts
        .iter()
        .map(|text| match paragraph_template.and_then(|block| paragraph_block(block)) {
            Some(block) => render_paragraph(block, text),
            None => None,
        })
        .collect::<Option<Vec<String>>>()
        .map(|parts| parts.concat())
        .unwrap_or_else(|| {
            texts
                .iter()
                .map(|text| format!("<a:p><a:r><a:t>{}</a:t></a:r></a:p>", escape_xml(text)))
                .collect()
        });
    Ok(format!(
        "{head}{prefix}{rendered}</p:txBody>{}",
        template.get(close + "</p:txBody>".len()..).unwrap_or("")
    ))
}

/// One complete `<a:p …>…</a:p>` block at the start of `xml`.
fn paragraph_block(xml: &str) -> Option<&str> {
    let close = xml.find("</a:p>")? + "</a:p>".len();
    xml.get(..close)
}

/// Writes the model rectangle into the clone's `a:off`/`a:ext`.
fn write_geometry(clone: &str, geometry: GeometryPx) -> Result<String, String> {
    let shapes = super::scan::scan_shapes(clone);
    let shape = shapes
        .first()
        .ok_or_else(|| "a shape clone is not a p:sp".to_string())?;
    let source = shape
        .geometry
        .as_ref()
        .ok_or_else(|| "the cloned shape has no a:xfrm to write a rectangle into".to_string())?;
    let values = [geometry.x, geometry.y, geometry.width, geometry.height];
    let mut desired = [0i64; 4];
    for (index, value) in values.iter().enumerate() {
        desired[index] = emu_value(*value)
            .ok_or_else(|| "a shape clone geometry is outside the EMU range".to_string())?;
    }
    let ranges = [source.off.0, source.off.1, source.ext.0, source.ext.1];
    let current = [source.emu.0, source.emu.1, source.emu.2, source.emu.3];
    let lifted_min = emu_value(super::plan::MIN_EXTENT_PX).unwrap_or_default();
    let mut edits = Vec::new();
    for (index, range) in ranges.iter().enumerate() {
        let value = desired[index];
        if value == current[index] {
            continue;
        }
        if index >= 2 && current[index] <= 0 && value == lifted_min {
            continue;
        }
        edits.push(Edit::new(range.0, range.1, value.to_string(), index));
    }
    if edits.is_empty() {
        return Ok(clone.to_string());
    }
    apply_edits(clone, edits)
}

/// Gives the clone the next free shape id so the slide holds no duplicates.
fn assign_id(clone: &str, id: u32) -> String {
    if let Ok(document) = Document::parse(clone) {
        for element in &document.elements {
            if element.local != "cNvPr" {
                continue;
            }
            if let Some(attr) = element
                .attrs
                .iter()
                .find(|attr| attr.prefix.is_empty() && attr.local == "id")
            {
                if attr.value_start <= attr.value_end && attr.value_end <= clone.len() {
                    return format!(
                        "{}{}{}",
                        &clone[..attr.value_start],
                        id,
                        &clone[attr.value_end..]
                    );
                }
            }
        }
    }
    let Some(at) = find_open(clone, 0, "<p:cNvPr") else {
        return clone.to_string();
    };
    let Some((from, to)) = attribute_value_range_quoted(clone, at, "id") else {
        return clone.to_string();
    };
    format!("{}{}{}", &clone[..from], id, &clone[to..])
}

fn attribute_value_range_quoted(
    xml: &str,
    tag_start: usize,
    name: &str,
) -> Option<(usize, usize)> {
    let tag_end = xml[tag_start..].find('>')? + tag_start;
    let tag = &xml[tag_start..tag_end];
    let start = tag.find(name)?;
    let rest = &tag[start + name.len()..];
    let equal = rest.find('=')?;
    let after_equal = rest[equal + 1..].trim_start();
    let quote = after_equal.chars().next()?;
    if quote != '"' && quote != '\'' {
        return None;
    }
    let offset = rest[equal + 1..].len() - after_equal.len();
    let value_start = tag_start + start + name.len() + equal + 1 + offset + quote.len_utf8();
    let value_end = xml[value_start..tag_end].find(quote)? + value_start;
    Some((value_start, value_end))
}
