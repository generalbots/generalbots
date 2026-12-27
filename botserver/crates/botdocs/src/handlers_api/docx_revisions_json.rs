//! JSON projection of DOCX revision views (#4830).
use serde_json::{json, Value};
use crate::docx_fidelity::revisions::{
    ParagraphRevisionView, PendingRevision, RevisionDocumentView,
};

pub(super) fn revision_json(item: &PendingRevision) -> Value {
    json!({
        "part": item.part,
        "paragraph": item.paragraph,
        "revision_id": item.revision_id,
        "kind": item.kind.as_str(),
        "author": item.author,
        "date": item.date,
        "text": item.text,
        "bold": item.bold,
        "italic": item.italic,
        "underline": item.underline,
        "markup_start": item.markup_start,
        "markup_end": item.markup_end,
    })
}

pub(super) fn paragraph_json(paragraph: &ParagraphRevisionView) -> Value {
    let runs: Vec<Value> = paragraph
        .runs
        .iter()
        .map(|run| {
            json!({
                "text": run.text,
                "bold": run.bold,
                "italic": run.italic,
                "underline": run.underline,
                "protected": run.protected,
                "mark": run.mark.as_ref().map(|mark| json!({
                    "kind": mark.kind.as_str(),
                    "id": mark.id,
                })),
            })
        })
        .collect();
    let revisions: Vec<Value> = paragraph.revisions.iter().map(revision_json).collect();
    json!({
        "index": paragraph.index,
        "original_text": paragraph.original_text,
        "final_text": paragraph.final_text,
        "markup_text": paragraph.markup_text,
        "runs": runs,
        "revisions": revisions,
    })
}

pub(super) fn view_json(view: &RevisionDocumentView) -> Value {
    let paragraphs: Vec<Value> = view.paragraphs.iter().map(paragraph_json).collect();
    let pending: Vec<Value> = view.pending.iter().map(revision_json).collect();
    json!({
        "part": view.part,
        "original_text": view.original_text,
        "final_text": view.final_text,
        "pending": pending,
        "paragraphs": paragraphs,
    })
}
