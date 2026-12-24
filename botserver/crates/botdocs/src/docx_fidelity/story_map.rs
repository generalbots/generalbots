//! Unified, read-only story map for WordprocessingML stories (#4681 / D01).
//!
//! Each story part (document, header, footer, footnote, endnote) is indexed
//! independently so two identical paragraphs in different stories can never
//! collapse into one handle. Table, row, cell, paragraph, run and text nodes
//! are recorded with their structural path, while fields, bookmarks, content
//! controls, tracked changes, alternate content and unsupported regions are
//! recorded as boundaries. Nodes overlapping protected boundaries are marked
//! non-editable so callers skip them.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::docx_fidelity::sections::attr_body;
use crate::math_omml_scan::{next_tag, tag_attr};
use crate::storage_core::decode_html_entities;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum StoryKind {
    Document,
    Header,
    Footer,
    Footnote,
    Endnote,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoryNodeKind {
    Table,
    Row,
    Cell,
    Paragraph,
    Run,
    Text,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoryBoundaryKind {
    Field,
    Bookmark,
    ContentControl,
    TrackedChange,
    AlternateContent,
    Unsupported,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoryMapError {
    UnresolvableStory(String),
    AmbiguousParagraphId(String),
}

impl fmt::Display for StoryMapError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StoryMapError::UnresolvableStory(detail)
            | StoryMapError::AmbiguousParagraphId(detail) => formatter.write_str(detail),
        }
    }
}

