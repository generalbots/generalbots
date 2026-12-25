//! Remove content-free comment parts from a generated DOCX package.
//!
//! docx-rs always emits `word/comments.xml` and `word/commentsExtended.xml`
//! (and the `commentsExtended` relationship and content-type overrides) even
//! when the document has no comments. Those orphan parts make package
//! validation flag the download as unbalanced (#4210/#4206). A generated
//! package has no comment anchors, so when every comment part is content-free
//! the parts, their relationships and their content-type overrides are removed
//! together. Real comments are never touched: any anchor in `document.xml` or
//! any non-empty comment part returns the original package unchanged.

use std::collections::BTreeMap;

use botcore::office_zip::{read_entries, PackageEdits, rewrite_package_editing};

use crate::docx_fidelity::fingerprint::attr_from_tag;
use crate::math_omml_scan::{next_tag, Tag};

const COMMENT_PARTS: [&str; 4] = [
    "word/comments.xml",
    "word/commentsExtended.xml",
    "word/commentsIds.xml",
    "word/commentsExtensible.xml",
];

const COMMENT_RELATIONSHIP_SUFFIXES: [&str; 4] = [
    "comments",
    "commentsExtended",
    "commentsIds",
    "commentsExtensible",
];

fn document_has_comment_markers(xml: &str) -> bool {
    let mut pos = 0usize;
    while let Some(tag) = next_tag(xml, pos) {
        pos = tag.end;
        if matches!(
            tag.local,
            "commentRangeStart" | "commentRangeEnd" | "commentReference"
        ) {
            return true;
        }
    }
    false
}

/// A comment part is content-free only when its file contains exactly the
/// empty root element (self-closing or open/close) and no child entries.
fn comment_part_is_content_free(xml: &str, root: &str) -> bool {
    let mut saw_root = false;
    let mut in_root = false;
    let mut closed = false;
    let mut pos = 0usize;
    while let Some(tag) = next_tag(xml, pos) {
        if (in_root || closed) && !xml[pos..tag.start].trim().is_empty() {
            return false;
        }
        if tag.local != root {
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

fn comment_root(part: &str) -> Option<&'static str> {
    match part {
        "word/comments.xml" => Some("comments"),
        "word/commentsExtended.xml" => Some("commentsEx"),
        "word/commentsIds.xml" => Some("commentsIds"),
        "word/commentsExtensible.xml" => Some("commentsExtensible"),
        _ => None,
    }
}

fn is_comment_relationship(tag: &Tag<'_>) -> bool {
    let tag_xml = tag.body;
    let Some(kind) = attr_from_tag(tag_xml, "Type") else {
        return false;
    };
    let suffix = kind.rsplit('/').next().unwrap_or("");
    COMMENT_RELATIONSHIP_SUFFIXES.contains(&suffix)
}

fn is_removed_comment_override(tag: &Tag<'_>) -> bool {
    let Some(part_name) = attr_from_tag(tag.body, "PartName") else {
        return false;
    };
    let normalized = part_name.trim().trim_start_matches('/');
    COMMENT_PARTS.contains(&normalized)
}

fn remove_tags(xml: &str, predicate: impl Fn(&Tag<'_>) -> bool) -> Option<String> {
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    let mut pos = 0usize;
    while let Some(tag) = next_tag(xml, pos) {
        pos = tag.end;
        if matches!(tag.local, "Relationship" | "Override") && predicate(&tag) {
            ranges.push((tag.start, tag.end));
        }
    }
    if ranges.is_empty() {
        return None;
    }
    let mut cleaned = String::with_capacity(xml.len());
    let mut cursor = 0usize;
    for (start, end) in ranges {
        if start < cursor {
            continue;
        }
        cleaned.push_str(&xml[cursor..start]);
        cursor = end;
    }
    cleaned.push_str(&xml[cursor..]);
    Some(cleaned)
}

fn clean_relationships(xml: &str) -> Option<String> {
    remove_tags(xml, |tag| !tag.closing && is_comment_relationship(tag))
}

fn clean_content_types(xml: &str) -> Option<String> {
    remove_tags(xml, |tag| {
        !tag.closing && tag.local == "Override" && is_removed_comment_override(tag)
    })
}

/// Strip empty docx-rs comment parts and their orphan relationships/content
/// types from a generated package. Returns the original bytes when there is
/// nothing orphaned or when real comments/anchors are present.
pub(crate) fn strip_orphan_comment_parts(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let entries = read_entries(bytes)?;
    let parts: BTreeMap<String, Vec<u8>> = entries.into_iter().collect();
    let document_xml = parts
        .get("word/document.xml")
        .map(|bytes| String::from_utf8_lossy(bytes).to_string())
        .unwrap_or_default();
    if document_has_comment_markers(&document_xml) {
        return Ok(bytes.to_vec());
    }

    let mut removed_parts: Vec<&str> = Vec::new();
    for part in COMMENT_PARTS {
        let Some(content) = parts.get(part) else {
            continue;
        };
        let text = String::from_utf8_lossy(content);
        let Some(root) = comment_root(part) else {
            continue;
        };
        if !comment_part_is_content_free(&text, root) {
            // Real comment data (or an unknown shape) is never stripped.
            return Ok(bytes.to_vec());
        }
        removed_parts.push(part);
    }

    let mut edits = PackageEdits::new();
    for part in &removed_parts {
        edits.remove(part);
    }
    for (name, content) in &parts {
        if name.ends_with(".rels") {
            let text = String::from_utf8_lossy(content);
            if let Some(cleaned) = clean_relationships(&text) {
                edits.put(name, cleaned.into_bytes());
            }
        } else if name.as_str() == "[Content_Types].xml" {
            let text = String::from_utf8_lossy(content);
            if let Some(cleaned) = clean_content_types(&text) {
                edits.put(name, cleaned.into_bytes());
            }
        }
    }
    if edits.is_empty() {
        return Ok(bytes.to_vec());
    }
    rewrite_package_editing(bytes, &edits)
}

#[cfg(test)]
#[path = "docx_comment_cleanup_tests.rs"]
mod tests;
