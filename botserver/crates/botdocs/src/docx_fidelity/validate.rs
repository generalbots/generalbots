//! Structural preservation validation for DOCX body patches (#4256/#4257/#4258).
//!
//! The patcher is allowed to edit ordinary text runs only. Everything Word
//! uses to attach meaning to that text — revisions, comments, fields,
//! bookmarks, note links, hyperlink anchors, section properties, numbering
//! references and floating anchors — is snapshotted before the patch and
//! compared after it.

use crate::docx_fidelity::anchors::snapshot_bookmarks;
use crate::docx_fidelity::fields::validate_field_structure;
use crate::docx_fidelity::FieldDepthMap;
use crate::docx_fidelity::source::{
    parse_source_paragraph, parse_source_paragraph_with_depth,
};

pub use crate::docx_fidelity::fingerprint::{
    count_logical_floating_objects, fingerprint_document, AnchorMark, StructuralFingerprint,
};

const BODY_PART: &str = crate::docx_patch::DOCUMENT_PART;

pub fn validate_review_pairing(xml: &str) -> Result<(), String> {
    crate::docx_fidelity::review::validate_review_pairing(xml)?;
    snapshot_bookmarks(xml, BODY_PART)?;
    Ok(())
}

fn compare_paragraph_anchors(
    before: &[Vec<crate::docx_fidelity::fingerprint::AnchorMark>],
    after: &[Vec<crate::docx_fidelity::fingerprint::AnchorMark>],
) -> Result<(), String> {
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

fn compare_fingerprints(
    before: &StructuralFingerprint,
    after: &StructuralFingerprint,
) -> Result<(), String> {
    let comparisons = [
        ("tracked revision", &before.revisions, &after.revisions),
        (
            "field instruction",
            &before.field_instructions,
            &after.field_instructions,
        ),
        ("simple field", &before.simple_fields, &after.simple_fields),
        ("comment anchor", &before.comment_markers, &after.comment_markers),
        ("bookmark", &before.bookmark_markers, &after.bookmark_markers),
        ("note reference", &before.note_references, &after.note_references),
        (
            "hyperlink anchor",
            &before.hyperlink_anchors,
            &after.hyperlink_anchors,
        ),
        (
            "protected field/hidden run",
            &before.protected_runs,
            &after.protected_runs,
        ),
        ("section properties", &before.sections, &after.sections),
        (
            "numbering reference",
            &before.numbering_references,
            &after.numbering_references,
        ),
        (
            "floating anchor",
            &before.floating_geometry,
            &after.floating_geometry,
        ),
    ];
    for (label, old, new) in comparisons {
        if old != new {
            return Err(format!("{label} changed across body patch"));
        }
    }
    if before.field_structures != after.field_structures
        || before.field_structure_error != after.field_structure_error
    {
        return Err("field structure changed across body patch".to_string());
    }
    if before.bookmarks != after.bookmarks || before.bookmark_error != after.bookmark_error {
        return Err("bookmark ownership changed across body patch".to_string());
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
    if before.paragraph_properties != after.paragraph_properties {
        let changed = before
            .paragraph_properties
            .iter()
            .zip(after.paragraph_properties.iter())
            .position(|(old, new)| old != new);
        return Err(match changed {
            Some(index) => {
                format!("paragraph properties changed across body patch at paragraph {index}")
            }
            None => "paragraph property count changed across body patch".to_string(),
        });
    }
    Ok(())
}

pub fn validate_document_preservation(before_xml: &str, after_xml: &str) -> Result<(), String> {
    let before = fingerprint_document(before_xml);
    let after = fingerprint_document(after_xml);
    // #4833 — when neither side carries any paragraph anchor, revision,
    // field/note marker or floating object, every pairing/field/comment/offset
    // pass below can only re-prove an empty marker list. The fingerprint
    // comparison still verifies paragraph counts, properties and every
    // structural collection.
    let has_paragraph_markers = |fp: &StructuralFingerprint| {
        fp.paragraph_anchors.iter().any(|anchors| !anchors.is_empty())
            || fp.logical_floating_objects > 0
            || !fp.revisions.is_empty()
            || !fp.field_markers.is_empty()
            || !fp.simple_fields.is_empty()
            || !fp.field_instructions.is_empty()
            || !fp.comment_markers.is_empty()
            || !fp.bookmark_markers.is_empty()
            || !fp.note_references.is_empty()
    };
    if !has_paragraph_markers(&before) && !has_paragraph_markers(&after) {
        return compare_fingerprints(&before, &after);
    }
    validate_review_pairing(before_xml)?;
    validate_review_pairing(after_xml)?;
    validate_field_structure(before_xml, BODY_PART)?;
    validate_field_structure(after_xml, BODY_PART)?;
    compare_fingerprints(&before, &after)?;
    crate::docx_fidelity::review::validate_comment_range_semantics(before_xml, after_xml)?;

    let before_spans = crate::docx_patch::scan_paragraphs(before_xml);
    let after_spans = crate::docx_patch::scan_paragraphs(after_xml);
    if before_spans.len() != after_spans.len() {
        return Err("paragraph count drift in structural validation".to_string());
    }
    let before_depths = FieldDepthMap::scan(before_xml);
    let after_depths = FieldDepthMap::scan(after_xml);
    for (index, (old_span, new_span)) in before_spans.iter().zip(after_spans.iter()).enumerate() {
        // #4833 — an untouched paragraph is byte-identical; skip parsing it
        // twice just to prove its markers and text did not move.
        if before_xml[old_span.start..old_span.end]
            == after_xml[new_span.start..new_span.end]
        {
            continue;
        }
        let old = parse_source_paragraph_with_depth(
            before_xml,
            old_span.start,
            old_span.end,
            before_depths.depth_before(old_span.start),
        );
        let new = parse_source_paragraph_with_depth(
            after_xml,
            new_span.start,
            new_span.end,
            after_depths.depth_before(new_span.start),
        );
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
/// touch a protected field-result, instruction or hidden run.
pub fn validate_text_edit_allowed(
    xml: &str,
    span_start: usize,
    span_end: usize,
    old_text: &str,
    new_text: &str,
) -> Result<(), String> {
    let source = parse_source_paragraph(xml, span_start, span_end);
    validate_text_edit_against_source(xml, &source, old_text, new_text)
}

/// #4833 — same check with the paragraph's complex-field depth already
/// precomputed for the shared document XML, so a large paragraph batch never
/// rescans the whole part per paragraph.
pub fn validate_text_edit_allowed_with_depth(
    xml: &str,
    span_start: usize,
    span_end: usize,
    old_text: &str,
    new_text: &str,
    complex_field_depth: usize,
) -> Result<(), String> {
    let source = parse_source_paragraph_with_depth(
        xml,
        span_start,
        span_end,
        complex_field_depth,
    );
    validate_text_edit_against_source(xml, &source, old_text, new_text)
}

fn validate_text_edit_against_source(
    xml: &str,
    source: &crate::docx_fidelity::SourceParagraph,
    old_text: &str,
    new_text: &str,
) -> Result<(), String> {
    let _ = old_text;
    if new_text == source.display_text {
        validate_review_pairing(xml)?;
        validate_field_structure(xml, BODY_PART)?;
        return Ok(());
    }
    let (changed_start, changed_end) = text_edit_range(&source.display_text, new_text);
    for marker in &source.markers {
        if changed_start < marker.offset && marker.offset < changed_end {
            return Err(format!("edit crosses {} anchor", marker.name));
        }
    }
    let mut cursor = 0usize;
    let mut insertion_target = false;
    let mut protected_boundary = false;
    for run in &source.runs {
        let start = cursor;
        cursor += run.display_text.len();
        if changed_start < changed_end {
            if run.protected && changed_start < cursor && changed_end > start {
                return Err("edit intersects a tracked revision or field result".to_string());
            }
            continue;
        }
        if run.protected {
            if start <= changed_start && changed_start <= cursor {
                protected_boundary = true;
            }
            continue;
        }
        let touches = (start < changed_start && changed_start < cursor)
            || start == changed_start
            || cursor == changed_start;
        if touches {
            insertion_target = true;
        }
    }
    if changed_start == changed_end && (protected_boundary || !insertion_target) {
        return Err("insertion touches a tracked revision or field result".to_string());
    }
    validate_review_pairing(xml)?;
    validate_field_structure(xml, BODY_PART)?;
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
