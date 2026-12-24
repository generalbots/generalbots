//! Unified, read-only story map for WordprocessingML stories (#4681 / D01).
//!
//! Each story part (document, header, footer, footnote, endnote) is indexed
//! independently so two identical paragraphs in different stories can never
//! collapse into one handle. Table, row, cell, paragraph, run and text nodes
//! are recorded with their structural path, while fields, bookmarks, content
//! controls, tracked changes, alternate content and unsupported regions are
//! recorded as boundaries. Nodes overlapping protected boundaries are marked
//! non-editable so callers skip them.

use std::collections::BTreeMap;
use std::fmt;

#[path = "story_map_parse.rs"]
mod story_map_parse;

use story_map_parse::parse_story;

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

#[cfg(test)]
#[path = "../docx_fidelity_story_map_tests.rs"]
mod tests;
