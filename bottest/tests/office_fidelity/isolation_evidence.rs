//! Q01 (#4716) — structured, content-free evidence for each isolation case.
//!
//! Every case records the revision it started from, what happened to the draft,
//! what happened to the durable source, how many conditional publications were
//! accepted, and which recovery action ran. The assertion is the core Q01
//! guarantee: one accepted request produces at most one logical publication,
//! even when the caller retries after an ambiguous fault.

use serde_json::{json, Value};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Q01EvidenceRecord {
    pub(super) case: &'static str,
    pub(super) previous_revision: u64,
    pub(super) draft_result: &'static str,
    pub(super) source_result: &'static str,
    pub(super) conditional_publish_count: u64,
    pub(super) recovery_action: &'static str,
    pub(super) logical_publications: u64,
}

impl Q01EvidenceRecord {
    pub(super) fn to_json(&self) -> Value {
        json!({
            "case": self.case,
            "previous_revision": self.previous_revision,
            "draft_result": self.draft_result,
            "source_result": self.source_result,
            "conditional_publish_count": self.conditional_publish_count,
            "recovery_action": self.recovery_action,
            "logical_publications": self.logical_publications,
        })
    }
}

fn assert_content_free(serialized: &str) {
    let lower = serialized.to_ascii_lowercase();
    for marker in [
        "token",
        "secret",
        "password",
        "bearer",
        "sig=",
        "x-amz",
        "https://",
        "http://",
        "alex rivera",
        "private document",
    ] {
        assert!(
            !lower.contains(marker),
            "Q01 evidence must be content-free and carry no secret marker {marker:?}: {serialized}"
        );
    }
}

/// Assert the per-request publication invariant, verify the record contains no
/// document text or secret-shaped values, emit it as one JSON line, and return
/// it so the caller can assert the case-specific outcome too.
pub(super) fn emit_and_assert(record: Q01EvidenceRecord) -> Q01EvidenceRecord {
    assert!(!record.case.is_empty(), "Q01 record needs a case name");
    assert!(!record.draft_result.is_empty(), "Q01 record needs a draft result");
    assert!(!record.source_result.is_empty(), "Q01 record needs a source result");
    assert!(!record.recovery_action.is_empty(), "Q01 record needs a recovery action");
    assert!(
        record.conditional_publish_count <= 1,
        "one accepted request may perform at most one conditional publication: {record:?}"
    );
    assert!(
        record.logical_publications <= 1,
        "one accepted request may have at most one logical publication: {record:?}"
    );
    assert!(
        record.logical_publications <= record.conditional_publish_count,
        "a logical publication must be backed by an accepted conditional publish: {record:?}"
    );
    let value = record.to_json();
    let serialized = value.to_string();
    assert_content_free(&serialized);
    println!("Q01_EVIDENCE {serialized}");
    record
}
