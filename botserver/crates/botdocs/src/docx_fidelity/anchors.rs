//! Bookmark, protected-run and hyperlink snapshots (#4257).
//!
//! Coordinates are scoped to one OOXML story part. Bookmark ownership pairs
//! both ends and records the exact text span; protected runs keep field
//! instruction/result/hidden run boundaries byte-exact.

use std::collections::BTreeMap;

use crate::docx_fidelity::fields::{attr, local_name};
use crate::docx_fidelity::fields::parse_rpr_properties;
use crate::docx_fidelity::FieldDepthMap;
use crate::docx_fidelity::source::parse_source_paragraph_with_depth;
use crate::math_omml_scan::{next_tag, tag_attr};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoryLocation {
    pub part: String,
    pub paragraph: Option<usize>,
    pub depth: usize,
    pub offset: usize,
    pub byte_offset: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BookmarkSnapshot {
    pub id: String,
    pub name: String,
    pub part: String,
    pub start: StoryLocation,
    pub end: StoryLocation,
    pub span_text: String,
    pub start_tag: String,
    pub end_tag: String,
}

/// Bookmark identity and ownership independent of text offsets that shift
/// after an edit inside the bookmarked span.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BookmarkOwnership {
    pub id: String,
    pub name: String,
    pub part: String,
    pub start_paragraph: Option<usize>,
    pub end_paragraph: Option<usize>,
    pub start_depth: usize,
    pub end_depth: usize,
    pub start_tag: String,
    pub end_tag: String,
}

impl BookmarkSnapshot {
    pub fn ownership(&self) -> BookmarkOwnership {
        BookmarkOwnership {
            id: self.id.clone(),
            name: self.name.clone(),
            part: self.part.clone(),
            start_paragraph: self.start.paragraph,
            end_paragraph: self.end.paragraph,
            start_depth: self.start.depth,
            end_depth: self.end.depth,
            start_tag: self.start_tag.clone(),
            end_tag: self.end_tag.clone(),
        }
    }
}

fn qualified(body: &str) -> &str {
    let content = body.strip_prefix('/').unwrap_or(body);
    content
        .split(|ch: char| ch.is_whitespace() || ch == '/')
        .find(|part| !part.is_empty())
        .unwrap_or("")
}

fn bookmark_span_text(
    paragraphs: &[(String, usize)],
    start: &StoryLocation,
    end: &StoryLocation,
) -> Result<String, String> {
    let start_paragraph = start
        .paragraph
        .ok_or_else(|| "bookmark start is outside a paragraph".to_string())?;
    let end_paragraph = end
        .paragraph
        .ok_or_else(|| "bookmark end is outside a paragraph".to_string())?;
    if start_paragraph > end_paragraph {
        return Err("bookmark start appears after its end".to_string());
    }
    if start_paragraph == end_paragraph {
        let text = paragraphs
            .get(start_paragraph)
            .map(|(text, _)| text.clone())
            .unwrap_or_default();
        if start.offset > end.offset {
            return Err("bookmark start appears after its end".to_string());
        }
        return Ok(text
            .get(start.offset..end.offset)
            .unwrap_or("")
            .to_string());
    }
    let mut out = String::new();
    if let Some((text, depth)) = paragraphs.get(start_paragraph) {
        if *depth == start.depth {
            out.push_str(text.get(start.offset..).unwrap_or(""));
        }
    }
    for (text, depth) in paragraphs
        .iter()
        .take(end_paragraph)
        .skip(start_paragraph + 1)
    {
        if *depth == start.depth {
            out.push_str(text);
        }
    }
    if let Some((text, depth)) = paragraphs.get(end_paragraph) {
        if *depth == start.depth {
            let end_at = end.offset.min(text.len());
            out.push_str(text.get(..end_at).unwrap_or(""));
        }
    }
    Ok(out)
}

struct ActiveBookmark {
    name: String,
    start: StoryLocation,
    start_tag: String,
}

/// Pairs every bookmark start/end in one story part and records its exact span.
pub fn snapshot_bookmarks(xml: &str, part: &str) -> Result<Vec<BookmarkSnapshot>, String> {
    // #4833 — plain documents have no bookmark anchors to snapshot; skip the
    // per-paragraph source parser pass on every preservation check.
    if !xml.contains("bookmarkStart") && !xml.contains("bookmarkEnd") {
        return Ok(Vec::new());
    }
    let spans = crate::docx_patch::scan_paragraphs(xml);
    let depths = FieldDepthMap::scan(xml);
    let mut paragraphs: Vec<(String, usize)> = Vec::with_capacity(spans.len());
    let mut active: BTreeMap<String, ActiveBookmark> = BTreeMap::new();
    let mut finished: Vec<BookmarkSnapshot> = Vec::new();
    for (index, span) in spans.iter().enumerate() {
        let parsed = parse_source_paragraph_with_depth(
            xml,
            span.start,
            span.end,
            depths.depth_before(span.start),
        );
        paragraphs.push((parsed.display_text, span.depth));
        for marker in parsed.markers {
            let local = marker
                .name
                .rsplit_once(':')
                .map(|(_, local)| local)
                .unwrap_or(marker.name.as_str());
            match local {
                "bookmarkStart" => {
                    let id = attr(&marker.tag, "w:id").unwrap_or_default();
                    let name = attr(&marker.tag, "w:name").unwrap_or_default();
                    if id.is_empty() {
                        return Err("bookmark start without an id".to_string());
                    }
                    if active.contains_key(&id) {
                        return Err(format!("duplicate bookmark start id {id}"));
                    }
                    active.insert(
                        id,
                        ActiveBookmark {
                            name,
                            start: StoryLocation {
                                part: part.to_string(),
                                paragraph: Some(index),
                                depth: span.depth,
                                offset: marker.offset,
                                byte_offset: marker.xml_start,
                            },
                            start_tag: marker.tag,
                        },
                    );
                }
                "bookmarkEnd" => {
                    let id = attr(&marker.tag, "w:id").unwrap_or_default();
                    let start = active
                        .remove(&id)
                        .ok_or_else(|| format!("bookmark end id {id} has no start"))?;
                    let end = StoryLocation {
                        part: part.to_string(),
                        paragraph: Some(index),
                        depth: span.depth,
                        offset: marker.offset,
                        byte_offset: marker.xml_start,
                    };
                    if start.start.depth != end.depth {
                        return Err(format!(
                            "bookmark id {id} crosses a story boundary"
                        ));
                    }
                    let span_text = bookmark_span_text(&paragraphs, &start.start, &end)?;
                    finished.push(BookmarkSnapshot {
                        id,
                        name: start.name,
                        part: part.to_string(),
                        start: start.start,
                        end,
                        span_text,
                        start_tag: start.start_tag,
                        end_tag: marker.tag,
                    });
                }
                _ => {}
            }
        }
    }
    if let Some(id) = active.keys().next() {
        return Err(format!("bookmark start id {id} has no end"));
    }
    finished.sort_by_key(|bookmark| bookmark.start.byte_offset);
    Ok(finished)
}

