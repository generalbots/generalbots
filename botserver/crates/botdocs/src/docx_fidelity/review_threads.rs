//! Comment thread, reply ancestry and resolution metadata validation (#4256).
//!
//! Word splits comment data across four OPC parts: `comments.xml` holds the
//! comment bodies and paragraph ids, `commentsExtended.xml` links replies to
//! their parent and carries the resolved flag, `commentsIds.xml` maps paragraph
//! ids to durable ids and `commentsExtensible.xml` hangs extension metadata off
//! those durable ids. Every link must stay on the intended comment.

use std::collections::{BTreeMap, BTreeSet};

use crate::docx_fidelity::fingerprint::attr_from_tag;
use crate::math_omml_scan::next_tag;

/// One comment in the review thread graph, with its resolved attachment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommentThreadNode {
    pub comment_id: String,
    pub para_id: String,
    pub parent_comment_id: Option<String>,
    pub durable_id: Option<String>,
    pub date_utc: Option<String>,
    pub resolved: Option<bool>,
    pub replies: Vec<String>,
}

struct ExtendedEntry {
    parent: Option<String>,
    done: Option<bool>,
}

fn part_text(parts: &BTreeMap<String, Vec<u8>>, name: &str) -> Option<String> {
    parts
        .get(name)
        .map(|bytes| String::from_utf8_lossy(bytes).to_string())
}

fn parse_comments(xml: &str) -> Result<BTreeMap<String, Vec<String>>, String> {
    let mut comments: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut current: Option<String> = None;
    let mut pos = 0usize;
    while let Some(tag) = next_tag(xml, pos) {
        pos = tag.end;
        if tag.local == "comment" {
            if tag.closing {
                current = None;
                continue;
            }
            let tag_xml = &xml[tag.start..tag.end];
            let id = attr_from_tag(tag_xml, "w:id")
                .filter(|value| !value.trim().is_empty())
                .ok_or_else(|| "comment entry without an id".to_string())?;
            if comments.contains_key(&id) {
                return Err(format!("duplicate comment id {id} in word/comments.xml"));
            }
            comments.insert(id.clone(), Vec::new());
            current = if tag.self_closing { None } else { Some(id) };
            continue;
        }
        if tag.local == "p" && !tag.closing {
            if let Some(comment_id) = current.as_ref() {
                let tag_xml = &xml[tag.start..tag.end];
                if let Some(para_id) = attr_from_tag(tag_xml, "w14:paraId")
                    .filter(|value| !value.trim().is_empty())
                {
                    if let Some(para_ids) = comments.get_mut(comment_id) {
                        para_ids.push(para_id);
                    }
                }
            }
        }
    }
    Ok(comments)
}

fn parse_done(raw: Option<String>) -> Result<Option<bool>, String> {
    match raw.as_deref().map(str::trim) {
        None | Some("") => Ok(None),
        Some("1") | Some("true") => Ok(Some(true)),
        Some("0") | Some("false") => Ok(Some(false)),
        Some(other) => Err(format!("commentsExtended done has invalid value {other}")),
    }
}

fn parse_extended(xml: &str) -> Result<BTreeMap<String, ExtendedEntry>, String> {
    let mut entries = BTreeMap::new();
    let mut pos = 0usize;
    while let Some(tag) = next_tag(xml, pos) {
        pos = tag.end;
        if tag.closing || tag.local != "commentEx" {
            continue;
        }
        let tag_xml = &xml[tag.start..tag.end];
        let para_id = attr_from_tag(tag_xml, "w15:paraId")
            .filter(|value| !value.trim().is_empty())
            .ok_or_else(|| "commentsExtended commentEx without a paragraph id".to_string())?;
        let parent = attr_from_tag(tag_xml, "w15:paraIdParent")
            .filter(|value| !value.trim().is_empty());
        let done = parse_done(attr_from_tag(tag_xml, "w15:done"))?;
        if entries
            .insert(para_id.clone(), ExtendedEntry { parent, done })
            .is_some()
        {
            return Err(format!("duplicate commentsExtended paragraph id {para_id}"));
        }
    }
    Ok(entries)
}

fn parse_ids(xml: &str) -> Result<BTreeMap<String, String>, String> {
    let mut ids = BTreeMap::new();
    let mut durable_ids = BTreeSet::new();
    let mut pos = 0usize;
    while let Some(tag) = next_tag(xml, pos) {
        pos = tag.end;
        if tag.closing || tag.local != "commentId" {
            continue;
        }
        let tag_xml = &xml[tag.start..tag.end];
        let para_id = attr_from_tag(tag_xml, "w16cid:paraId")
            .filter(|value| !value.trim().is_empty())
            .ok_or_else(|| "commentsIds commentId without a paragraph id".to_string())?;
        let durable_id = attr_from_tag(tag_xml, "w16cid:durableId")
            .filter(|value| !value.trim().is_empty())
            .ok_or_else(|| "commentsIds commentId without a durable id".to_string())?;
        if !durable_ids.insert(durable_id.clone()) {
            return Err(format!("duplicate commentsIds durable id {durable_id}"));
        }
        if ids.insert(para_id.clone(), durable_id).is_some() {
            return Err(format!("duplicate commentsIds paragraph id {para_id}"));
        }
    }
    Ok(ids)
}

