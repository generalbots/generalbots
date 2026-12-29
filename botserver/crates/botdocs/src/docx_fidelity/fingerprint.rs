//! Structural snapshot of a DOCX story part (#4256/#4257/#4258).

use crate::docx_fidelity::anchors::{
    bookmark_ownership_in_part, hyperlink_anchors, protected_runs, BookmarkOwnership,
};
use crate::docx_fidelity::fields::{field_structures_in_part, FieldStructure};
use crate::docx_fidelity::FieldDepthMap;
use crate::docx_fidelity::source::parse_source_paragraph_with_depth;
use crate::math_omml_scan::next_tag;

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
    pub field_structures: Vec<FieldStructure>,
    pub field_structure_error: Option<String>,
    pub comment_markers: Vec<String>,
    pub bookmark_markers: Vec<String>,
    pub bookmarks: Vec<BookmarkOwnership>,
    pub bookmark_error: Option<String>,
    pub note_references: Vec<String>,
    pub hyperlink_anchors: Vec<String>,
    pub protected_runs: Vec<String>,
    pub sections: Vec<String>,
    pub numbering_references: Vec<String>,
    pub floating_geometry: Vec<String>,
    pub logical_floating_objects: usize,
    pub paragraph_anchors: Vec<Vec<AnchorMark>>,
    pub paragraph_properties: Vec<Vec<String>>,
}

fn is_target(local: &str, targets: &[&str]) -> bool {
    targets.contains(&local)
}

fn tag_slices(xml: &str, targets: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    if targets.iter().all(|target| !xml.contains(target)) {
        return out;
    }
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
    if targets.iter().all(|target| !xml.contains(target)) {
        return Vec::new();
    }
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
/// `mc:AlternateContent` is not a second rendered shape. DrawingML drawings and
/// VML pictures/objects are each one logical object; their nested text boxes
/// are not counted a second time.
pub fn count_logical_floating_objects(xml: &str) -> usize {
    let mut count = 0usize;
    let mut pos = 0usize;
    let mut fallback_depth = 0usize;
    let mut container_depth = 0usize;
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
        if fallback_depth > 0 {
            continue;
        }
        if matches!(tag.local, "drawing" | "pict" | "object") {
            if tag.closing {
                container_depth = container_depth.saturating_sub(1);
            } else {
                count += 1;
                if !tag.self_closing {
                    container_depth += 1;
                }
            }
            continue;
        }
        if tag.local == "txbxContent"
            && container_depth == 0
            && !tag.closing
            && !tag.self_closing
        {
            count += 1;
        }
    }
    count
}

fn contains_any(xml: &str, needles: &[&str]) -> bool {
    needles.iter().any(|needle| xml.contains(needle))
}

fn paragraph_pPr(own: &str) -> Vec<String> {
    let Some(start) = own.find("<w:pPr") else {
        return if own.contains("pPr") {
            outer_elements(own, &["pPr"])
        } else {
            Vec::new()
        };
    };
    let boundary_ok = match own.as_bytes().get(start + "<w:pPr".len()) {
        Some(b'>') | Some(b'/') => true,
        Some(byte) => byte.is_ascii_whitespace(),
        None => false,
    };
    if !boundary_ok {
        return outer_elements(own, &["pPr"]);
    }
    // A paragraph carries at most one direct pPr; slice it without walking all
    // tags in the paragraph.
    let rest = &own[start..];
    if let Some(tag_end) = rest.find('>') {
        if rest[..tag_end].ends_with('/') {
            return vec![rest[..=tag_end].to_string()];
        }
        if let Some(close) = rest.find("</w:pPr>") {
            return vec![rest[..close + "</w:pPr>".len()].to_string()];
        }
    }
    outer_elements(own, &["pPr"])
}

fn sect_pr_elements(xml: &str) -> Vec<String> {
    if !xml.contains("sectPr") {
        return Vec::new();
    }
    if xml.matches("<w:sectPr").count() == 1 {
        if let Some(start) = xml.find("<w:sectPr") {
            let rest = &xml[start..];
            let name_end = "<w:sectPr".len();
            let boundary_ok = match rest.as_bytes().get(name_end) {
                Some(b'>') | Some(b'/') => true,
                Some(byte) => byte.is_ascii_whitespace(),
                None => false,
            };
            if boundary_ok {
                if let Some(rel_end) = rest.find('>') {
                    if rest[..rel_end].trim_end().ends_with('/') {
                        return vec![rest[..rel_end + 1].to_string()];
                    }
                    if let Some(close) = rest.find("</w:sectPr>") {
                        return vec![rest[..close + "</w:sectPr>".len()].to_string()];
                    }
                }
            }
        }
    }
    outer_elements(xml, &["sectPr"])
}

