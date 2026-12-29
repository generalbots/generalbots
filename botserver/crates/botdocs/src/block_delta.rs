//! #4833 — shared block-delta normalization for native Docs saves and WASM.
//!
//! Pending block replacements arrive from the editor (or a replayed batch).
//! This module validates them, coalesces repeated edits to the same block
//! within one actor and base revision, and returns the ordered delta, the
//! covered sequence numbers and any rejected entries. It has no crate
//! dependencies so the exact same source compiles for the native server and
//! for `wasm32-unknown-unknown` in the Docs delta Web Worker.

use std::collections::BTreeMap;

pub const MAX_ENTRIES: usize = 1024;
pub const MAX_BLOCK_ID_BYTES: usize = 256;
pub const MAX_ACTOR_BYTES: usize = 128;
pub const MAX_BLOCK_HTML_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_TOTAL_HTML_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_DETAIL_BYTES: usize = 256;

/// One pending replacement for a stable block id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockReplacement {
    pub block_id: String,
    pub actor: String,
    pub base_version: u64,
    pub seq: u64,
    pub html: String,
}

/// A bounded batch of pending block replacements.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockDeltaRequest {
    pub actor: String,
    pub base_version: u64,
    pub entries: Vec<BlockReplacement>,
}

/// One coalesced replacement in the ordered delta.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockDeltaEntry {
    pub block_id: String,
    pub actor: String,
    pub base_version: u64,
    pub seq: u64,
    pub html: String,
    pub covered_sequences: Vec<u64>,
}

/// An entry the normalizer refused; it is never part of the applied delta.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RejectedBlockReplacement {
    pub block_id: String,
    pub seq: u64,
    pub code: String,
    pub detail: String,
}

/// Deterministic result of normalizing one batch.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct BlockDeltaResult {
    pub ok: bool,
    pub code: String,
    pub detail: String,
    pub actor: String,
    pub base_version: u64,
    pub delta: Vec<BlockDeltaEntry>,
    pub covered: Vec<u64>,
    pub rejected: Vec<RejectedBlockReplacement>,
}

struct Group {
    block_id: String,
    actor: String,
    base_version: u64,
    entries: Vec<(u64, String)>,
}

fn truncate_utf8(value: &str, max_bytes: usize) -> String {
    if value.len() <= max_bytes {
        return value.to_string();
    }
    let mut end = max_bytes;
    while end > 0 && !value.is_char_boundary(end) {
        end -= 1;
    }
    value[..end].to_string()
}

fn refused(actor: &str, base_version: u64, code: &str, detail: &str) -> BlockDeltaResult {
    BlockDeltaResult {
        ok: false,
        code: code.to_string(),
        detail: truncate_utf8(detail, MAX_DETAIL_BYTES),
        actor: actor.to_string(),
        base_version,
        ..Default::default()
    }
}

fn reject(
    rejected: &mut Vec<RejectedBlockReplacement>,
    entry: &BlockReplacement,
    code: &str,
    detail: &str,
) {
    rejected.push(RejectedBlockReplacement {
        block_id: truncate_utf8(&entry.block_id, MAX_BLOCK_ID_BYTES),
        seq: entry.seq,
        code: code.to_string(),
        detail: truncate_utf8(detail, MAX_DETAIL_BYTES),
    });
}

fn valid_entry(
    entry: &BlockReplacement,
    request: &BlockDeltaRequest,
) -> Result<(), (&'static str, &'static str)> {
    if entry.block_id.trim().is_empty() || entry.block_id.len() > MAX_BLOCK_ID_BYTES {
        return Err((
            "invalid-block-id",
            "Block id must be non-empty and within the byte limit",
        ));
    }
    if entry.actor.trim().is_empty() || entry.actor.len() > MAX_ACTOR_BYTES {
        return Err((
            "invalid-actor",
            "Actor must be non-empty and within the byte limit",
        ));
    }
    if entry.seq == 0 {
        return Err(("invalid-sequence", "Sequence numbers start at 1"));
    }
    if entry.base_version != request.base_version {
        return Err((
            "base-mismatch",
            "Entry base version does not match the batch base",
        ));
    }
    if !request.actor.trim().is_empty() && entry.actor != request.actor {
        return Err((
            "actor-mismatch",
            "Entry actor does not match the batch actor",
        ));
    }
    if entry.html.len() > MAX_BLOCK_HTML_BYTES {
        return Err((
            "too-large",
            "Replacement block exceeds the per-block bound",
        ));
    }
    Ok(())
}

