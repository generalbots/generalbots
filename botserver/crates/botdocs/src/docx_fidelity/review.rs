//! Review markup preservation for DOCX body patches (#4256).
//!
//! Comments and tracked revisions are anchored by story, paragraph, run order
//! and text offset — not by visible text alone, which is ambiguous for repeated
//! clauses. This module checks range/reference/revision pairing semantically,
//! including zero-width comment anchors, and verifies that all comment-related
//! OPC parts stay reachable through the document relationships. Thread reply
//! ancestry (`w15:commentEx`, `w15:paraIdParent`, `w15:done`) and durable-id
//! metadata (`w16cid:durableId`, `w16cex:dateUtc`) are validated by
//! `review_threads::validate_comment_threads`.

use std::collections::{BTreeMap, BTreeSet};

use crate::docx_fidelity::FieldDepthMap;
use crate::docx_fidelity::source::parse_source_paragraph_with_depth;
use crate::docx_fidelity::fingerprint::attr_from_tag;
use crate::math_omml_scan::next_tag;
#[path = "review_threads.rs"]
mod review_threads;

pub use review_threads::{comment_threads, validate_comment_threads, CommentThreadNode};

fn local_of(name: &str) -> &str {
    name.rsplit_once(':').map(|(_, local)| local).unwrap_or(name)
}

fn marker_local(marker_name: &str) -> &str {
    local_of(marker_name)
}

#[derive(Debug, Clone, Copy)]
struct Position {
    paragraph: usize,
    offset: usize,
    xml_start: usize,
}

#[derive(Debug, Default)]
struct CommentSlots {
    start: Option<Position>,
    end: Option<Position>,
    reference: Option<Position>,
}

fn marker_position(marker: &crate::docx_fidelity::source::Marker, paragraph: usize) -> Position {
    Position {
        paragraph,
        offset: marker.offset,
        xml_start: marker.xml_start,
    }
}

fn marker_id(tag: &str, label: &str) -> Result<String, String> {
    attr_from_tag(tag, "w:id")
        .filter(|id| !id.trim().is_empty())
        .ok_or_else(|| format!("{label} without an id"))
}