pub fn fingerprint_document(xml: &str) -> StructuralFingerprint {
    // #4833 — validate each structural feature only when its markup exists.
    // Plain generated/virtualized documents have none of these; a cheap
    // substring probe avoids a dozen full tag passes on both the before and
    // after snapshots taken for every save.
    let floating_raw = if contains_any(xml, &["drawing", "pict", "anchor", "inline", "txbxContent"]) {
        outer_elements(xml, &["drawing", "pict", "anchor", "inline", "txbxContent"])
    } else {
        Vec::new()
    };
    let floating_geometry = floating_raw
        .iter()
        .map(|fragment| mask_t_text(fragment))
        .collect();
    let has_revisions = contains_any(xml, &["w:ins", "w:del", "w:moveFrom", "w:moveTo"]);
    let has_simple_fields = xml.contains("fldSimple");
    let has_field_markers = xml.contains("fldChar");
    let has_field_instructions = contains_any(xml, &["instrText", "delInstrText"]);
    let has_comment_markers = contains_any(
        xml,
        &["commentRangeStart", "commentRangeEnd", "commentReference"],
    );
    let has_bookmark_markers = contains_any(xml, &["bookmarkStart", "bookmarkEnd"]);
    let has_note_references = contains_any(xml, &["footnoteReference", "endnoteReference"]);
    let has_hyperlinks = xml.contains("hyperlink");
    let has_sections = xml.contains("sectPr");
    let has_numbering = xml.contains("numPr");
    let has_floating_objects = contains_any(xml, &["drawing", "pict", "<w:object", "txbxContent"]);
    let spans = crate::docx_patch::scan_paragraphs(xml);
    // #4833 — a plain body has no source markers and no paragraph properties;
    // building the per-paragraph fingerprints without parsing every paragraph
    // keeps both the before and after preservation passes linear in the part.
    let has_ranges = contains_any(xml, &["RangeStart", "RangeEnd"]);
    let has_source_markers = has_bookmark_markers
        || has_comment_markers
        || has_note_references
        || has_field_markers
        || has_ranges
        || has_floating_objects
        || has_revisions;
    let has_paragraph_properties = xml.contains("pPr");
    let mut paragraph_anchors = Vec::with_capacity(spans.len());
    let mut paragraph_properties = Vec::with_capacity(spans.len());
    if !has_source_markers && !has_paragraph_properties {
        paragraph_anchors.resize_with(spans.len(), Vec::new);
        paragraph_properties.resize_with(spans.len(), Vec::new);
    } else {
        let depths = FieldDepthMap::scan(xml);
        for (index, span) in spans.iter().enumerate() {
            if has_source_markers {
                let source = parse_source_paragraph_with_depth(
                    xml,
                    span.start,
                    span.end,
                    depths.depth_before(span.start),
                );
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
            } else {
                paragraph_anchors.push(Vec::new());
            }
            if has_paragraph_properties {
                let own = crate::docx_patch::own_fragment(xml, &spans, index);
                paragraph_properties.push(paragraph_pPr(&own));
            } else {
                paragraph_properties.push(Vec::new());
            }
        }
    }
    let (field_structures, field_structure_error) =
        match field_structures_in_part(xml, crate::docx_patch::DOCUMENT_PART) {
            Ok(structures) => (structures, None),
            Err(error) => (Vec::new(), Some(error)),
        };
    let (bookmarks, bookmark_error) =
        match bookmark_ownership_in_part(xml, crate::docx_patch::DOCUMENT_PART) {
            Ok(bookmarks) => (bookmarks, None),
            Err(error) => (Vec::new(), Some(error)),
        };
    StructuralFingerprint {
        revisions: if has_revisions {
            outer_elements(xml, &["ins", "del", "moveFrom", "moveTo"])
        } else {
            Vec::new()
        },
        simple_fields: if has_simple_fields {
            outer_elements(xml, &["fldSimple"])
        } else {
            Vec::new()
        },
        field_markers: if has_field_markers {
            tag_slices(xml, &["fldChar"])
        } else {
            Vec::new()
        },
        field_instructions: if has_field_instructions {
            outer_elements(xml, &["instrText", "delInstrText"])
        } else {
            Vec::new()
        },
        field_structures,
        field_structure_error,
        comment_markers: if has_comment_markers {
            tag_slices(
                xml,
                &["commentRangeStart", "commentRangeEnd", "commentReference"],
            )
        } else {
            Vec::new()
        },
        bookmark_markers: if has_bookmark_markers {
            tag_slices(xml, &["bookmarkStart", "bookmarkEnd"])
        } else {
            Vec::new()
        },
        bookmarks,
        bookmark_error,
        note_references: if has_note_references {
            tag_slices(xml, &["footnoteReference", "endnoteReference"])
        } else {
            Vec::new()
        },
        hyperlink_anchors: if has_hyperlinks {
            hyperlink_anchors(xml)
        } else {
            Vec::new()
        },
        protected_runs: protected_runs(xml),
        sections: if has_sections {
            sect_pr_elements(xml)
        } else {
            Vec::new()
        },
        numbering_references: if has_numbering {
            outer_elements(xml, &["numPr"])
        } else {
            Vec::new()
        },
        floating_geometry,
        logical_floating_objects: if has_floating_objects {
            count_logical_floating_objects(xml)
        } else {
            0
        },
        paragraph_anchors,
        paragraph_properties,
    }
}

pub(crate) fn attr_from_tag(tag: &str, name: &str) -> Option<String> {
    let body = tag
        .trim_start_matches('<')
        .trim_end_matches('>')
        .trim_end_matches('/');
    crate::docx_fidelity::sections::attr_body(body, name)
}
