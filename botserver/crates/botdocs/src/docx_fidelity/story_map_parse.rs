//! Story-map parser: structural nodes, boundaries and protected ranges.

use std::collections::BTreeMap;

use super::{
    qualified_name, structural_kind, wrapper_boundary_kind, StoryBoundary, StoryBoundaryKind,
    StoryHandle, StoryKind, StoryNode, StoryNodeKind,
};
use crate::docx_fidelity::sections::attr_body;
use crate::math_omml_scan::{next_tag, tag_attr};
use crate::storage_core::decode_html_entities;

pub(super) fn parse_story(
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