/// Validates that every comment, bookmark and review range start/end/reference
/// in `xml` pairs with its intended id and appears in document order. Zero-width
/// anchors are valid when the start tag precedes its end tag.
pub fn validate_review_pairing(xml: &str) -> Result<(), String> {
    if !review_threads::has_review_pairing_markup(xml) { return Ok(()); }
    let spans = crate::docx_patch::scan_paragraphs(xml);
    let mut comments: BTreeMap<String, CommentSlots> = BTreeMap::new();
    let mut bookmarks: BTreeMap<String, (Option<Position>, Option<Position>)> = BTreeMap::new();
    let mut ranges: BTreeMap<(String, String), (Option<Position>, Option<Position>)> =
        BTreeMap::new();
    let depths = FieldDepthMap::scan(xml);
    let parse = |s, e| parse_source_paragraph_with_depth(xml, s, e, depths.depth_before(s));
    for (index, span) in spans.iter().enumerate() {
        let parsed = parse(span.start, span.end);
        for marker in parsed.markers {
            let local = marker_local(&marker.name);
            let position = marker_position(&marker, index);
            match local {
                "commentRangeStart" | "commentRangeEnd" | "commentReference" => {
                    let id = marker_id(&marker.tag, local)?;
                    let slots = comments.entry(id.clone()).or_default();
                    let target = match local {
                        "commentRangeStart" => &mut slots.start,
                        "commentRangeEnd" => &mut slots.end,
                        _ => &mut slots.reference,
                    };
                    if target.is_some() {
                        return Err(format!("duplicate {local} id {id}"));
                    }
                    *target = Some(position);
                }
                "bookmarkStart" | "bookmarkEnd" => {
                    let id = marker_id(&marker.tag, local)?;
                    let entry = bookmarks.entry(id.clone()).or_default();
                    let target = if local == "bookmarkStart" {
                        &mut entry.0
                    } else {
                        &mut entry.1
                    };
                    if target.is_some() {
                        return Err(format!("duplicate bookmark marker id {id}"));
                    }
                    *target = Some(position);
                }
                _ if local.ends_with("RangeStart") || local.ends_with("RangeEnd") => {
                    let is_start = local.ends_with("RangeStart");
                    let base = local
                        .strip_suffix("RangeStart")
                        .or_else(|| local.strip_suffix("RangeEnd"))
                        .unwrap_or(local);
                    let id = marker_id(&marker.tag, local)?;
                    let entry = ranges
                        .entry((base.to_string(), id.clone()))
                        .or_default();
                    let target = if is_start {
                        &mut entry.0
                    } else {
                        &mut entry.1
                    };
                    if target.is_some() {
                        return Err(format!("duplicate {local} id {id}"));
                    }
                    *target = Some(position);
                }
                _ => {}
            }
        }
    }

    for (id, slots) in &comments {
        let Some(start) = slots.start else {
            if slots.end.is_some() {
                return Err(format!("orphan comment range end id {id}"));
            }
            return Err(format!("orphan comment reference id {id}"));
        };
        let Some(end) = slots.end else {
            return Err(format!("orphan comment range start id {id}"));
        };
        if start.xml_start >= end.xml_start {
            return Err(format!("comment range id {id} starts after its end"));
        }
        let Some(reference) = slots.reference else {
            return Err(format!("comment range id {id} has no reference"));
        };
        if reference.xml_start <= end.xml_start {
            return Err(format!("comment reference id {id} precedes its range end"));
        }
    }

    for (id, (start, end)) in &bookmarks {
        let Some(start) = start else {
            return Err(format!("orphan bookmark end id {id}"));
        };
        let Some(end) = end else {
            return Err(format!("orphan bookmark start id {id}"));
        };
        if start.xml_start >= end.xml_start {
            return Err(format!("bookmark id {id} starts after its end"));
        }
    }

    for ((base, id), (start, end)) in &ranges {
        let Some(start) = start else {
            return Err(format!("orphan {base}RangeEnd id {id}"));
        };
        let Some(end) = end else {
            return Err(format!("orphan {base}RangeStart id {id}"));
        };
        if start.xml_start >= end.xml_start {
            return Err(format!("{base}Range id {id} starts after its end"));
        }
    }
    Ok(())
}

fn collect_comment_bounds(
    xml: &str,
) -> Result<BTreeMap<String, (Position, Position)>, String> {
    if !review_threads::has_comment_range_markup(xml) { return Ok(BTreeMap::new()); }
    let spans = crate::docx_patch::scan_paragraphs(xml);
    let mut starts: BTreeMap<String, Position> = BTreeMap::new();
    let mut ends: BTreeMap<String, Position> = BTreeMap::new();
    let depths = FieldDepthMap::scan(xml);
    let parse = |s, e| parse_source_paragraph_with_depth(xml, s, e, depths.depth_before(s));
    for (index, span) in spans.iter().enumerate() {
        let parsed = parse(span.start, span.end);
        for marker in parsed.markers {
            let local = marker_local(&marker.name);
            let id = match local {
                "commentRangeStart" | "commentRangeEnd" => marker_id(&marker.tag, local)?,
                _ => continue,
            };
            let target = if local == "commentRangeStart" {
                &mut starts
            } else {
                &mut ends
            };
            target.insert(id, marker_position(&marker, index));
        }
    }
    let mut bounds = BTreeMap::new();
    for (id, start) in starts {
        if let Some(end) = ends.remove(&id) {
            bounds.insert(id, (start, end));
        }
    }
    Ok(bounds)
}

