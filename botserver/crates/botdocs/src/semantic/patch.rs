//! Atomic, deterministic patch application by stable id (#2451).

use crate::block_delta::{
    normalize_block_delta, BlockDeltaRequest, BlockReplacement,
};
use super::ids::next_id;
use super::model::{
    AppliedOp, Block, BlockPatch, BlockPatchError, BlockPatchOp, BlockPatchResult, Document,
    Operation, PatchError, PatchResult,
};

fn find_position(blocks: &[Block], id: &str) -> Result<usize, PatchError> {
    blocks
        .iter()
        .position(|block| block.id == id)
        .ok_or_else(|| PatchError::UnknownTarget { id: id.to_string() })
}

/// Apply ordered operations to a copy of the document.
///
/// `requested_version` is the version the caller believes it is editing (the
/// `If-Match` value); `current_version` is the version actually stored. A
/// mismatch is a conflict and no operation is applied. The same patch applied
/// to the same version always yields the same result, and the returned
/// `inverse` reverts the change in one action.
pub fn patch(
    document: &Document,
    requested_version: u64,
    current_version: u64,
    operations: &[Operation],
) -> Result<PatchResult, PatchError> {
    if requested_version != current_version {
        return Err(PatchError::Conflict {
            expected: requested_version,
            actual: current_version,
        });
    }
    if operations.is_empty() {
        return Err(PatchError::EmptyOperations);
    }

    let mut blocks = document.blocks.clone();
    let mut applied: Vec<AppliedOp> = Vec::new();
    let mut inverse: Vec<Operation> = Vec::new();
    // (index into `applied`, id assigned to the inserted block)
    let mut inserted: Vec<(usize, String)> = Vec::new();

    for operation in operations {
        match operation {
            Operation::Replace { id, text } => {
                let position = find_position(&blocks, id)?;
                let before = blocks[position].text.clone();
                blocks[position].text = text.clone();
                applied.push(AppliedOp {
                    operation: operation.clone(),
                    resulting_id: Some(id.clone()),
                });
                inverse.push(Operation::Replace {
                    id: id.clone(),
                    text: before,
                });
            }
            Operation::Insert { after, kind, text } => {
                let position = match after {
                    Some(anchor) => {
                        let anchor_position = find_position(&blocks, anchor)
                            .map_err(|_| PatchError::UnknownAnchor { id: anchor.clone() })?;
                        anchor_position.saturating_add(1)
                    }
                    None => 0,
                };
                let new_id = next_id(&blocks, *kind, text);
                let page = if position == 0 {
                    1
                } else {
                    blocks[position.saturating_sub(1)].page
                };
                blocks.insert(
                    position,
                    Block {
                        id: new_id.clone(),
                        kind: *kind,
                        page,
                        text: text.clone(),
                    },
                );
                let applied_index = applied.len();
                applied.push(AppliedOp {
                    operation: operation.clone(),
                    resulting_id: None,
                });
                inverse.push(Operation::Delete { id: new_id.clone() });
                inserted.push((applied_index, new_id));
            }
            Operation::Delete { id } => {
                let position = find_position(&blocks, id)?;
                let removed = blocks.remove(position);
                let after = if position == 0 {
                    None
                } else {
                    blocks.get(position.saturating_sub(1)).map(|b| b.id.clone())
                };
                applied.push(AppliedOp {
                    operation: operation.clone(),
                    resulting_id: Some(id.clone()),
                });
                inverse.push(Operation::Insert {
                    after,
                    kind: removed.kind,
                    text: removed.text,
                });
            }
        }
    }

    // An inserted block may itself have been deleted later in the same patch;
    // in that case it has no resulting id to report.
    for (applied_index, new_id) in inserted {
        if blocks.iter().any(|block| block.id == new_id) {
            if let Some(entry) = applied.get_mut(applied_index) {
                entry.resulting_id = Some(new_id);
            }
        }
    }

    // Inverses were recorded alongside their forward op; undoing a sequence
    // requires replaying them in reverse so anchors still exist at each step.
    inverse.reverse();

    Ok(PatchResult {
        previous_version: requested_version,
        new_version: current_version.saturating_add(1),
        document: Document { blocks },
        applied,
        inverse,
    })
}

