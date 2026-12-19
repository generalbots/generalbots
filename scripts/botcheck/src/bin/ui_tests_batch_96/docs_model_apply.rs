//! Reducer and inverse computation for the docs model (#2423).

use super::docs_model_ops::Command;
use super::docs_model_types::*;
use serde_json::{json, Value};

pub fn cell_text(doc: &Doc, block_id: &str, row: usize, col: usize) -> String {
    let block = match find_block(doc, block_id) {
        Some(value) => value,
        None => return String::new(),
    };
    let cells = match block.attrs.get("cells") {
        Some(value) => value,
        None => return String::new(),
    };
    let key = format!("{row}:{col}");
    let cell = match cells.get(&key) {
        Some(value) => value,
        None => return String::new(),
    };
    match cell.get("text") {
        Some(Value::String(text)) => text.clone(),
        _ => String::new(),
    }
}

pub fn reanchor(doc: &mut Doc, from: &str, to: &str) {
    for comment in &mut doc.comments {
        if comment.block_id == from {
            comment.block_id = to.to_string();
        }
    }
}

pub fn inverse_for(doc: &Doc, command: &Command) -> Command {
    match command {
        Command::Insert { block, .. } => Command::Delete { ids: vec![block.id.clone()] },
        Command::Paste { blocks, .. } => Command::Delete {
            ids: blocks.iter().map(|block| block.id.clone()).collect(),
        },
        Command::Delete { ids } => {
            let first = match ids.first().and_then(|id| index_of(doc, id)) {
                Some(index) => index,
                None => 0,
            };
            let after_id = if first > 0 {
                doc.blocks.get(first - 1).map(|block| block.id.clone())
            } else {
                None
            };
            let removed: Vec<Block> = doc
                .blocks
                .iter()
                .filter(|block| ids.contains(&block.id))
                .cloned()
                .collect();
            Command::RestoreMany { after_id, blocks: removed }
        }
        Command::RestoreMany { blocks, .. } => Command::Delete {
            ids: blocks.iter().map(|block| block.id.clone()).collect(),
        },
        Command::Replace { id, block } => {
            let original = match find_block(doc, id) {
                Some(value) => value.clone(),
                None => block.clone(),
            };
            Command::Replace { id: block.id.clone(), block: original }
        }
        Command::Format { span_ids, mark } => {
            Command::Unformat { span_ids: span_ids.clone(), mark: mark.clone() }
        }
        Command::Unformat { span_ids, mark } => {
            Command::Format { span_ids: span_ids.clone(), mark: mark.clone() }
        }
        Command::Move { id, .. } => {
            let at = index_of(doc, id);
            let before_id = match at {
                Some(index) if index + 1 < doc.blocks.len() => {
                    doc.blocks.get(index + 1).map(|block| block.id.clone())
                }
                _ => None,
            };
            Command::Move { id: id.clone(), before_id }
        }
        Command::Table { block_id, row, col, .. } => Command::Table {
            block_id: block_id.clone(),
            row: *row,
            col: *col,
            text: cell_text(doc, block_id, *row, *col),
        },
        Command::Comment { comment } => {
            Command::Uncomment { id: comment.id.clone() }
        }
        Command::Uncomment { id } => {
            let comment = match doc.comments.iter().find(|item| &item.id == id) {
                Some(value) => value.clone(),
                None => Comment {
                    id: id.clone(),
                    block_id: String::new(),
                    text: String::new(),
                    author: String::new(),
                    created_at: 0,
                },
            };
            Command::Comment { comment }
        }
        Command::Split { id, right_id, .. } => {
            let original = match find_block(doc, id) {
                Some(value) => value.clone(),
                None => Block {
                    id: id.clone(),
                    kind: "paragraph".to_string(),
                    spans: Vec::new(),
                    attrs: json!({}),
                },
            };
            Command::Replace { id: right_id.clone(), block: original }
        }
        Command::Merge { id, with_id } => {
            let right = match find_block(doc, with_id) {
                Some(value) => value.clone(),
                None => Block {
                    id: with_id.clone(),
                    kind: "paragraph".to_string(),
                    spans: Vec::new(),
                    attrs: json!({}),
                },
            };
            Command::RestoreMany { after_id: Some(id.clone()), blocks: vec![right] }
        }
    }
}

