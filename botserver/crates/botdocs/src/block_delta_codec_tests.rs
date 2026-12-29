//! #4833 — offline checks for shared block-delta normalization and codec.

use super::*;
use crate::block_delta::{
    acknowledge_block_delta, normalize_block_delta, BlockDeltaRequest, BlockReplacement,
    MAX_ENTRIES,
};

fn entry(block_id: &str, seq: u64, html: &str) -> BlockReplacement {
    BlockReplacement {
        block_id: block_id.to_string(),
        actor: "alice".to_string(),
        base_version: 7,
        seq,
        html: html.to_string(),
    }
}

fn batch(entries: Vec<BlockReplacement>) -> BlockDeltaRequest {
    BlockDeltaRequest {
        actor: "alice".to_string(),
        base_version: 7,
        entries,
    }
}

#[test]
fn repeated_edits_coalesce_and_report_every_covered_sequence() {
    let result = normalize_block_delta(&batch(vec![
        entry("block-5000", 1, "<p>m1</p>"),
        entry("block-9999", 1, "<p>last</p>"),
        entry("block-5000", 2, "<p>mid</p>"),
    ]));
    assert!(result.ok, "{:?}", result);
    assert!(result.rejected.is_empty());
    assert_eq!(result.delta.len(), 2);
    assert_eq!(result.delta[0].block_id, "block-5000");
    assert_eq!(result.delta[0].seq, 2);
    assert_eq!(result.delta[0].html, "<p>mid</p>");
    assert_eq!(result.delta[0].covered_sequences, vec![1, 2]);
    assert_eq!(result.delta[1].block_id, "block-9999");
    assert_eq!(result.delta[1].covered_sequences, vec![1]);
    assert_eq!(result.covered, vec![1, 2]);
}

#[test]
fn slow_ack_keeps_newer_block_work_pending() {
    let edits = [(5000, 1), (5000, 2), (9999, 1)];
    assert_eq!(
        acknowledge_block_delta(&edits, 5000, 1),
        vec![(5000, 2), (9999, 1)]
    );
}

#[test]
fn conflicting_actor_base_and_duplicate_sequence_are_rejected() {
    let mut other_actor = entry("block-1", 2, "<p>b</p>");
    other_actor.actor = "bob".to_string();
    let mut other_base = entry("block-1", 3, "<p>c</p>");
    other_base.base_version = 6;
    let result = normalize_block_delta(&batch(vec![
        entry("block-1", 1, "<p>a</p>"),
        other_actor,
        other_base,
        entry("block-1", 1, "<p>dup</p>"),
    ]));
    assert!(result.ok);
    assert_eq!(result.delta.len(), 1);
    assert_eq!(result.delta[0].html, "<p>a</p>");
    let codes: Vec<&str> = result.rejected.iter().map(|r| r.code.as_str()).collect();
    assert_eq!(codes, vec!["actor-mismatch", "base-mismatch", "duplicate-sequence"]);
    assert_eq!(result.covered, vec![1]);
}

#[test]
fn fixture_sizes_keep_only_changed_blocks_for_2k_and_10k() {
    for size in [2000_u64, 10000_u64] {
        let mid = size / 2;
        let last = size - 1;
        let result = normalize_block_delta(&batch(vec![
            entry(&format!("block-{mid}"), 1, "mid"),
            entry(&format!("block-{last}"), 1, "last"),
        ]));
        assert!(result.ok);
        assert_eq!(result.delta.len(), 2);
        assert_eq!(result.covered, vec![1]);
        let text = normalize_block_delta_text(&encode_block_delta_request(&batch(vec![
            entry(&format!("block-{mid}"), 1, "mid"),
            entry(&format!("block-{last}"), 1, "last"),
        ])))
        .expect("text protocol");
        let decoded = decode_block_delta_response(&text).expect("response decodes");
        assert_eq!(decoded, result);
    }
}

#[test]
fn oversized_incomplete_and_roundtrip_batches_are_bounded() {
    let too_many = (0..=MAX_ENTRIES)
        .map(|i| entry(&format!("block-{i}"), 1, "x"))
        .collect::<Vec<_>>();
    let refused = normalize_block_delta(&batch(too_many));
    assert!(!refused.ok);
    assert_eq!(refused.code, "too-large");
    let empty = normalize_block_delta(&batch(Vec::new()));
    assert!(!empty.ok);
    assert_eq!(empty.code, "empty-batch");
    assert!(decode_block_delta_request("gb-docs-block-delta-v1\nMETA\talice\t7\t2\n").is_err());

    let request = batch(vec![entry("block\t1", 1, "<p>Résumé\nline</p>")]);
    let encoded = encode_block_delta_request(&request);
    assert_eq!(decode_block_delta_request(&encoded).expect("request decodes"), request);
    let response = normalize_block_delta(&request);
    let text = encode_block_delta_response(&response);
    assert_eq!(decode_block_delta_response(&text).expect("response decodes"), response);
}
