//! Port of `botui/ui/suite/tests/webtest-docs-model/10_model.js` (#2423), synthetic/ops half.

use super::docs_model_core::*;
use super::support::{require_text, suite};
use serde_json::json;

fn ids_of(blocks: &[Block]) -> Vec<String> {
    blocks.iter().map(|block| block.id.clone()).collect()
}

fn plain_texts(doc: &Doc) -> Vec<String> {
    doc.blocks.iter().map(plain_text).collect()
}

fn get_block_clone(doc: &Doc, id: &str) -> Option<Block> {
    find_block(doc, id).cloned()
}

#[test]
fn model_01_runtime_schema_versioned_doc_typed_blocks_marks_and_constructors() {
    let mut model = Model::new();
    let doc = model.create_doc();
    assert_eq!(doc.schema_version, 1);
    assert_eq!(BLOCK_TYPES.len(), 8);
    assert_eq!(MARK_TYPES.len(), 7);
    assert!(model.validate_doc(&doc).0);
    assert_eq!(model.create_block("unknown", "x", "b-fallback").kind, "paragraph");
    let table = model.create_block("table", "", "b-table");
    assert_eq!(table.attrs, json!({"rows": 1, "cols": 1, "cells": {}}));
    let mut marks = vec![Mark::new("bold")];
    let span = model.create_span("text", marks.clone(), "s-fixed");
    marks.push(Mark::new("italic"));
    assert_eq!(span.marks, vec![Mark::new("bold")]);
    assert!(model.uid("b").starts_with("b-"));
    assert_ne!(model.uid("b"), model.uid("b"));
}

#[test]
fn model_02_runtime_validator_rejects_version_id_type_span_mark_and_anchor_faults() {
    let mut model = Model::new();
    let doc = model.create_doc();

    let mut version = doc.clone();
    version.schema_version = 2;
    let (ok, errors) = model.validate_doc(&version);
    assert!(!ok);
    assert_eq!(errors.first().map(|value| value.as_str()), Some("schema:version:2"));

    let root_id = doc.blocks[0].id.clone();
    let mut duplicate_block = doc.clone();
    duplicate_block.blocks.push(model.create_block("paragraph", "x", &root_id));
    let (ok, errors) = model.validate_doc(&duplicate_block);
    assert!(!ok);
    assert!(errors.iter().any(|error| error == "schema:block-id:1"));

    let mut bad_type = doc.clone();
    bad_type.blocks[0].kind = "quote".to_string();
    let (ok, errors) = model.validate_doc(&bad_type);
    assert!(!ok);
    assert!(errors.iter().any(|error| error == "schema:block-type:0"));

    let first_span_id = doc.blocks[0].spans[0].id.clone();
    let duplicate_span = model.create_span("x", Vec::new(), &first_span_id);
    let mut span_id = doc.clone();
    span_id.blocks[0].spans.push(duplicate_span);
    let (ok, errors) = model.validate_doc(&span_id);
    assert!(!ok);
    assert!(errors.iter().any(|error| error == "schema:span-id:0:1"));

    let mut value = doc_to_json(&doc);
    value["blocks"][0]["spans"][0]["text"] = json!(7);
    let (ok, errors) = validate_json(&value);
    assert!(!ok);
    assert!(errors.iter().any(|error| error == "schema:span-text:0:0"));

    let mut mark_doc = doc_to_json(&doc);
    mark_doc["blocks"][0]["spans"][0]["marks"] = json!([{"type": "blink"}]);
    let (ok, errors) = validate_json(&mark_doc);
    assert!(!ok);
    assert!(errors.iter().any(|error| error == "schema:mark-type:0:0:0"));

    let mut anchored = doc.clone();
    anchored.comments.push(model.create_comment("b-missing", "x", "Actor", "c-x"));
    let (ok, errors) = model.validate_doc(&anchored);
    assert!(!ok);
    assert!(errors.iter().any(|error| error == "schema:comment-anchor:0"));
}

