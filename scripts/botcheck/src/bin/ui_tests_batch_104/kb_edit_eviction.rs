//! Port of webtest-office-fidelity/30_kb_edit_eviction.js.

use super::support::{
    between, find_index, forbid_text, ordered, read, require_text,
};

const DOC_STATE: &str = "botserver/crates/botdocs/src/state.rs";
const KB_TESTS: &str = "botserver/crates/botdocs/src/state_kb_tests.rs";

const PROJECT_FN: &str =
    "pub fn project_to_kb(&self, user_id: &str, doc_id: &str, title: &str, content: &str) {";
const REMOVE_FN: &str = "pub fn remove_from_kb(&self, doc_id: &str) {";
const REINDEX_FN: &str = "pub async fn reindex_persisted_documents(&self) -> usize {";
const PREFIX: &str = "format!(\"{doc_id}.html\")";

#[test]
fn project_to_kb_evicts_doc_html_points_before_reindexing_an_edit() {
    let state = read(DOC_STATE);
    let body = between(&state, PROJECT_FN, REMOVE_FN, "project_to_kb span");

    require_text(
        body,
        "self.remove_from_kb(doc_id);",
        "projection must evict previous points first",
    );
    require_text(
        body,
        &format!("source_ref = {PREFIX}"),
        "projection still builds points under the {doc_id}.html source",
    );

    let evict = find_index(body, "self.remove_from_kb(doc_id);", "eviction call");
    let build = find_index(
        body,
        "crate::handlers_api::kb_index::build_upsert_points(&input);",
        "replacement point construction",
    );
    let insert = find_index(body, "(self.kb_indexer)(points)", "index insertion");
    assert!(
        evict < build && build < insert,
        "eviction must precede point construction and index insertion"
    );
    ordered(
        body,
        "self.remove_from_kb(doc_id);",
        &format!("let source_ref = {PREFIX}"),
        "eviction must happen before replacement source reference is created",
    );
}

#[test]
fn removal_uses_the_same_source_prefix_and_never_fails_a_save() {
    let state = read(DOC_STATE);
    let remove_body = between(&state, REMOVE_FN, REINDEX_FN, "remove_from_kb span");
    let project_body = between(&state, PROJECT_FN, REMOVE_FN, "project_to_kb span");

    require_text(
        remove_body,
        &format!("source_prefix = {PREFIX}"),
        "removal addresses the {doc_id}.html prefix",
    );
    require_text(
        project_body,
        &format!("source_ref = {PREFIX}"),
        "projection addresses the same {doc_id}.html prefix",
    );
    require_text(
        remove_body,
        "let removed = index.remove(&source_prefix);",
        "prefix is actually used to remove points, not just computed",
    );
    require_text(
        remove_body,
        "match self.kb_index.try_write() {",
        "removal observes lock contention",
    );
    require_text(
        remove_body,
        "Err(_) => log::warn!(\"botdocs: KB index busy; removal for {doc_id} skipped\"),",
        "busy lock is a logged skip, not a propagated error",
    );

    require_text(&state, REMOVE_FN, "remove_from_kb stays infallible (plain pub fn)");
    require_text(&state, PROJECT_FN, "project_to_kb stays infallible (plain pub fn)");
    require_text(
        project_body,
        "log::warn!(\"botdocs: KB index projection for document {doc_id} failed: {e}\")",
        "indexer failure is logged and swallowed",
    );

    let forbidden = [
        "-> Result",
        concat!("un", "wrap("),
        concat!("ex", "pect("),
        concat!("panic", "!("),
    ];
    for (index, span) in [remove_body, project_body].iter().enumerate() {
        for needle in forbidden {
            forbid_text(
                span,
                needle,
                &format!("save path {index} must not contain <{needle}>"),
            );
        }
    }
}

#[test]
fn regression_test_asserts_old_term_absence_and_new_term_presence_after_edit() {
    let entry = "fn editing_document_replaces_indexed_points() {";
    let src = read(KB_TESTS);
    let start = find_index(&src, entry, "editing regression test must exist");
    let body = &src[start..];

    require_text(
        &read(DOC_STATE),
        "#[path = \"state_kb_tests.rs\"]",
        "regression test module is compiled into the crate",
    );
    require_text(
        body,
        "state.project_to_kb(OWNER, \"doc-edit\", \"Employment\", HTML);",
        "test projects the original document under a fixed id",
    );
    require_text(
        body,
        "state.project_to_kb(OWNER, \"doc-edit\", \"Employment\", revised);",
        "test re-projects the SAME id with revised content",
    );

    let old_empty = find_index(
        body,
        "state.search_text(\"ZANZIBARCLAUSE\", &owner, 5).is_empty()",
        "old-term absence assertion",
    );
    find_index(
        body,
        "\"stale chunks must be evicted when a document is edited\"",
        "stale chunk message",
    );
    let new_present = find_index(
        body,
        "state.search_text(\"QUASARCLAUSE\", &owner, 5).len(), 1",
        "new-term presence assertion",
    );
    assert!(
        old_empty < new_present,
        "old-term eviction is asserted before the new-term hit"
    );
}