/// Compares comment range anchors semantically across an edit. A zero-width
/// anchor must not silently swallow inserted text or otherwise change width.
pub(crate) fn validate_comment_range_semantics(
    before_xml: &str,
    after_xml: &str,
) -> Result<(), String> {
    let before = collect_comment_bounds(before_xml)?;
    let after = collect_comment_bounds(after_xml)?;
    for (id, (old_start, old_end)) in &before {
        let Some((new_start, new_end)) = after.get(id) else {
            return Err(format!("comment range id {id} missing after body patch"));
        };
        if old_start.paragraph == old_end.paragraph && old_start.offset == old_end.offset {
            if new_start.paragraph != new_end.paragraph || new_start.offset != new_end.offset {
                return Err(format!("comment {id} zero-width anchor changed width"));
            }
        }
        if new_start.paragraph > new_end.paragraph {
            return Err(format!("comment range id {id} starts after its end"));
        }
        if new_start.paragraph == new_end.paragraph && new_start.offset > new_end.offset {
            return Err(format!("comment range id {id} starts after its end"));
        }
    }
    Ok(())
}

fn collect_comment_ids(xml: &str) -> Result<BTreeSet<String>, String> {
    let mut ids = BTreeSet::new();
    if !review_threads::has_review_pairing_markup(xml) { return Ok(ids); }
    let mut pos = 0usize;
    while let Some(tag) = next_tag(xml, pos) {
        pos = tag.end;
        if tag.closing {
            continue;
        }
        if matches!(
            tag.local,
            "commentRangeStart" | "commentRangeEnd" | "commentReference"
        ) {
            let tag_xml = &xml[tag.start..tag.end];
            ids.insert(marker_id(tag_xml, tag.local)?);
        }
    }
    Ok(ids)
}

fn part_text(parts: &BTreeMap<String, Vec<u8>>, name: &str) -> Option<String> {
    parts
        .get(name)
        .map(|bytes| String::from_utf8_lossy(bytes).to_string())
}

fn resolve_target(target: &str) -> String {
    let trimmed = target.trim();
    if let Some(stripped) = trimmed.strip_prefix('/') {
        return stripped.to_string();
    }
    if trimmed.starts_with("word/") {
        return trimmed.to_string();
    }
    format!("word/{trimmed}")
}

fn comment_part_requirement(parts: &BTreeMap<String, Vec<u8>>, suffix: &str) -> Option<String> {
    let expected = match suffix {
        "comments" => "word/comments.xml",
        "commentsExtended" => "word/commentsExtended.xml",
        "commentsIds" => "word/commentsIds.xml",
        "commentsExtensible" => "word/commentsExtensible.xml",
        _ => return None,
    };
    if parts.contains_key(expected) {
        Some(expected.to_string())
    } else {
        None
    }
}

/// Whether `word/comments.xml` contains only an empty `<w:comments/>` root.
///
/// docx-rs always writes this content type and part even when no comments
/// exist, but omits its document relationship in that case. A content-free
/// orphan part carries no review data to detach, so validation treats it as
/// absent; any comment entry or other child content stays strict.
fn comments_part_is_content_free(xml: &str) -> bool {
    let mut saw_root = false;
    let mut closed = false;
    let mut in_root = false;
    let mut pos = 0usize;
    while let Some(tag) = next_tag(xml, pos) {
        if (in_root || closed) && !xml[pos..tag.start].trim().is_empty() {
            return false;
        }
        if tag.local != "comments" {
            return false;
        }
        if tag.self_closing {
            if saw_root {
                return false;
            }
            saw_root = true;
            closed = true;
        } else if tag.closing {
            if !in_root {
                return false;
            }
            in_root = false;
            closed = true;
        } else {
            if saw_root {
                return false;
            }
            saw_root = true;
            in_root = true;
            closed = false;
        }
        pos = tag.end;
    }
    saw_root && !in_root && closed && xml[pos..].trim().is_empty()
}