pub fn apply_to_doc(doc: &mut Doc, command: &Command, counter: &mut u64) {
    match command {
        Command::Insert { after_id, block } => {
            let index = match after_id {
                None => 0,
                Some(id) => match index_of(doc, id) {
                    Some(at) => at + 1,
                    None => 0,
                },
            };
            doc.blocks.insert(index, block.clone());
        }
        Command::Paste { after_id, blocks } => {
            let index = match after_id {
                None => 0,
                Some(id) => match index_of(doc, id) {
                    Some(at) => at + 1,
                    None => 0,
                },
            };
            for (offset, block) in blocks.iter().enumerate() {
                doc.blocks.insert(index + offset, block.clone());
            }
        }
        Command::Delete { ids } => {
            doc.blocks.retain(|block| !ids.contains(&block.id));
        }
        Command::RestoreMany { after_id, blocks } => {
            let index = match after_id {
                None => 0,
                Some(id) => match index_of(doc, id) {
                    Some(at) => at + 1,
                    None => 0,
                },
            };
            for (offset, block) in blocks.iter().enumerate() {
                doc.blocks.insert(index + offset, block.clone());
            }
        }
        Command::Replace { id, block } => {
            if let Some(index) = index_of(doc, id) {
                doc.blocks[index] = block.clone();
                reanchor(doc, id, &block.id);
            }
        }
        Command::Format { span_ids, mark } => {
            for block in &mut doc.blocks {
                for span in &mut block.spans {
                    if !span_ids.contains(&span.id) {
                        continue;
                    }
                    let exists = span
                        .marks
                        .iter()
                        .any(|item| item.kind == mark.kind && item.value == mark.value);
                    if !exists {
                        span.marks.push(mark.clone());
                    }
                }
            }
        }
        Command::Unformat { span_ids, mark } => {
            for block in &mut doc.blocks {
                for span in &mut block.spans {
                    if !span_ids.contains(&span.id) {
                        continue;
                    }
                    span.marks
                        .retain(|item| !(item.kind == mark.kind && item.value == mark.value));
                }
            }
        }
        Command::Move { id, before_id } => {
            let index = match index_of(doc, id) {
                Some(value) => value,
                None => return,
            };
            let block = doc.blocks.remove(index);
            let target = match before_id {
                None => doc.blocks.len(),
                Some(next_id) => match index_of(doc, next_id) {
                    Some(value) => value,
                    None => doc.blocks.len(),
                },
            };
            let at = target.min(doc.blocks.len());
            doc.blocks.insert(at, block);
        }
        Command::Table { block_id, row, col, text } => {
            let block = match doc.blocks.iter_mut().find(|item| &item.id == block_id) {
                Some(value) => value,
                None => return,
            };
            if block.kind != "table" {
                return;
            }
            if !block.attrs.is_object() {
                block.attrs = json!({});
            }
            let needs_cells = match block.attrs.get("cells") {
                Some(value) => !value.is_object(),
                None => true,
            };
            if needs_cells {
                block.attrs["cells"] = json!({});
            }
            if let Some(cells) = block.attrs["cells"].as_object_mut() {
                cells.insert(format!("{row}:{col}"), json!({"text": text}));
            }
        }
        Command::Comment { comment } => {
            doc.comments.push(comment.clone());
        }
        Command::Uncomment { id } => {
            doc.comments.retain(|comment| &comment.id != id);
        }
        Command::Split { id, offset, right_id, tail_span_id } => {
            let index = match index_of(doc, id) {
                Some(value) => value,
                None => return,
            };
            let source = doc.blocks[index].clone();
            let total = plain_text(&source).chars().count();
            let mut remaining = (*offset).min(total);
            let mut head: Vec<Span> = Vec::new();
            let mut tail: Vec<Span> = Vec::new();
            for span in source.spans.clone() {
                let len = span.text.chars().count();
                if remaining >= len {
                    head.push(span);
                    remaining -= len;
                } else if remaining > 0 {
                    let head_text: String = span.text.chars().take(remaining).collect();
                    let tail_text: String = span.text.chars().skip(remaining).collect();
                    head.push(Span {
                        id: span.id.clone(),
                        text: head_text,
                        marks: span.marks.clone(),
                    });
                    let tid = if tail_span_id.is_empty() {
                        fresh_uid(counter, "s")
                    } else {
                        tail_span_id.clone()
                    };
                    tail.push(Span { id: tid, text: tail_text, marks: span.marks.clone() });
                    remaining = 0;
                } else {
                    tail.push(span);
                }
            }
            if head.is_empty() {
                head.push(Span {
                    id: fresh_uid(counter, "s"),
                    text: String::new(),
                    marks: Vec::new(),
                });
            }
            if tail.is_empty() {
                tail.push(Span {
                    id: fresh_uid(counter, "s"),
                    text: String::new(),
                    marks: Vec::new(),
                });
            }
            let mut left = source.clone();
            left.spans = head;
            let right_id_value = if right_id.is_empty() {
                fresh_uid(counter, "b")
            } else {
                right_id.clone()
            };
            let right = Block {
                id: right_id_value,
                kind: source.kind,
                spans: tail,
                attrs: source.attrs,
            };
            doc.blocks[index] = left;
            doc.blocks.insert(index + 1, right);
        }
        Command::Merge { id, with_id } => {
            let left_index = match index_of(doc, id) {
                Some(value) => value,
                None => return,
            };
            let right_index = match index_of(doc, with_id) {
                Some(value) => value,
                None => return,
            };
            if right_index <= left_index {
                return;
            }
            let spans = doc.blocks[right_index].spans.clone();
            doc.blocks[left_index].spans.extend(spans);
            doc.blocks.remove(right_index);
            reanchor(doc, with_id, id);
        }
    }
}