#[test]
fn model_03_runtime_state_uses_document_scoped_localstorage_key() {
    let mut model = Model::new();
    model.doc_id = "doc-X".to_string();
    model.load_state();
    model.persist();
    let raw = model.store.get("docs2423:doc-X:state").cloned();
    assert!(raw.is_some());
    if let Some(text) = raw {
        let parsed: Result<serde_json::Value, _> = serde_json::from_str(&text);
        assert!(parsed.map_or(false, |value| value["ops"].is_array()));
    }
    assert!(model.state.undo.is_empty());
    let source = suite("docs/modules/68_model_state.js");
    require_text(&source, r#"NS.docKey = function (name) { return PREFIX + docId() + ":" + name; };"#, "doc-scoped key");
}

#[test]
fn model_04_runtime_ops_records_author_timestamp_seq_inverse_and_clones_history() {
    let mut model = Model::new();
    model.clock = 1234567890123;
    let block = model.create_block("paragraph", "body", "b-one");
    let op = model.insert(None, block, "Alpha");
    assert_eq!(op.seq, 1);
    assert_eq!(op.author, "Alpha");
    assert_eq!(op.timestamp, 1234567890123);
    assert_eq!(op.inverse.kind_name(), "delete");
    assert_eq!(model.state.ops.len(), 1);
    assert_eq!(model.undo_depth("Alpha"), 1);
    let mut history = model.history();
    if let Some(first) = history.first_mut() {
        first.seq = 999;
    }
    assert_eq!(model.state.ops[0].seq, 1);
    let doc = model.get_doc();
    assert!(doc.blocks.iter().any(|item| item.id == "b-one"));
}

#[test]
fn model_05_runtime_ops_delete_undo_redo_is_invertible() {
    let mut model = Model::new();
    let root = model.get_doc().blocks[0].id.clone();
    let block = model.create_block("paragraph", "gone", "b-del");
    model.insert(Some(&root), block.clone(), "You");
    let removed = model.delete(vec![block.id.clone()], "You");
    assert_eq!(removed.inverse.kind_name(), "restore-many");
    assert_eq!(model.get_doc().blocks.len(), 1);
    model.undo(None);
    assert_eq!(model.get_doc().blocks.len(), 2);
    assert!(model.validate_doc(&model.get_doc()).0);
    model.redo(None);
    assert_eq!(model.get_doc().blocks.len(), 1);
}

#[test]
fn model_06_runtime_ops_format_move_and_table_cells_invert() {
    let mut model = Model::new();
    let root = model.get_doc().blocks[0].clone();
    let root_span = root.spans[0].id.clone();
    model.format(vec![root_span], Mark::new("bold"), "You");
    let doc = model.get_doc();
    assert!(doc.blocks[0].spans[0].marks.iter().any(|mark| mark.kind == "bold"));
    model.undo(None);
    assert_eq!(model.get_doc().blocks[0].spans[0].marks.len(), 0);
    model.redo(None);
    assert_eq!(model.get_doc().blocks[0].spans[0].marks.len(), 1);

    let a = model.create_block("paragraph", "A", "b-a");
    let b = model.create_block("paragraph", "B", "b-b");
    let c = model.create_block("paragraph", "C", "b-c");
    model.insert(Some(&root.id), a.clone(), "You");
    model.insert(Some(&a.id), b.clone(), "You");
    model.insert(Some(&b.id), c.clone(), "You");
    model.move_block(&a.id, Some(&c.id), "You");
    let moved = model.get_doc();
    assert_eq!(ids_of(&moved.blocks[1..]), vec!["b-b", "b-a", "b-c"]);
    model.undo(None);
    let restored = model.get_doc();
    assert_eq!(ids_of(&restored.blocks[1..]), vec!["b-a", "b-b", "b-c"]);

    let table = model.create_block("table", "", "b-table");
    model.insert(Some(&root.id), table.clone(), "You");
    model.table(&table.id, 0, 0, "cell", "You");
    assert_eq!(model.cell(&table.id, 0, 0), "cell");
    model.undo(None);
    assert_eq!(model.cell(&table.id, 0, 0), "");
}

#[test]
fn model_07_runtime_ops_comment_uncomment_keeps_id_based_anchor() {
    let mut model = Model::new();
    let root = model.get_doc().blocks[0].clone();
    let comment = model.create_comment(&root.id, "note", "Alpha", "c-one");
    assert_eq!(comment.block_id, root.id);
    model.comment(comment.clone(), "Alpha");
    assert!(model.validate_doc(&model.get_doc()).0);
    model.uncomment(&comment.id, "Alpha");
    assert_eq!(model.get_doc().comments.len(), 0);
    model.undo(Some("Alpha"));
    assert_eq!(model.get_doc().comments, vec![comment]);
}

#[test]
fn model_08_runtime_undo_interleaved_authors_never_revert_peer_ops() {
    let mut model = Model::new();
    let root = model.get_doc().blocks[0].id.clone();
    let alpha1 = model.create_block("paragraph", "a1", "b-a1");
    let beta1 = model.create_block("paragraph", "b1", "b-b1");
    let alpha2 = model.create_block("paragraph", "a2", "b-a2");
    model.insert(Some(&root), alpha1.clone(), "Alpha");
    model.insert(Some(&alpha1.id), beta1.clone(), "Beta");
    model.insert(Some(&beta1.id), alpha2.clone(), "Alpha");
    let authors: Vec<String> = model.history().iter().map(|op| op.author.clone()).collect();
    assert_eq!(authors, vec!["Alpha", "Beta", "Alpha"]);

    model.undo(Some("Alpha"));
    let doc = model.get_doc();
    assert!(!doc.blocks.iter().any(|block| block.id == alpha2.id));
    assert!(doc.blocks.iter().any(|block| block.id == beta1.id));
    model.undo(Some("Beta"));
    let doc = model.get_doc();
    assert!(!doc.blocks.iter().any(|block| block.id == beta1.id));
    assert!(doc.blocks.iter().any(|block| block.id == alpha1.id));
    model.undo(Some("Alpha"));
    assert_eq!(ids_of(&model.get_doc().blocks), vec![root]);
    model.redo(Some("Alpha"));
    assert!(model.get_doc().blocks.iter().any(|block| block.id == alpha1.id));
    assert_eq!(model.undo_depth("Beta"), 0);
}

#[test]
fn model_09_runtime_ids_paste_preserves_ids_and_undo_redo_restores_them() {
    let mut model = Model::new();
    let root = model.get_doc().blocks[0].id.clone();
    let pasted = model.normalize_paste("# Title\n- item\n\nplain line");
    assert_eq!(pasted.len(), 3);
    let before = ids_of(&pasted);
    model.paste(Some(&root), pasted, "Alpha");
    let doc = model.get_doc();
    assert_eq!(ids_of(&doc.blocks[1..]), before);
    assert!(model.validate_doc(&doc).0);
    model.undo(Some("Alpha"));
    assert_eq!(ids_of(&model.get_doc().blocks), vec![root]);
    model.redo(Some("Alpha"));
    assert_eq!(ids_of(&model.get_doc().blocks[1..]), before);
}

#[test]
fn model_10_runtime_anchors_replace_reanchors_comments_and_inverse_flips_back() {
    let mut model = Model::new();
    let root = model.get_doc().blocks[0].clone();
    let comment = model.create_comment(&root.id, "note", "Alpha", "c-anchor");
    model.comment(comment, "Alpha");
    let replacement = model.create_block("paragraph", "new", "b-new");
    model.replace(&root.id, replacement.clone(), "Alpha");
    assert_eq!(model.get_doc().comments[0].block_id, replacement.id);
    assert!(model.validate_doc(&model.get_doc()).0);
    model.undo(Some("Alpha"));
    assert_eq!(model.get_doc().comments[0].block_id, root.id);
    assert!(get_block_clone(&model.get_doc(), &root.id).is_some());
    model.redo(Some("Alpha"));
    assert_eq!(model.get_doc().comments[0].block_id, replacement.id);
}

#[test]
fn model_11_runtime_anchors_comment_survives_fifty_inserts_above_it() {
    let mut model = Model::new();
    let root = model.get_doc().blocks[0].id.clone();
    let target = model.create_block("paragraph", "clause 4.2", "b-target");
    model.insert(Some(&root), target.clone(), "You");
    let comment = model.create_comment(&target.id, "note", "Alpha", "c-target");
    model.comment(comment, "Alpha");
    for index in 0..50 {
        let block = model.create_block("paragraph", &format!("edit {index}"), &format!("b-edit-{index}"));
        model.insert(None, block, "You");
    }
    let doc = model.get_doc();
    assert_eq!(index_of(&doc, &target.id), Some(51));
    assert_eq!(doc.comments[0].block_id, target.id);
    let block = match get_block_clone(&doc, &target.id) {
        Some(value) => value,
        None => {
            assert!(false, "target block missing");
            return;
        }
    };
    assert_eq!(plain_text(&block), "clause 4.2");
    assert!(model.validate_doc(&doc).0);
}

#[test]
fn model_12_runtime_known_defect_split_undo_duplicates_source_block_id() {
    let mut model = Model::new();
    let head_span_id;
    let root_id;
    {
        let root = &mut model.state.doc.blocks[0];
        root_id = root.id.clone();
        head_span_id = root.spans[0].id.clone();
        root.spans[0].text = "abcdef".to_string();
    }
    model.split(&root_id, 3, "b-right", "s-tail", "You");
    let split = model.get_doc();
    assert_eq!(plain_texts(&split), vec!["abc", "def"]);
    assert_eq!(split.blocks[1].spans[0].id, "s-tail");
    assert_eq!(split.blocks[0].spans[0].id, head_span_id);
    model.undo(None);
    let after = model.get_doc();
    let repeats = after.blocks.iter().filter(|block| block.id == root_id).count();
    assert_eq!(repeats, 2);
    assert!(!model.validate_doc(&after).0);
}

#[test]
fn model_13_runtime_known_defect_merge_undo_duplicates_right_spans() {
    let mut model = Model::new();
    {
        let root = &mut model.state.doc.blocks[0];
        root.id = "b-left".to_string();
        root.spans[0].id = "s-left".to_string();
        root.spans[0].text = "alpha".to_string();
    }
    let mut right = model.create_block("paragraph", "beta", "b-right");
    right.spans[0].id = "s-right".to_string();
    model.insert(Some("b-left"), right.clone(), "You");
    model.merge("b-left", "b-right", "You");
    assert_eq!(plain_text(&model.get_doc().blocks[0]), "alphabeta");
    model.undo(None);
    let doc = model.get_doc();
    let left = match get_block_clone(&doc, "b-left") {
        Some(value) => value,
        None => {
            assert!(false, "left block missing");
            return;
        }
    };
    let restored = match get_block_clone(&doc, "b-right") {
        Some(value) => value,
        None => {
            assert!(false, "restored right block missing");
            return;
        }
    };
    assert_eq!(plain_text(&left), "alphabeta");
    assert_eq!(plain_text(&restored), "beta");
    assert_eq!(restored.spans[0].id, "s-right");
}

#[test]
fn model_14_runtime_known_defect_validator_misses_cross_block_span_collision() {
    let mut model = Model::new();
    let mut doc = model.create_doc();
    doc.blocks[0].id = "b-one".to_string();
    doc.blocks[0].spans[0].id = "s-shared".to_string();
    let mut other = model.create_block("paragraph", "other", "b-two");
    other.spans[0].id = "s-shared".to_string();
    doc.blocks.push(other);
    assert!(model.validate_doc(&doc).0);
}