fn parse_extensible(xml: &str) -> Result<BTreeMap<String, Option<String>>, String> {
    let mut entries = BTreeMap::new();
    let mut pos = 0usize;
    while let Some(tag) = next_tag(xml, pos) {
        pos = tag.end;
        if tag.closing || tag.local != "commentExtensible" {
            continue;
        }
        let tag_xml = &xml[tag.start..tag.end];
        let durable_id = attr_from_tag(tag_xml, "w16cex:durableId")
            .filter(|value| !value.trim().is_empty())
            .ok_or_else(|| "commentsExtensible entry without a durable id".to_string())?;
        let date_utc = attr_from_tag(tag_xml, "w16cex:dateUtc")
            .filter(|value| !value.trim().is_empty());
        if entries.insert(durable_id.clone(), date_utc).is_some() {
            return Err(format!(
                "duplicate commentsExtensible durable id {durable_id}"
            ));
        }
    }
    Ok(entries)
}

/// Parses and validates every comment thread/ancestry/resolution link across
/// the review OPC parts.
pub fn comment_threads(
    parts: &BTreeMap<String, Vec<u8>>,
) -> Result<Vec<CommentThreadNode>, String> {
    let comments_xml = part_text(parts, "word/comments.xml");
    let extended_xml = part_text(parts, "word/commentsExtended.xml");
    let ids_xml = part_text(parts, "word/commentsIds.xml");
    let extensible_xml = part_text(parts, "word/commentsExtensible.xml");
    if (extended_xml.is_some() || ids_xml.is_some() || extensible_xml.is_some())
        && comments_xml.is_none()
    {
        return Err("comment thread metadata requires word/comments.xml".to_string());
    }
    if extensible_xml.is_some() && ids_xml.is_none() {
        return Err("word/commentsExtensible.xml requires word/commentsIds.xml".to_string());
    }
    let comments = match comments_xml.as_deref() {
        Some(xml) => parse_comments(xml)?,
        None => BTreeMap::new(),
    };
    let extended = match extended_xml.as_deref() {
        Some(xml) => parse_extended(xml)?,
        None => BTreeMap::new(),
    };
    let ids = match ids_xml.as_deref() {
        Some(xml) => parse_ids(xml)?,
        None => BTreeMap::new(),
    };
    let extensible = match extensible_xml.as_deref() {
        Some(xml) => parse_extensible(xml)?,
        None => BTreeMap::new(),
    };

    let mut para_to_comment: BTreeMap<String, String> = BTreeMap::new();
    for (comment_id, para_ids) in &comments {
        for para_id in para_ids {
            if let Some(previous) = para_to_comment.insert(para_id.clone(), comment_id.clone()) {
                return Err(format!(
                    "duplicate comment paragraph id {para_id} in comments {previous} and {comment_id}"
                ));
            }
        }
    }
    if extended_xml.is_some() {
        for para_id in extended.keys() {
            if !para_to_comment.contains_key(para_id) {
                return Err(format!("commentsExtended paragraph id {para_id} has no comment"));
            }
        }
        for (comment_id, para_ids) in &comments {
            if para_ids.is_empty() {
                return Err(format!(
                    "comment id {comment_id} has no paragraph id in word/comments.xml"
                ));
            }
            if !para_ids.iter().any(|para_id| extended.contains_key(para_id)) {
                return Err(format!("comment id {comment_id} has no commentsExtended entry"));
            }
        }
    }
    if ids_xml.is_some() {
        for para_id in ids.keys() {
            if !para_to_comment.contains_key(para_id) {
                return Err(format!("commentsIds paragraph id {para_id} has no comment"));
            }
        }
        for (comment_id, para_ids) in &comments {
            if para_ids.is_empty() {
                return Err(format!("comment id {comment_id} has no paragraph id for commentsIds"));
            }
            if !para_ids.iter().any(|para_id| ids.contains_key(para_id)) {
                return Err(format!("comment id {comment_id} has no commentsIds entry"));
            }
        }
    }
    if extended_xml.is_some() && ids_xml.is_some() {
        for para_id in extended.keys() {
            if !ids.contains_key(para_id) {
                return Err(format!(
                    "comment paragraph id {para_id} has no commentsIds entry"
                ));
            }
        }
        for para_id in ids.keys() {
            if !extended.contains_key(para_id) {
                return Err(format!(
                    "commentsIds paragraph id {para_id} has no commentsExtended entry"
                ));
            }
        }
    }
    if extensible_xml.is_some() {
        let durable_ids: BTreeSet<&String> = ids.values().collect();
        for durable_id in extensible.keys() {
            if !durable_ids.contains(durable_id) {
                return Err(format!(
                    "commentsExtensible durable id {durable_id} has no commentsIds entry"
                ));
            }
        }
        for durable_id in &durable_ids {
            if !extensible.contains_key(*durable_id) {
                return Err(format!(
                    "commentsIds durable id {durable_id} has no commentsExtensible entry"
                ));
            }
        }
    }

    let mut parent_by_comment: BTreeMap<String, String> = BTreeMap::new();
    let mut nodes: Vec<CommentThreadNode> = Vec::new();
    for (comment_id, para_ids) in &comments {
        let mut matched_para: Option<&String> = None;
        let mut matched_entry: Option<&ExtendedEntry> = None;
        for para_id in para_ids {
            if let Some(entry) = extended.get(para_id) {
                if matched_para.is_some() {
                    return Err(format!(
                        "comment id {comment_id} has multiple commentsExtended entries"
                    ));
                }
                matched_para = Some(para_id);
                matched_entry = Some(entry);
            }
        }
        let para_id = match matched_para {
            Some(para_id) => para_id.clone(),
            None => para_ids.last().cloned().unwrap_or_default(),
        };
        if (extended_xml.is_some() || ids_xml.is_some()) && para_id.is_empty() {
            return Err(format!("comment id {comment_id} has no paragraph id"));
        }
        let done = matched_entry.and_then(|entry| entry.done);
        let parent_para = matched_entry.and_then(|entry| entry.parent.clone());
        let parent_comment_id = match parent_para.as_deref() {
            Some(parent) => {
                let Some(parent_comment) = para_to_comment.get(parent) else {
                    return Err(format!(
                        "comment id {comment_id} parent paragraph id {parent} has no comment"
                    ));
                };
                if parent_comment == comment_id {
                    return Err(format!("comment id {comment_id} is its own parent"));
                }
                parent_by_comment.insert(comment_id.clone(), parent_comment.clone());
                Some(parent_comment.clone())
            }
            None => None,
        };
        let durable_id = if ids.contains_key(&para_id) {
            ids.get(&para_id).cloned()
        } else {
            para_ids
                .iter()
                .find_map(|candidate| ids.get(candidate).cloned())
        };
        let date_utc = durable_id
            .as_ref()
            .and_then(|durable| extensible.get(durable).cloned().flatten());
        nodes.push(CommentThreadNode {
            comment_id: comment_id.clone(),
            para_id,
            parent_comment_id,
            durable_id,
            date_utc,
            resolved: done,
            replies: Vec::new(),
        });
    }

    for comment_id in parent_by_comment.keys() {
        let mut seen: BTreeSet<&str> = BTreeSet::new();
        let mut cursor: Option<&str> = Some(comment_id.as_str());
        while let Some(current) = cursor {
            if !seen.insert(current) {
                return Err(format!("comment thread cycle involving comment id {current}"));
            }
            cursor = parent_by_comment.get(current).map(String::as_str);
        }
    }

    let mut index_by_comment: BTreeMap<String, usize> = BTreeMap::new();
    for (index, node) in nodes.iter().enumerate() {
        index_by_comment.insert(node.comment_id.clone(), index);
    }
    let child_parent: Vec<(String, String)> = nodes
        .iter()
        .filter_map(|node| {
            node.parent_comment_id
                .as_ref()
                .map(|parent| (node.comment_id.clone(), parent.clone()))
        })
        .collect();
    for (child, parent) in child_parent {
        if let Some(index) = index_by_comment.get(&parent).copied() {
            nodes[index].replies.push(child);
        }
    }
    Ok(nodes)
}

/// Validates comment thread metadata without exposing the parsed graph.
pub fn validate_comment_threads(parts: &BTreeMap<String, Vec<u8>>) -> Result<(), String> {
    comment_threads(parts).map(|_| ())
}

/// #4833 — fast negative guards for the preservation passes on plain bodies.
pub(super) fn has_review_pairing_markup(xml: &str) -> bool {
    [
        "bookmarkStart",
        "bookmarkEnd",
        "commentRangeStart",
        "commentRangeEnd",
        "commentReference",
        "RangeStart",
        "RangeEnd",
    ]
    .iter()
    .any(|name| xml.contains(name))
}

pub(super) fn has_comment_range_markup(xml: &str) -> bool {
    xml.contains("commentRangeStart") || xml.contains("commentRangeEnd")
}