/// Verifies that comment ids and every comment-related OPC part stay attached
/// to `word/document.xml` through its relationships, preserving unknown
/// extension parts verbatim.
pub(crate) fn validate_comment_parts(
    parts: &BTreeMap<String, Vec<u8>>,
    document_xml: &str,
) -> Result<(), String> {
    let document_ids = collect_comment_ids(document_xml)?;
    let comments_xml = part_text(parts, "word/comments.xml");
    if comments_xml.is_none() && !document_ids.is_empty() {
        return Err("document has comment markers but word/comments.xml is missing".to_string());
    }
    if let Some(comments_xml) = comments_xml.as_deref() {
        let mut comment_ids = BTreeSet::new();
        let mut pos = 0usize;
        while let Some(tag) = next_tag(comments_xml, pos) {
            pos = tag.end;
            if tag.closing || tag.local != "comment" {
                continue;
            }
            let tag_xml = &comments_xml[tag.start..tag.end];
            if let Some(id) = attr_from_tag(tag_xml, "w:id") {
                comment_ids.insert(id);
            }
        }
        for id in &document_ids {
            if !comment_ids.contains(id) {
                return Err(format!("comment id {id} has no entry in word/comments.xml"));
            }
        }
        for id in &comment_ids {
            if !document_ids.contains(id) {
                return Err(format!("orphan comment id {id} in word/comments.xml"));
            }
        }
    }

    let rels_xml = part_text(parts, "word/_rels/document.xml.rels").unwrap_or_default();
    let mut relationships: Vec<(String, String, String)> = Vec::new();
    let mut pos = 0usize;
    while let Some(tag) = next_tag(&rels_xml, pos) {
        pos = tag.end;
        if tag.closing || tag.local != "Relationship" {
            continue;
        }
        let tag_xml = &rels_xml[tag.start..tag.end];
        let id = attr_from_tag(tag_xml, "Id").unwrap_or_default();
        let kind = attr_from_tag(tag_xml, "Type").unwrap_or_default();
        let target = attr_from_tag(tag_xml, "Target").unwrap_or_default();
        relationships.push((id, kind, target));
    }
    let has_relationship_to = |part: &str, suffix: &str| -> bool {
        relationships.iter().any(|(_, kind, target)| {
            kind.rsplit('/').next() == Some(suffix) && resolve_target(target) == part
        })
    };
    for (id, kind, target) in &relationships {
        let Some(suffix) = kind.rsplit('/').next() else {
            continue;
        };
        if !matches!(
            suffix,
            "comments" | "commentsExtended" | "commentsIds" | "commentsExtensible"
        ) {
            continue;
        }
        let resolved = resolve_target(target);
        if !parts.contains_key(&resolved) {
            return Err(format!(
                "comment relationship {id} ({suffix}) targets missing part {resolved}"
            ));
        }
    }
    for suffix in ["comments", "commentsExtended", "commentsIds", "commentsExtensible"] {
        let Some(part) = comment_part_requirement(parts, suffix) else {
            continue;
        };
        if !has_relationship_to(&part, suffix) {
            let empty_docx_rs_orphan = suffix == "comments"
                && document_ids.is_empty()
                && part_text(parts, &part)
                    .map(|xml| comments_part_is_content_free(&xml))
                    .unwrap_or(false);
            if !empty_docx_rs_orphan {
                return Err(format!("{part} has no document relationship"));
            }
        }
    }
    if !document_ids.is_empty() && !has_relationship_to("word/comments.xml", "comments") {
        return Err("document comment ranges have no comments relationship".to_string());
    }
    validate_comment_threads(parts)?;
    Ok(())
}

#[cfg(test)]
#[path = "review_test_support.rs"]
mod review_test_support;

#[cfg(test)]
#[path = "review_behavior_tests.rs"]
mod behavior_tests;

#[cfg(test)]
#[path = "review_patch_tests.rs"]
mod patch_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_width_anchor_is_a_valid_range_until_its_width_changes() {
        let zero = r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:commentRangeStart w:id="0"/><w:commentRangeEnd w:id="0"/><w:r><w:commentReference w:id="0"/></w:r></w:p></w:body></w:document>"#;
        assert!(validate_review_pairing(zero).is_ok());
        let widened = r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:commentRangeStart w:id="0"/><w:r><w:t>text</w:t></w:r><w:commentRangeEnd w:id="0"/><w:r><w:commentReference w:id="0"/></w:r></w:p></w:body></w:document>"#;
        let error = validate_comment_range_semantics(zero, widened).err().unwrap_or_default();
        assert!(error.contains("zero-width anchor changed width"), "{error}");
    }
}