/// Stable handle for one node. The part and story identity are part of the
/// handle, so identical text in another story is never the same handle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoryHandle {
    pub part: String,
    pub story: StoryKind,
    pub kind: StoryNodeKind,
    pub node: usize,
    pub path: Vec<usize>,
    pub paragraph_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoryNode {
    pub handle: StoryHandle,
    pub parent: Option<usize>,
    pub start: usize,
    pub end: usize,
    pub depth: usize,
    pub text: String,
    pub table: Option<usize>,
    pub row: Option<usize>,
    pub cell: Option<usize>,
    pub paragraph: Option<usize>,
    pub run: Option<usize>,
    pub text_node: Option<usize>,
    pub paragraph_id: Option<String>,
    pub editable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoryBoundary {
    pub part: String,
    pub story: StoryKind,
    pub kind: StoryBoundaryKind,
    pub start: usize,
    pub end: usize,
    pub tag: String,
    pub protected: bool,
}

#[derive(Debug, Clone, Default)]
pub struct StoryMap {
    stories: BTreeMap<String, StoryKind>,
    nodes: Vec<StoryNode>,
    boundaries: Vec<StoryBoundary>,
}

/// Convenience entry point matching the module-level export.
pub fn build_story_map(parts: &[(&str, &str)]) -> Result<StoryMap, StoryMapError> {
    StoryMap::build(parts)
}

pub fn story_kind_for_part(part: &str) -> Option<StoryKind> {
    let part = part.trim_start_matches('/').to_ascii_lowercase();
    match part.as_str() {
        "word/document.xml" => Some(StoryKind::Document),
        "word/footnotes.xml" => Some(StoryKind::Footnote),
        "word/endnotes.xml" => Some(StoryKind::Endnote),
        _ if part.starts_with("word/header") && part.ends_with(".xml") => Some(StoryKind::Header),
        _ if part.starts_with("word/footer") && part.ends_with(".xml") => Some(StoryKind::Footer),
        _ => None,
    }
}

fn qualified_name(body: &str) -> &str {
    let content = body.strip_prefix('/').unwrap_or(body);
    content
        .split(|ch: char| ch.is_whitespace() || ch == '/')
        .find(|part| !part.is_empty())
        .unwrap_or("")
}

fn structural_kind(qualified: &str) -> Option<StoryNodeKind> {
    match qualified {
        "w:tbl" => Some(StoryNodeKind::Table),
        "w:tr" => Some(StoryNodeKind::Row),
        "w:tc" => Some(StoryNodeKind::Cell),
        "w:p" => Some(StoryNodeKind::Paragraph),
        "w:r" => Some(StoryNodeKind::Run),
        "w:t" => Some(StoryNodeKind::Text),
        _ => None,
    }
}

fn wrapper_boundary_kind(qualified: &str, local: &str) -> Option<(StoryBoundaryKind, bool)> {
    match qualified {
        "w:sdt" => Some((StoryBoundaryKind::ContentControl, true)),
        "w:ins" | "w:del" | "w:moveFrom" | "w:moveTo" => {
            Some((StoryBoundaryKind::TrackedChange, true))
        }
        "w:fldSimple" => Some((StoryBoundaryKind::Field, true)),
        _ if local == "AlternateContent" => {
            Some((StoryBoundaryKind::AlternateContent, true))
        }
        "w:altChunk" | "w:object" | "w:pict" | "w:drawing" | "w:oMath" | "w:oMathPara" => {
            Some((StoryBoundaryKind::Unsupported, true))
        }
        _ => None,
    }
}

impl StoryMap {
    /// Builds one map from `(part name, xml)` pairs. Unrecognised story parts
    /// are refused instead of being indexed under an arbitrary document view.
    pub fn build(parts: &[(&str, &str)]) -> Result<Self, StoryMapError> {
        let mut map = StoryMap::default();
        for (part, xml) in parts {
            let part_name = part.trim_start_matches('/').to_string();
            let Some(story) = story_kind_for_part(&part_name) else {
                return Err(StoryMapError::UnresolvableStory(format!(
                    "unresolvable story part {part_name}"
                )));
            };
            if map.stories.contains_key(&part_name) {
                return Err(StoryMapError::UnresolvableStory(format!(
                    "duplicate story part {part_name}"
                )));
            }
            map.stories.insert(part_name.clone(), story);
            parse_story(
                &part_name,
                story,
                xml,
                &mut map.nodes,
                &mut map.boundaries,
            );
        }
        let boundaries = &map.boundaries;
        for node in &mut map.nodes {
            let protected = boundaries.iter().any(|boundary| {
                boundary.protected
                    && boundary.part == node.handle.part
                    && node.start < boundary.end
                    && boundary.start < node.end
            });
            node.editable = !protected;
        }
        Ok(map)
    }

    pub fn nodes(&self) -> &[StoryNode] {
        &self.nodes
    }

    pub fn boundaries(&self) -> &[StoryBoundary] {
        &self.boundaries
    }

    pub fn story_kind(&self, part: &str) -> Option<StoryKind> {
        self.stories
            .get(part.trim_start_matches('/'))
            .copied()
    }

    /// Resolves a handle against this map, rejecting stale or cross-map handles.
    pub fn resolve_handle(&self, handle: &StoryHandle) -> Result<&StoryNode, StoryMapError> {
        let node = self.nodes.get(handle.node).ok_or_else(|| {
            StoryMapError::UnresolvableStory(format!("handle node {} is out of range", handle.node))
        })?;
        if node.handle.ne(handle) {
            return Err(StoryMapError::UnresolvableStory(format!(
                "handle for {}#{} does not match this story map",
                handle.part, handle.node
            )));
        }
        Ok(node)
    }

    pub fn is_editable(&self, handle: &StoryHandle) -> Result<bool, StoryMapError> {
        Ok(self.resolve_handle(handle)?.editable)
    }

    /// Selects a paragraph by `w14:paraId` inside an explicit, resolvable story.
    /// A reused id refuses instead of guessing the first match.
    pub fn resolve_paragraph_id(
        &self,
        part: &str,
        para_id: &str,
    ) -> Result<StoryHandle, StoryMapError> {
        let part = part.trim_start_matches('/');
        if !self.stories.contains_key(part) {
            return Err(StoryMapError::UnresolvableStory(format!(
                "unresolvable story part {part}"
            )));
        }
        let matches: Vec<&StoryNode> = self
            .nodes
            .iter()
            .filter(|node| {
                node.handle.part == part
                    && node.handle.kind == StoryNodeKind::Paragraph
                    && node.paragraph_id.as_deref() == Some(para_id)
            })
            .collect();
        match matches.len() {
            0 => Err(StoryMapError::UnresolvableStory(format!(
                "paragraph id {para_id} not found in {part}"
            ))),
            1 => Ok(matches[0].handle.clone()),
            count => Err(StoryMapError::AmbiguousParagraphId(format!(
                "paragraph id {para_id} is reused {count} times in {part}"
            ))),
        }
    }

    /// Selects across all stories; reuse in any story refuses.
    pub fn resolve_paragraph_id_global(
        &self,
        para_id: &str,
    ) -> Result<StoryHandle, StoryMapError> {
        let matches: Vec<&StoryNode> = self
            .nodes
            .iter()
            .filter(|node| {
                node.handle.kind == StoryNodeKind::Paragraph
                    && node.paragraph_id.as_deref() == Some(para_id)
            })
            .collect();
        match matches.len() {
            0 => Err(StoryMapError::UnresolvableStory(format!(
                "paragraph id {para_id} not found"
            ))),
            1 => Ok(matches[0].handle.clone()),
            count => Err(StoryMapError::AmbiguousParagraphId(format!(
                "paragraph id {para_id} is reused {count} times"
            ))),
        }
    }
}

fn parse_story(
    part: &str,
    story: StoryKind,
    xml: &str,
    nodes: &mut Vec<StoryNode>,
    boundaries: &mut Vec<StoryBoundary>,
) {
    let mut stack: Vec<(String, usize)> = Vec::new();
    let mut wrappers: Vec<(String, String, StoryBoundaryKind, bool, usize, String)> = Vec::new();
    let mut complex_fields: Vec<(usize, String)> = Vec::new();
    let mut bookmarks: BTreeMap<String, (usize, String)> = BTreeMap::new();
    let mut counters = [0usize; 6];
    let mut pos = 0usize;
    while let Some(tag) = next_tag(xml, pos) {
        pos = tag.end;
        let local = tag.local;
        let qualified = qualified_name(tag.body);
        let raw_tag = xml[tag.start..tag.end].to_string();

        if local == "fldChar" && !tag.closing {
            match tag_attr(tag.body, "w:fldCharType").unwrap_or("") {
                "begin" => complex_fields.push((tag.start, raw_tag.clone())),
                "end" => {
                    if let Some((start, start_tag)) = complex_fields.pop() {
                        boundaries.push(StoryBoundary {
                            part: part.to_string(),
                            story,
                            kind: StoryBoundaryKind::Field,
                            start,
                            end: tag.end,
                            tag: start_tag,
                            protected: true,
                        });
                    }
                }
                _ => {}
            }
            continue;
        }
        if local == "bookmarkStart" && !tag.closing {
            let id = attr_body(tag.body, "w:id").unwrap_or_default();
            bookmarks.insert(id, (tag.start, raw_tag));
            continue;
        }
        if local == "bookmarkEnd" && !tag.closing {
            let id = attr_body(tag.body, "w:id").unwrap_or_default();
            if let Some((start, start_tag)) = bookmarks.remove(&id) {
                boundaries.push(StoryBoundary {
                    part: part.to_string(),
                    story,
                    kind: StoryBoundaryKind::Bookmark,
                    start,
                    end: tag.end,
                    tag: start_tag,
                    protected: false,
                });
            }
            continue;
        }

        if let Some((kind, protected)) = wrapper_boundary_kind(qualified, local) {
            if tag.closing {
                if let Some(position) = wrappers
                    .iter()
                    .rposition(|(name, local_name, _, _, _, _)| {
                        name == qualified || local_name == local
                    })
                {
                    let (_, _, kind, protected, start, start_tag) = wrappers.remove(position);
                    wrappers.truncate(position);
                    boundaries.push(StoryBoundary {
                        part: part.to_string(),
                        story,
                        kind,
                        start,
                        end: tag.end,
                        tag: start_tag,
                        protected,
                    });
                }
            } else if tag.self_closing {
                boundaries.push(StoryBoundary {
                    part: part.to_string(),
                    story,
                    kind,
                    start: tag.start,
                    end: tag.end,
                    tag: raw_tag,
                    protected,
                });
            } else {
                wrappers.push((
                    qualified.to_string(),
                    local.to_string(),
                    kind,
                    protected,
                    tag.start,
                    raw_tag,
                ));
            }
            continue;
        }

        let Some(kind) = structural_kind(qualified) else {
            continue;
        };
        if tag.closing {
            if let Some(position) = stack.iter().rposition(|(name, _)| name == qualified) {
                let (_, index) = stack.remove(position);
                stack.truncate(position);
                if let Some(node) = nodes.get_mut(index) {
                    node.end = tag.end;
                }
            }
            continue;
        }

        if kind == StoryNodeKind::Text {
            let parent = stack
                .last()
                .and_then(|(_, index)| nodes.get(*index));
            let coordinates = parent
                .map(NodeCoordinates::from_node)
                .unwrap_or_default();
            let (text, end, advance) = if tag.self_closing {
                (String::new(), tag.end, tag.end)
            } else if let Some(relative) = xml[tag.end..].find("</w:t>") {
                let close_start = tag.end + relative;
                let close_end = close_start + "</w:t>".len();
                (
                    decode_html_entities(&xml[tag.end..close_start]),
                    close_end,
                    close_end,
                )
            } else {
                (String::new(), tag.end, tag.end)
            };
            let text_index = Some(counters[5]);
            counters[5] += 1;
            let parent_index = stack.last().map(|(_, index)| *index);
            let path = stack.iter().map(|(_, index)| *index).collect();
            let index = nodes.len();
            nodes.push(StoryNode {
                handle: StoryHandle {
                    part: part.to_string(),
                    story,
                    kind,
                    node: index,
                    path,
                    paragraph_id: None,
                },
                parent: parent_index,
                start: tag.start,
                end,
                depth: stack.len(),
                text,
                table: coordinates.table,
                row: coordinates.row,
                cell: coordinates.cell,
                paragraph: coordinates.paragraph,
                run: coordinates.run,
                text_node: text_index,
                paragraph_id: None,
                editable: true,
            });
            pos = advance;
            continue;
        }

        let parent_index = stack.last().map(|(_, index)| *index);
        let mut coordinates = parent_index
            .and_then(|index| nodes.get(index))
            .map(NodeCoordinates::from_node)
            .unwrap_or_default();
        match kind {
            StoryNodeKind::Table => {
                coordinates = NodeCoordinates {
                    table: Some(counters[0]),
                    ..NodeCoordinates::default()
                };
                counters[0] += 1;
            }
            StoryNodeKind::Row => {
                coordinates.row = Some(counters[1]);
                coordinates.cell = None;
                coordinates.paragraph = None;
                coordinates.run = None;
                coordinates.text_node = None;
                counters[1] += 1;
            }
            StoryNodeKind::Cell => {
                coordinates.cell = Some(counters[2]);
                coordinates.paragraph = None;
                coordinates.run = None;
                coordinates.text_node = None;
                counters[2] += 1;
            }
            StoryNodeKind::Paragraph => {
                coordinates.paragraph = Some(counters[3]);
                coordinates.run = None;
                coordinates.text_node = None;
                counters[3] += 1;
            }
            StoryNodeKind::Run => {
                coordinates.run = Some(counters[4]);
                coordinates.text_node = None;
                counters[4] += 1;
            }
            StoryNodeKind::Text => {}
        }
        let paragraph_id = if kind == StoryNodeKind::Paragraph {
            attr_body(tag.body, "paraId").filter(|value| !value.trim().is_empty())
        } else {
            None
        };
        let path = stack.iter().map(|(_, index)| *index).collect();
        let index = nodes.len();
        nodes.push(StoryNode {
            handle: StoryHandle {
                part: part.to_string(),
                story,
                kind,
                node: index,
                path,
                paragraph_id: paragraph_id.clone(),
            },
            parent: parent_index,
            start: tag.start,
            end: tag.end,
            depth: stack.len(),
            text: String::new(),
            table: coordinates.table,
            row: coordinates.row,
            cell: coordinates.cell,
            paragraph: coordinates.paragraph,
            run: coordinates.run,
            text_node: coordinates.text_node,
            paragraph_id,
            editable: true,
        });
        if !tag.self_closing {
            stack.push((qualified.to_string(), index));
        }
    }

    let end = xml.len();
    for (_, _, kind, protected, start, start_tag) in wrappers {
        boundaries.push(StoryBoundary {
            part: part.to_string(),
            story,
            kind,
            start,
            end,
            tag: start_tag,
            protected,
        });
    }
    for (start, start_tag) in complex_fields {
        boundaries.push(StoryBoundary {
            part: part.to_string(),
            story,
            kind: StoryBoundaryKind::Field,
            start,
            end,
            tag: start_tag,
            protected: true,
        });
    }
    for (_, (start, start_tag)) in bookmarks {
        boundaries.push(StoryBoundary {
            part: part.to_string(),
            story,
            kind: StoryBoundaryKind::Bookmark,
            start,
            end,
            tag: start_tag,
            protected: false,
        });
    }
    for (_, index) in stack {
        if let Some(node) = nodes.get_mut(index) {
            node.end = end;
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct NodeCoordinates {
    table: Option<usize>,
    row: Option<usize>,
    cell: Option<usize>,
    paragraph: Option<usize>,
    run: Option<usize>,
    text_node: Option<usize>,
}

impl NodeCoordinates {
    fn from_node(node: &StoryNode) -> Self {
        NodeCoordinates {
            table: node.table,
            row: node.row,
            cell: node.cell,
            paragraph: node.paragraph,
            run: node.run,
            text_node: node.text_node,
        }
    }
}

#[cfg(test)]
#[path = "../docx_fidelity_story_map_tests.rs"]
mod tests;