pub(crate) fn bookmark_ownership_in_part(
    xml: &str,
    part: &str,
) -> Result<Vec<BookmarkOwnership>, String> {
    snapshot_bookmarks(xml, part).map(|bookmarks| {
        bookmarks
            .into_iter()
            .map(|bookmark| bookmark.ownership())
            .collect()
    })
}

/// Exact raw XML of runs that carry field instructions, field results, review
/// anchors or hidden content. Keeping this byte-exact preserves run boundaries.
pub(crate) fn protected_runs(xml: &str) -> Vec<String> {
    // #4833 — a plain body has no protected runs; skip the full tag pass on
    // the two fingerprint snapshots taken for every save.
    if ![
        "w:ins",
        "w:del",
        "w:moveFrom",
        "w:moveTo",
        "w:fldSimple",
        "w:fldChar",
        "w:vanish",
        "w:webHidden",
        "w:specVanish",
        "w:instrText",
        "w:delInstrText",
        "w:footnoteReference",
        "w:endnoteReference",
        "w:commentReference",
    ]
    .iter()
    .any(|name| xml.contains(name))
    {
        return Vec::new();
    }
    struct RunScan {
        start: usize,
        protected: bool,
        hidden: bool,
        has_text: bool,
        has_reference: bool,
    }
    let mut out = Vec::new();
    let mut complex_depth = 0usize;
    let mut simple_depth = 0usize;
    let mut revision_depth = 0usize;
    let mut current: Option<RunScan> = None;
    let mut pos = 0usize;
    while let Some(tag) = next_tag(xml, pos) {
        pos = tag.end;
        let name = qualified(tag.body);
        match name {
            "w:ins" | "w:del" | "w:moveFrom" | "w:moveTo" => {
                if tag.closing {
                    revision_depth = revision_depth.saturating_sub(1);
                } else if !tag.self_closing {
                    revision_depth += 1;
                }
                continue;
            }
            "w:fldSimple" => {
                if tag.closing {
                    simple_depth = simple_depth.saturating_sub(1);
                } else if !tag.self_closing {
                    simple_depth += 1;
                }
                continue;
            }
            "w:fldChar" if !tag.closing => {
                if let Some(run) = current.as_mut() {
                    run.protected = true;
                }
                match tag_attr(tag.body, "w:fldCharType").unwrap_or("") {
                    "begin" => complex_depth += 1,
                    "end" => complex_depth = complex_depth.saturating_sub(1),
                    _ => {}
                }
                continue;
            }
            "w:r" => {
                if tag.closing {
                    if let Some(run) = current.take() {
                        if run.protected || run.hidden || (run.has_reference && !run.has_text) {
                            out.push(xml[run.start..tag.end].to_string());
                        }
                    }
                } else if !tag.self_closing && current.is_none() {
                    current = Some(RunScan {
                        start: tag.start,
                        protected: revision_depth > 0 || simple_depth > 0 || complex_depth > 0,
                        hidden: false,
                        has_text: false,
                        has_reference: false,
                    });
                }
                continue;
            }
            _ => {}
        }
        let Some(run) = current.as_mut() else {
            continue;
        };
        if name == "w:rPr" && !tag.closing {
            if let Some(close) = crate::docx_fidelity::fields::matching_close(xml, tag.end, "w:rPr")
            {
                let (_, hidden) = parse_rpr_properties(&xml[tag.start..close.end]);
                run.hidden |= hidden;
                pos = close.end;
                continue;
            }
        }
        if matches!(
            name,
            "w:footnoteReference" | "w:endnoteReference" | "w:commentReference"
        ) && !tag.closing
        {
            run.has_reference = true;
        }
        if matches!(name, "w:instrText" | "w:delInstrText") && !tag.closing {
            run.protected = true;
        }
        if name == "w:t" && !tag.closing && !tag.self_closing {
            run.has_text = true;
        }
        if revision_depth > 0 || simple_depth > 0 || complex_depth > 0 {
            run.protected = true;
        }
    }
    out
}

/// Opening hyperlink tags (their anchors and relationship ids) in one part.
pub(crate) fn hyperlink_anchors(xml: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    while let Some(tag) = next_tag(xml, pos) {
        pos = tag.end;
        if !tag.closing && local_name(tag.body) == "hyperlink" {
            out.push(xml[tag.start..tag.end].to_string());
        }
    }
    out
}