fn is_void_tag(name: &str) -> bool {
    matches!(
        name,
        "area"
            | "base"
            | "br"
            | "col"
            | "embed"
            | "hr"
            | "img"
            | "input"
            | "link"
            | "meta"
            | "param"
            | "source"
            | "track"
            | "wbr"
    )
}

fn is_raw_tag(name: &str) -> bool {
    matches!(name, "script" | "style" | "textarea" | "title")
}

fn tag_end(text: &str, at: usize) -> usize {
    let bytes = text.as_bytes();
    let mut quote = 0u8;
    let mut i = at.saturating_add(1);
    while i < bytes.len() {
        let ch = bytes[i];
        if quote != 0 {
            if ch == quote {
                quote = 0;
            }
        } else if ch == b'\'' || ch == b'"' {
            quote = ch;
        } else if ch == b'>' {
            return i;
        }
        i = i.saturating_add(1);
    }
    text.len().saturating_sub(1)
}

fn tag_name(tag: &str) -> String {
    let bytes = tag.as_bytes();
    let mut i = 1usize;
    if i >= bytes.len() {
        return String::new();
    }
    if bytes[i] == b'/' {
        i = i.saturating_add(1);
    }
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i = i.saturating_add(1);
    }
    if i >= bytes.len() || !bytes[i].is_ascii_alphabetic() {
        return String::new();
    }
    let start = i;
    while i < bytes.len()
        && (bytes[i].is_ascii_alphanumeric() || matches!(bytes[i], b'_' | b'-' | b':'))
    {
        i = i.saturating_add(1);
    }
    tag[start..i].to_ascii_lowercase()
}

fn find_ascii_case_insensitive(haystack: &str, needle: &str, from: usize) -> Option<usize> {
    let h = haystack.as_bytes();
    let n = needle.as_bytes();
    if n.is_empty() || from >= h.len() || h.len().saturating_sub(from) < n.len() {
        return None;
    }
    let last = h.len().saturating_sub(n.len());
    let mut i = from;
    while i <= last {
        if h[i..i.saturating_add(n.len())]
            .iter()
            .zip(n.iter())
            .all(|(a, b)| a.eq_ignore_ascii_case(b))
        {
            return Some(i);
        }
        i = i.saturating_add(1);
    }
    None
}

/// #4833 — split sanitized HTML into the same top-level blocks the virtual
/// editor's `splitTopLevel` indexes. Touched blocks are spliced; every block
/// outside the patch keeps its exact HTML bytes.
pub fn split_top_level_blocks(html: &str) -> Vec<String> {
    let text = html;
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        let Some(offset) = text[i..].find('<') else {
            break;
        };
        let lt = i.saturating_add(offset);
        if depth == 0 && lt > start {
            out.push(text[start..lt].to_string());
            start = lt;
        }
        if text[lt..].starts_with("<!--") {
            let comment_end = text[lt.saturating_add(4)..].find("-->");
            i = match comment_end {
                Some(offset) => lt.saturating_add(4).saturating_add(offset).saturating_add(3),
                None => text.len(),
            };
            if depth == 0 {
                out.push(text[start..i].to_string());
                start = i;
            }
            continue;
        }
        let end = tag_end(text, lt);
        let tag = &text[lt..=end];
        let name = tag_name(tag);
        let closing = tag.starts_with("</");
        let inner = match tag.strip_suffix('>') {
            Some(value) => value,
            None => tag,
        };
        let self_close = inner.trim_end().ends_with('/');
        if depth == 0 {
            if closing {
                out.push(tag.to_string());
                start = end.saturating_add(1);
                i = end.saturating_add(1);
            } else if name.is_empty() || is_void_tag(&name) || self_close {
                out.push(tag.to_string());
                start = end.saturating_add(1);
                i = end.saturating_add(1);
            } else {
                depth = 1;
                start = lt;
                i = end.saturating_add(1);
                if is_raw_tag(&name) {
                    let close = format!("</{name}");
                    if let Some(found) = find_ascii_case_insensitive(text, &close, i) {
                        i = found;
                    }
                }
            }
        } else if !closing && !name.is_empty() && !is_void_tag(&name) && !self_close {
            depth = depth.saturating_add(1);
            i = end.saturating_add(1);
            if is_raw_tag(&name) {
                let close = format!("</{name}");
                if let Some(found) = find_ascii_case_insensitive(text, &close, i) {
                    i = found;
                }
            }
        } else if closing {
            depth = depth.saturating_sub(1);
            i = end.saturating_add(1);
            if depth == 0 {
                out.push(text[start..i].to_string());
                start = i;
            }
        } else {
            i = end.saturating_add(1);
        }
    }
    if depth == 0 && start < text.len() {
        out.push(text[start..].to_string());
    } else if depth > 0 {
        out.push(text[start..].to_string());
    }
    out
}