/// Validate and coalesce a bounded list of pending block replacements.
///
/// Coalescing is only defined within the same actor and base revision: a
/// repeated edit to the same block keeps the highest sequence number and its
/// HTML, while every covered sequence is reported. Conflicting actors, base
/// revisions or duplicate sequences are returned as rejected entries instead
/// of being silently merged.
pub fn normalize_block_delta(request: &BlockDeltaRequest) -> BlockDeltaResult {
    if request.entries.is_empty() {
        return refused(
            &request.actor,
            request.base_version,
            "empty-batch",
            "No pending block replacements were supplied",
        );
    }
    if request.entries.len() > MAX_ENTRIES {
        return refused(
            &request.actor,
            request.base_version,
            "too-large",
            "Pending block batch exceeds the entry limit",
        );
    }
    let mut total_html = 0usize;
    for entry in &request.entries {
        if entry.html.len() > MAX_BLOCK_HTML_BYTES
            || total_html.saturating_add(entry.html.len()) > MAX_TOTAL_HTML_BYTES
        {
            return refused(
                &request.actor,
                request.base_version,
                "too-large",
                "Pending block batch exceeds the HTML byte limit",
            );
        }
        total_html = total_html.saturating_add(entry.html.len());
    }

    let mut groups: Vec<Group> = Vec::new();
    let mut index_by_id: BTreeMap<String, usize> = BTreeMap::new();
    let mut rejected: Vec<RejectedBlockReplacement> = Vec::new();
    for entry in &request.entries {
        if let Err((code, detail)) = valid_entry(entry, request) {
            reject(&mut rejected, entry, code, detail);
            continue;
        }
        if let Some(&index) = index_by_id.get(&entry.block_id) {
            let group = &mut groups[index];
            if entry.actor != group.actor {
                reject(&mut rejected, entry, "actor-mismatch", "Same block edited by another actor");
                continue;
            }
            if entry.base_version != group.base_version {
                reject(&mut rejected, entry, "base-mismatch", "Same block edited from another base revision");
                continue;
            }
            if group.entries.iter().any(|(seq, _)| *seq == entry.seq) {
                reject(&mut rejected, entry, "duplicate-sequence", "Duplicate sequence for this block");
                continue;
            }
            group.entries.push((entry.seq, entry.html.clone()));
            continue;
        }
        let index = groups.len();
        index_by_id.insert(entry.block_id.clone(), index);
        groups.push(Group {
            block_id: entry.block_id.clone(),
            actor: entry.actor.clone(),
            base_version: entry.base_version,
            entries: vec![(entry.seq, entry.html.clone())],
        });
    }

    let mut delta: Vec<BlockDeltaEntry> = groups
        .into_iter()
        .map(|mut group| {
            group.entries.sort_by_key(|(seq, _)| *seq);
            let covered_sequences: Vec<u64> = group.entries.iter().map(|(seq, _)| *seq).collect();
            let (seq, html) = group.entries.last().cloned().unwrap_or((0, String::new()));
            BlockDeltaEntry {
                block_id: group.block_id,
                actor: group.actor,
                base_version: group.base_version,
                seq,
                html,
                covered_sequences,
            }
        })
        .collect();
    delta.sort_by(|a, b| {
        let a_min = a.covered_sequences.first().copied().unwrap_or(0);
        let b_min = b.covered_sequences.first().copied().unwrap_or(0);
        a_min.cmp(&b_min).then_with(|| a.block_id.cmp(&b.block_id))
    });
    let mut covered: Vec<u64> = delta
        .iter()
        .flat_map(|entry| entry.covered_sequences.iter().copied())
        .collect();
    covered.sort_unstable();
    covered.dedup();

    BlockDeltaResult {
        ok: true,
        code: String::new(),
        detail: String::new(),
        actor: request.actor.clone(),
        base_version: request.base_version,
        delta,
        covered,
        rejected,
    }
}

/// Apply an acknowledgement `(block_id, seq)` to a pending list: every edit for
/// that block up to `seq` is cleared while newer edits on the same block and
/// edits on other blocks stay pending.
pub fn acknowledge_block_delta(
    pending: &[(u32, u64)],
    block_id: u32,
    seq: u64,
) -> Vec<(u32, u64)> {
    pending
        .iter()
        .copied()
        .filter(|&(id, pending_seq)| id != block_id || pending_seq > seq)
        .collect()
}
