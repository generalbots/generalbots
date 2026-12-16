//! Structural preservation validation for DOCX body patches (#4256/#4257/#4258).
//!
//! The patcher is allowed to edit ordinary text runs only. Everything Word
//! uses to attach meaning to that text — revisions, comments, fields,
//! bookmarks, note links, section properties, numbering references and
//! floating anchors — is snapshotted before the patch and compared after it.

use std::collections::BTreeMap;

use crate::docx_fidelity::source::parse_source_paragraph;
use crate::math_omml_scan::{next_tag, tag_attr};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AnchorMark {
    pub name: String,
    pub tag: String,
    pub offset: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StructuralFingerprint {
    pub revisions: Vec<String>,
    pub simple_fields: Vec<String>,
    pub field_markers: Vec<String>,
    pub field_instructions: Vec<String>,
    pub comment_markers: Vec<String>,
    pub bookmark_markers: Vec<String>,
    pub note_references: Vec<String>,
    pub sections: Vec<String>,
    pub numbering_references: Vec<String>,
    pub floating_geometry: Vec<String>,
    pub logical_floating_objects: usize,
    pub paragraph_anchors: Vec<Vec<AnchorMark>>,
}

pub(crate) fn local_name(tag_body: &str) -> &str {
    let content = tag_body.strip_prefix('/').unwrap_or(tag_body);
    let name = content
        .split(|ch: char| ch.is_whitespace() || ch == '/' || ch == '>')
        .find(|part| !part.is_empty())
        .unwrap_or("");
    name.rsplit_once(':').map(|(_, local)| local).unwrap_or(name)
}

fn is_target(local: &str, targets: &[&str]) -> bool {
    targets.contains(&local)
}

fn tag_slices(xml: &str, targets: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    while let Some(tag) = next_tag(xml, pos) {
        pos = tag.end;
        if !tag.closing && is_target(tag.local, targets) {
            out.push(xml[tag.start..tag.end].to_string());
        }
    }
    out
}

pub(crate) fn outer_elements(xml: &str, targets: &[&str]) -> Vec<String> {
    let mut stack: Vec<(String, usize)> = Vec::new();
    let mut found: Vec<(usize, String)> = Vec::new();
    let mut pos = 0usize;
    while let Some(tag) = next_tag(xml, pos) {
        pos = tag.end;
        if !is_target(tag.local, targets) {
            continue;
        }
        if tag.self_closing {
            found.push((tag.start, xml[tag.start..tag.end].to_string()));
        } else if tag.closing {
            if let Some(index) = stack.iter().rposition(|(name, _)| name == tag.local) {
                let (_, start) = stack.remove(index);
                found.push((start, xml[start..tag.end].to_string()));
            }
        } else if tag.opening {
            stack.push((tag.local.to_string(), tag.start));
        }
    }
    found.sort_by_key(|(start, _)| *start);
    found.into_iter().map(|(_, raw)| raw).collect()
}

fn mask_t_text(fragment: &str) -> String {
    let mut out = String::with_capacity(fragment.len());
    let mut pos = 0usize;
    while let Some(tag) = next_tag(fragment, pos) {
        out.push_str(&fragment[pos..tag.start]);
        if tag.local == "t" && !tag.closing && !tag.self_closing {
            out.push_str(&fragment[tag.start..tag.end]);
            let mut scan = tag.end;
            let mut closed = None;
            while let Some(inner) = next_tag(fragment, scan) {
                scan = inner.end;
                if inner.local == "t" && inner.closing {
                    closed = Some(inner);
                    break;
                }
            }
            if let Some(close) = closed {
                out.push_str(&fragment[close.start..close.end]);
                pos = close.end;
            } else {
                pos = tag.end;
            }
            continue;
        }
        out.push_str(&fragment[tag.start..tag.end]);
        pos = tag.end;
    }
    out.push_str(&fragment[pos..]);
    out
}

/// Counts floating objects once per logical object: the fallback branch of an
/// `mc:AlternateContent` is not a second rendered shape.
pub fn count_logical_floating_objects(xml: &str) -> usize {
    let mut count = 0usize;
    let mut pos = 0usize;
    let mut fallback_depth = 0usize;
    while let Some(tag) = next_tag(xml, pos) {
        pos = tag.end;
        if tag.local == "Fallback" {
            if tag.closing {
                fallback_depth = fallback_depth.saturating_sub(1);
            } else if !tag.self_closing {
                fallback_depth += 1;
            }
            continue;
        }
        if fallback_depth == 0 && tag.local == "txbxContent" && !tag.closing && !tag.self_closing {
            count += 1;
        }
    }
    count
}

pub fn fingerprint_document(xml: &str) -> StructuralFingerprint {
    let floating_raw = outer_elements(xml, &["drawing", "pict", "anchor", "inline", "txbxContent"]);
    let floating_geometry = floating_raw
        .iter()
        .map(|fragment| mask_t_text(fragment))
        .collect();
    let spans = crate::docx_patch::scan_paragraphs(xml);
    let mut paragraph_anchors = Vec::with_capacity(spans.len());
    for span in &spans {
        let source = parse_source_paragraph(xml, span.start, span.end);
        paragraph_anchors.push(
            source
                .markers
                .iter()
                .map(|marker| AnchorMark {
                    name: marker.name.clone(),
                    tag: marker.tag.clone(),
                    offset: marker.offset,
                })
                .collect(),
        );
    }
    StructuralFingerprint {
        revisions: outer_elements(xml, &["ins", "del", "moveFrom", "moveTo"]),
        simple_fields: outer_elements(xml, &["fldSimple"]),
        field_markers: tag_slices(xml, &["fldChar"]),
        field_instructions: outer_elements(xml, &["instrText"]),
        comment_markers: tag_slices(
            xml,
            &["commentRangeStart", "commentRangeEnd", "commentReference"],
        ),
        bookmark_markers: tag_slices(xml, &["bookmarkStart", "bookmarkEnd"]),
        note_references: tag_slices(xml, &["footnoteReference", "endnoteReference"]),
        sections: outer_elements(xml, &["sectPr"]),
        numbering_references: outer_elements(xml, &["numPr"]),
        floating_geometry,
        logical_floating_objects: count_logical_floating_objects(xml),
        paragraph_anchors,
    }
}

pub(crate) fn attr_from_tag(tag: &str, name: &str) -> Option<String> {
    let body = tag
        .trim_start_matches('<')
        .trim_end_matches('>')
        .trim_end_matches('/');
    tag_attr(body, name).map(str::to_string)
}

pub fn validate_review_pairing(xml: &str) -> Result<(), String> {
    let spans = crate::docx_patch::scan_paragraphs(xml);
    let mut comment_starts = BTreeMap::new();
    let mut comment_ends = BTreeMap::new();
    let mut bookmark_starts = BTreeMap::new();
    let mut bookmark_ends = BTreeMap::new();
    for span in &spans {
        let parsed = parse_source_paragraph(xml, span.start, span.end);
        for marker in parsed.markers {
            let local = local_name(&marker.name);
            let id = attr_from_tag(&marker.tag, "w:id").unwrap_or_default();
            match local {
                "commentRangeStart" => {
                    comment_starts.insert(id, marker.offset);
                }
                "commentRangeEnd" => {
                    comment_ends.insert(id, marker.offset);
                }
                "bookmarkStart" => {
                    let name = attr_from_tag(&marker.tag, "w:name").unwrap_or_default();
                    bookmark_starts.insert(id, (name, marker.offset));
                }
                "bookmarkEnd" => {
                    bookmark_ends.insert(id, marker.offset);
                }
                _ => {}
            }
        }
    }
    for (id, start) in &comment_starts {
        let Some(end) = comment_ends.get(id) else {
            return Err(format!("orphan comment range start id {id}"));
        };
        if start > end {
            return Err(format!("comment range id {id} starts after its end"));
        }
    }
    for id in comment_ends.keys() {
        if !comment_starts.contains_key(id) {
            return Err(format!("orphan comment range end id {id}"));
        }
    }
    for (id, (_, start)) in &bookmark_starts {
        let Some(end) = bookmark_ends.get(id) else {
            return Err(format!("orphan bookmark start id {id}"));
        };
        if start > end {
            return Err(format!("bookmark id {id} starts after its end"));
        }
    }
    for id in bookmark_ends.keys() {
        if !bookmark_starts.contains_key(id) {
            return Err(format!("orphan bookmark end id {id}"));
        }
    }
    Ok(())
}

fn validate_field_balance(fingerprint: &StructuralFingerprint) -> Result<(), String> {
    let mut depth = 0isize;
    for marker in &fingerprint.field_markers {
        match attr_from_tag(marker, "w:fldCharType").as_deref() {
            Some("begin") => depth += 1,
            Some("end") => {
                depth -= 1;
                if depth < 0 {
                    return Err("field end without a matching begin".to_string());
                }
            }
            _ => {}
        }
    }
    if depth != 0 {
        return Err(format!("unbalanced complex field structure (depth {depth})"));
    }
    Ok(())
}

fn compare_paragraph_anchors(before: &[Vec<AnchorMark>], after: &[Vec<AnchorMark>]) -> Result<(), String> {
    if before.len() != after.len() {
        return Err(format!(
            "paragraph count changed from {} to {}",
            before.len(),
            after.len()
        ));
    }
    for (index, (old, new)) in before.iter().zip(after.iter()).enumerate() {
        if old.len() != new.len() {
            return Err(format!(
                "paragraph {index} anchor count changed from {} to {}",
                old.len(),
                new.len()
            ));
        }
        for (old_marker, new_marker) in old.iter().zip(new.iter()) {
            if old_marker.name != new_marker.name || old_marker.tag != new_marker.tag {
                return Err(format!("paragraph {index} anchor identity changed"));
            }
        }
    }
    Ok(())
}

pub fn validate_document_preservation(before_xml: &str, after_xml: &str) -> Result<(), String> {
    validate_review_pairing(before_xml)?;
    validate_review_pairing(after_xml)?;
    let before = fingerprint_document(before_xml);
    let after = fingerprint_document(after_xml);
    validate_field_balance(&before)?;
    validate_field_balance(&after)?;

    let comparisons = [
        ("tracked revision", &before.revisions, &after.revisions),
        ("field instruction", &before.field_instructions, &after.field_instructions),
        ("simple field", &before.simple_fields, &after.simple_fields),
        ("comment anchor", &before.comment_markers, &after.comment_markers),
        ("bookmark", &before.bookmark_markers, &after.bookmark_markers),
        ("note reference", &before.note_references, &after.note_references),
        ("section properties", &before.sections, &after.sections),
        ("numbering reference", &before.numbering_references, &after.numbering_references),
        ("floating anchor", &before.floating_geometry, &after.floating_geometry),
    ];
    for (label, old, new) in comparisons {
        if old != new {
            return Err(format!("{label} changed across body patch"));
        }
    }
    if before.field_markers != after.field_markers {
        return Err("field markers changed across body patch".to_string());
    }
    if before.logical_floating_objects != after.logical_floating_objects {
        return Err(format!(
            "logical floating object count changed from {} to {}",
            before.logical_floating_objects, after.logical_floating_objects
        ));
    }
    compare_paragraph_anchors(&before.paragraph_anchors, &after.paragraph_anchors)?;

    let before_spans = crate::docx_patch::scan_paragraphs(before_xml);
    let after_spans = crate::docx_patch::scan_paragraphs(after_xml);
    if before_spans.len() != after_spans.len() {
        return Err("paragraph count drift in structural validation".to_string());
    }
    for (index, (old_span, new_span)) in before_spans.iter().zip(after_spans.iter()).enumerate() {
        let old = parse_source_paragraph(before_xml, old_span.start, old_span.end);
        let new = parse_source_paragraph(after_xml, new_span.start, new_span.end);
        let prefix = common_prefix_len(&old.display_text, &new.display_text);
        let suffix = common_suffix_len(&old.display_text, &new.display_text, prefix);
        let changed_start = prefix;
        let changed_end = old.display_text.len().saturating_sub(suffix);
        let delta = new.display_text.len() as isize - old.display_text.len() as isize;
        for (old_marker, new_marker) in old.markers.iter().zip(new.markers.iter()) {
            let old_offset = old_marker.offset;
            let new_offset = new_marker.offset;
            let inserted_at_marker = changed_start == changed_end
                && old_offset == changed_start
                && delta != 0;
            if inserted_at_marker
                && (new_offset == old_offset
                    || new_offset as isize == old_offset as isize + delta)
            {
                continue;
            }
            let expected = if old_offset <= changed_start {
                Some(old_offset)
            } else if old_offset >= changed_end {
                Some((old_offset as isize + delta).max(0) as usize)
            } else {
                None
            };
            match expected {
                Some(value) if value == new_offset => {}
                Some(value) => {
                    return Err(format!(
                        "paragraph {index} {} moved from offset {old_offset} (expected {value}) to {new_offset}",
                        old_marker.name
                    ));
                }
                None => {
                    return Err(format!(
                        "paragraph {index} {} crossed the edited text range",
                        old_marker.name
                    ));
                }
            }
        }
    }
    Ok(())
}

fn text_edit_range(before: &str, after: &str) -> (usize, usize) {
    let prefix = common_prefix_len(before, after);
    let suffix = common_suffix_len(before, after, prefix);
    (prefix, before.len().saturating_sub(suffix))
}

/// Refuses a plain text edit that would cross a field/revision/note anchor or
/// touch a protected revision/field run.
pub fn validate_text_edit_allowed(
    xml: &str,
    span_start: usize,
    span_end: usize,
    old_text: &str,
    new_text: &str,
) -> Result<(), String> {
    let source = parse_source_paragraph(xml, span_start, span_end);
    if source.has_special_tokens {
        return Ok(());
    }
    let (changed_start, changed_end) = text_edit_range(&source.display_text, new_text);
    let _ = old_text;
    for marker in &source.markers {
        if changed_start < marker.offset && marker.offset < changed_end {
            return Err(format!("edit crosses {} anchor", marker.name));
        }
    }
    let mut cursor = 0usize;
    for run in &source.runs {
        let start = cursor;
        cursor += run.display_text.len();
        if !run.protected {
            continue;
        }
        if changed_start < changed_end {
            if changed_start < cursor && changed_end > start {
                return Err("edit intersects a tracked revision or field result".to_string());
            }
        } else if start < changed_start && changed_start < cursor {
            return Err("insertion inside a tracked revision or field result".to_string());
        }
    }
    validate_review_pairing(xml)?;
    Ok(())
}

fn common_prefix_len(old: &str, new: &str) -> usize {
    let mut prefix = 0usize;
    for ((at, old_char), (_, new_char)) in old.char_indices().zip(new.char_indices()) {
        if old_char != new_char {
            break;
        }
        prefix = at + old_char.len_utf8();
    }
    prefix
}

fn common_suffix_len(old: &str, new: &str, prefix: usize) -> usize {
    let mut suffix = 0usize;
    for ((old_at, old_char), (new_at, new_char)) in
        old.char_indices().rev().zip(new.char_indices().rev())
    {
        if old_char != new_char || old_at < prefix || new_at < prefix {
            break;
        }
        suffix += old_char.len_utf8();
    }
    suffix
}
