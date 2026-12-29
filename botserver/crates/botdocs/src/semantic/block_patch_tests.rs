//! #4833 — offline tests for block-aligned incremental Docs saves.

use super::{apply_block_patch, split_top_level_blocks};
use crate::semantic::model::{BlockPatch, BlockPatchError, BlockPatchOp};

fn blocks(items: &[&str]) -> String {
    items.join("")
}

#[test]
fn split_top_level_matches_editor_block_boundaries() {
    let html = "<!-- note --><p class=\"a>b\">One <b>bold</b></p>\n<ul><li>x</li></ul><br><img src='x'><script>if (a < b) {}</script><div>tail</div>";
    let parts = split_top_level_blocks(html);
    assert_eq!(parts.len(), 8);
    assert_eq!(parts[0], "<!-- note -->");
    assert_eq!(parts[1], "<p class=\"a>b\">One <b>bold</b></p>");
    assert_eq!(parts[2], "\n");
    assert_eq!(parts[3], "<ul><li>x</li></ul>");
    assert_eq!(parts[4], "<br>");
    assert_eq!(parts[5], "<img src='x'>");
    assert_eq!(parts[6], "<script>if (a < b) {}</script>");
    assert_eq!(parts[7], "<div>tail</div>");
    assert_eq!(parts.concat(), html);
}

#[test]
fn replacing_one_block_preserves_every_other_block_exactly() -> Result<(), String> {
    let base = blocks(&[
        "<h1>Title</h1>",
        "<p>Keep</p>",
        "<p>Old</p>",
        "<p>Tail</p>",
    ]);
    let patch = BlockPatch {
        ops: vec![BlockPatchOp {
            index: 2,
            delete: 1,
            blocks: vec!["<p>New <b>bold</b></p>".to_string()],
        }],
        client_revision: Some(9),
    };
    let result = match apply_block_patch(&base, 4, 4, &patch) {
        Ok(result) => result,
        Err(error) => return Err(format!("the block patch must apply: {error}")),
    };
    assert_eq!(result.previous_version, 4);
    assert_eq!(result.new_version, 5);
    assert_eq!(result.blocks, 4);
    assert_eq!(
        result.content,
        blocks(&[
            "<h1>Title</h1>",
            "<p>Keep</p>",
            "<p>New <b>bold</b></p>",
            "<p>Tail</p>",
        ])
    );
    Ok(())
}

#[test]
fn multiple_ops_use_base_coordinates_and_apply_atomically() -> Result<(), String> {
    let base = blocks(&["<p>0</p>", "<p>1</p>", "<p>2</p>", "<p>3</p>", "<p>4</p>"]);
    let patch = BlockPatch {
        ops: vec![
            BlockPatchOp {
                index: 3,
                delete: 1,
                blocks: Vec::new(),
            },
            BlockPatchOp {
                index: 1,
                delete: 0,
                blocks: vec!["<p>Ins</p>".to_string()],
            },
        ],
        client_revision: None,
    };
    let result = match apply_block_patch(&base, 7, 7, &patch) {
        Ok(result) => result,
        Err(error) => return Err(format!("the base-indexed operations must apply: {error}")),
    };
    assert_eq!(
        result.content,
        blocks(&["<p>0</p>", "<p>Ins</p>", "<p>1</p>", "<p>2</p>", "<p>4</p>"])
    );
    assert_eq!(result.blocks, 5);
    assert_eq!(result.new_version, 8);
    Ok(())
}

#[test]
fn stale_version_empty_and_invalid_ops_are_typed_refusals() {
    let base = "<p>One</p><p>Two</p>";
    let valid = BlockPatch {
        ops: vec![BlockPatchOp {
            index: 0,
            delete: 1,
            blocks: vec!["<p>X</p>".to_string()],
        }],
        client_revision: None,
    };
    assert_eq!(
        apply_block_patch(base, 2, 3, &valid),
        Err(BlockPatchError::Conflict {
            expected: 2,
            actual: 3
        })
    );
    assert_eq!(
        apply_block_patch(
            base,
            3,
            3,
            &BlockPatch {
                ops: Vec::new(),
                client_revision: None
            }
        ),
        Err(BlockPatchError::EmptyPatch)
    );
    assert_eq!(
        apply_block_patch(
            base,
            3,
            3,
            &BlockPatch {
                ops: vec![BlockPatchOp {
                    index: 1,
                    delete: 0,
                    blocks: Vec::new(),
                }],
                client_revision: None
            }
        ),
        Err(BlockPatchError::InvalidOp {
            index: 1,
            delete: 0
        })
    );
    assert_eq!(
        apply_block_patch(
            base,
            3,
            3,
            &BlockPatch {
                ops: vec![BlockPatchOp {
                    index: 2,
                    delete: 1,
                    blocks: Vec::new(),
                }],
                client_revision: None
            }
        ),
        Err(BlockPatchError::OutOfRange {
            index: 2,
            delete: 1,
            blocks: 2
        })
    );
    assert_eq!(
        apply_block_patch(
            base,
            3,
            3,
            &BlockPatch {
                ops: vec![
                    BlockPatchOp {
                        index: 0,
                        delete: 2,
                        blocks: Vec::new(),
                    },
                    BlockPatchOp {
                        index: 1,
                        delete: 1,
                        blocks: Vec::new(),
                    },
                ],
                client_revision: None
            }
        ),
        Err(BlockPatchError::OverlappingOps {
            index: 1,
            previous_end: 2
        })
    );
}

#[test]
fn oversized_block_patch_is_refused_before_mutation() {
    let base = "<p>One</p>";
    let patch = BlockPatch {
        ops: vec![BlockPatchOp {
            index: 0,
            delete: 1,
            blocks: vec!["x".repeat(2 * 1024 * 1024 + 1)],
        }],
        client_revision: Some(1),
    };
    assert_eq!(
        apply_block_patch(base, 1, 1, &patch),
        Err(BlockPatchError::InvalidDelta {
            code: "too-large".to_string()
        })
    );
}

#[test]
fn patch_refusal_message_names_the_reason_without_panicking() {
    let error = BlockPatchError::Conflict {
        expected: 3,
        actual: 4,
    };
    assert!(error.to_string().contains("expected 3"));
    assert!(error.to_string().contains("found 4"));
}