fn validate_block_ops(ops: &[BlockPatchOp], block_count: usize) -> Result<(), BlockPatchError> {
    if ops.is_empty() {
        return Err(BlockPatchError::EmptyPatch);
    }
    for op in ops {
        if op.delete == 0 && op.blocks.is_empty() {
            return Err(BlockPatchError::InvalidOp {
                index: op.index,
                delete: op.delete,
            });
        }
        if op.index > block_count || op.delete > block_count.saturating_sub(op.index) {
            return Err(BlockPatchError::OutOfRange {
                index: op.index,
                delete: op.delete,
                blocks: block_count,
            });
        }
    }
    let mut order: Vec<&BlockPatchOp> = ops.iter().collect();
    order.sort_by_key(|op| op.index);
    let mut previous_end = 0usize;
    let mut previous_index = None;
    for op in order {
        if previous_index == Some(op.index) || (previous_index.is_some() && op.index < previous_end) {
            return Err(BlockPatchError::OverlappingOps {
                index: op.index,
                previous_end,
            });
        }
        previous_index = Some(op.index);
        previous_end = op.index.saturating_add(op.delete);
    }
    Ok(())
}

/// #4833 — apply a small block-aligned save patch to the stored HTML body.
///
/// The caller's `requested_version` must equal `current_version`; every
/// operation's `index`/`delete` addresses the base body at that version, so the
/// patch can be applied all-or-nothing in reverse order without shifting the
/// earlier indexes. Untouched blocks are preserved byte-for-byte.
pub fn apply_block_patch(
    html: &str,
    requested_version: u64,
    current_version: u64,
    patch: &BlockPatch,
) -> Result<BlockPatchResult, BlockPatchError> {
    if requested_version != current_version {
        return Err(BlockPatchError::Conflict {
            expected: requested_version,
            actual: current_version,
        });
    }
    let mut blocks = split_top_level_blocks(html);
    validate_block_ops(&patch.ops, blocks.len())?;
    // #4833 — the server normalizes every batch with the same shared planner
    // (native and WASM) before touching the stored body: bound the HTML,
    // coalesce repeated block ids and refuse incomplete/conflicting batches.
    let delta = normalize_block_delta(&BlockDeltaRequest {
        actor: "server".to_string(),
        base_version: current_version,
        entries: patch
            .ops
            .iter()
            .enumerate()
            .map(|(position, op)| BlockReplacement {
                block_id: format!("op-{}", op.index),
                actor: "server".to_string(),
                base_version: current_version,
                seq: patch
                    .client_revision
                    .unwrap_or(1)
                    .saturating_add(position as u64),
                html: op.blocks.join(""),
            })
            .collect(),
    });
    if !delta.ok {
        return Err(BlockPatchError::InvalidDelta { code: delta.code });
    }
    if !delta.rejected.is_empty() || delta.delta.len() != patch.ops.len() {
        return Err(BlockPatchError::InvalidDelta {
            code: delta
                .rejected
                .first()
                .map(|entry| entry.code.clone())
                .unwrap_or_else(|| "incomplete-batch".to_string()),
        });
    }
    let mut order: Vec<usize> = (0..patch.ops.len()).collect();
    order.sort_by_key(|&index| patch.ops[index].index);
    for &index in order.iter().rev() {
        let op = &patch.ops[index];
        let end = op
            .index
            .saturating_add(op.delete)
            .min(blocks.len());
        blocks.splice(op.index..end, op.blocks.iter().cloned());
    }
    Ok(BlockPatchResult {
        previous_version: current_version,
        new_version: current_version.saturating_add(1),
        content: blocks.concat(),
        blocks: blocks.len(),
    })
}

#[cfg(test)]
#[path = "block_patch_tests.rs"]
mod block_patch_tests;
