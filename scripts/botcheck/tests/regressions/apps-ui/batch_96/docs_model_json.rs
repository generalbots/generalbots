//! JSON projection and schema validation for the docs model (#2423).

use super::docs_model_types::*;
use serde_json::{json, Value};
use std::collections::BTreeSet;

pub fn span_to_json(span: &Span) -> Value {
    let marks: Vec<Value> = span
        .marks
        .iter()
        .map(|mark| match &mark.value {
            Some(value) => json!({"type": mark.kind, "value": value}),
            None => json!({"type": mark.kind}),
        })
        .collect();
    json!({"id": span.id, "text": span.text, "marks": marks})
}

pub fn block_to_json(block: &Block) -> Value {
    let spans: Vec<Value> = block.spans.iter().map(span_to_json).collect();
    json!({"id": block.id, "type": block.kind, "spans": spans, "attrs": block.attrs})
}

pub fn comment_to_json(comment: &Comment) -> Value {
    json!({
        "id": comment.id,
        "blockId": comment.block_id,
        "text": comment.text,
        "author": comment.author,
        "createdAt": comment.created_at
    })
}

pub fn doc_to_json(doc: &Doc) -> Value {
    let blocks: Vec<Value> = doc.blocks.iter().map(block_to_json).collect();
    let comments: Vec<Value> = doc.comments.iter().map(comment_to_json).collect();
    json!({"schema_version": doc.schema_version, "blocks": blocks, "comments": comments})
}

fn str_field<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    match value.get(key) {
        Some(Value::String(text)) => Some(text.as_str()),
        _ => None,
    }
}

fn value_label(value: Option<&Value>) -> String {
    match value {
        Some(Value::Number(number)) => number.to_string(),
        Some(Value::String(text)) => text.clone(),
        Some(other) => other.to_string(),
        None => "undefined".to_string(),
    }
}

pub fn validate_json(doc: &Value) -> (bool, Vec<String>) {
    let mut errors: Vec<String> = Vec::new();
    if !doc.is_object() {
        return (false, vec!["schema:document-not-object".to_string()]);
    }
    let version = doc.get("schema_version");
    if version != Some(&json!(1)) {
        errors.push(format!("schema:version:{}", value_label(version)));
    }
    let blocks = match doc.get("blocks").and_then(|value| value.as_array()) {
        Some(value) => value,
        None => {
            errors.push("schema:blocks-not-array".to_string());
            return (false, errors);
        }
    };
    let mut block_ids: BTreeSet<String> = BTreeSet::new();
    for (index, block) in blocks.iter().enumerate() {
        if !block.is_object() {
            errors.push(format!("schema:block-object:{index}"));
            continue;
        }
        match str_field(block, "id") {
            Some(id) if !id.is_empty() && !block_ids.contains(id) => {
                block_ids.insert(id.to_string());
            }
            _ => errors.push(format!("schema:block-id:{index}")),
        }
        match str_field(block, "type") {
            Some(kind) if BLOCK_TYPES.contains(&kind) => {}
            _ => errors.push(format!("schema:block-type:{index}")),
        }
        let spans = match block.get("spans").and_then(|value| value.as_array()) {
            Some(value) => value,
            None => {
                errors.push(format!("schema:spans:{index}"));
                continue;
            }
        };
        let mut span_ids: BTreeSet<String> = BTreeSet::new();
        for (s_index, span) in spans.iter().enumerate() {
            if !span.is_object() {
                errors.push(format!("schema:span-object:{index}:{s_index}"));
                continue;
            }
            match str_field(span, "id") {
                Some(id) if !id.is_empty() && !span_ids.contains(id) => {
                    span_ids.insert(id.to_string());
                }
                _ => errors.push(format!("schema:span-id:{index}:{s_index}")),
            }
            match span.get("text") {
                Some(Value::String(_)) => {}
                _ => errors.push(format!("schema:span-text:{index}:{s_index}")),
            }
            let marks = match span.get("marks").and_then(|value| value.as_array()) {
                Some(value) => value,
                None => {
                    errors.push(format!("schema:marks:{index}:{s_index}"));
                    continue;
                }
            };
            for (m_index, mark) in marks.iter().enumerate() {
                let valid = match str_field(mark, "type") {
                    Some(kind) => MARK_TYPES.contains(&kind),
                    None => false,
                };
                if !valid {
                    errors.push(format!("schema:mark-type:{index}:{s_index}:{m_index}"));
                }
            }
        }
    }
    match doc.get("comments").and_then(|value| value.as_array()) {
        Some(comments) => {
            for (index, comment) in comments.iter().enumerate() {
                let anchored = match str_field(comment, "blockId") {
                    Some(block_id) => block_ids.contains(block_id),
                    None => false,
                };
                if !anchored {
                    errors.push(format!("schema:comment-anchor:{index}"));
                }
            }
        }
        None => errors.push("schema:comments-not-array".to_string()),
    }
    (errors.is_empty(), errors)
}

pub fn validate_doc(doc: &Doc) -> (bool, Vec<String>) {
    validate_json(&doc_to_json(doc))
}
