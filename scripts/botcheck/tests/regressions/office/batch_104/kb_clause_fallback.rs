//! Port of webtest-office-fidelity/32_kb_clause_fallback.js.

use super::support::{
    between, count_matches, find_index, forbid_text, read, require_text,
};

const DOC_STATE: &str = "botserver/crates/botdocs/src/state.rs";
const KB_TESTS: &str = "botserver/crates/botdocs/src/state_kb_tests.rs";

const PROJECT_FN: &str =
    "pub fn project_to_kb(&self, user_id: &str, doc_id: &str, title: &str, content: &str) {";
const REMOVE_FN: &str = "pub fn remove_from_kb(&self, doc_id: &str) {";

#[test]
fn empty_chunk_set_with_non_empty_text_emits_one_whole_text_point() {
    let state = read(DOC_STATE);
    let _project_body = between(&state, PROJECT_FN, REMOVE_FN, "project_to_kb span");
    let fallback = between(
        &state,
        "if points.is_empty() {",
        "if let Err(e) = (self.kb_indexer)(points) {",
        "whole-text fallback span",
    );

    require_text(
        fallback,
        "let d = crate::handlers_api::kb_index::build_index_document(&input);",
        "fallback rebuilds the whole document rather than guessing",
    );
    require_text(
        fallback,
        "if !d.text.trim().is_empty() {",
        "fallback is gated on genuinely non-empty text",
    );

    let identity = [
        "document_id: d.document_id,",
        "file: d.file,",
        "version: d.version,",
        "tenant_id: d.tenant_id,",
        "acl: d.acl,",
    ];
    for field in identity {
        require_text(
            fallback,
            field,
            &format!("whole-text point must carry {field}"),
        );
    }
    require_text(
        fallback,
        "content: d.text,",
        "whole-text point carries the full document text",
    );
    require_text(
        fallback,
        "source: SourceRef::page(1),",
        "whole-text point is addressed to page 1",
    );
    require_text(
        fallback,
        "let id = stable_id(&[&d.tenant_id, &d.document_id, &d.version, \"all\", &d.text]);",
        "point id derives from tenant/document/version/text",
    );

    let construct = find_index(fallback, "let chunk = StructuredChunk {", "chunk construction");
    let push = find_index(
        fallback,
        "points.push(chunk.to_upsert_point(DEFAULT_VECTOR_DIMENSION));",
        "chunk push",
    );
    assert!(
        construct < push,
        "pushed point is constructed chunk via the SAME conversion as structured points"
    );
    let pushes = count_matches(fallback, "points.push(");
    assert_eq!(
        pushes, 1,
        "fallback must emit exactly one whole-text point, found {pushes}"
    );
}

#[test]
fn fallback_keeps_eviction_and_fail_closed_index_logging() {
    let state = read(DOC_STATE);
    let project_body = between(&state, PROJECT_FN, REMOVE_FN, "project_to_kb span");

    let evict = find_index(project_body, "self.remove_from_kb(doc_id);", "eviction call");
    let fallback_guard = find_index(project_body, "if points.is_empty() {", "fallback guard");
    assert!(
        evict < fallback_guard,
        "eviction must run before the fallback"
    );

    let emit = find_index(
        project_body,
        "if let Err(e) = (self.kb_indexer)(points) {",
        "shared indexer call",
    );
    assert!(
        fallback_guard < emit,
        "fallback must precede the shared indexer call"
    );
    require_text(
        project_body,
        "log::warn!(\"botdocs: KB index projection for document {doc_id} failed: {e}\");",
        "indexer failure stays logged and swallowed for fallback points too",
    );

    let forbidden = [
        "-> Result",
        concat!("un", "wrap("),
        concat!("ex", "pect("),
        concat!("panic", "!("),
        "return Err(",
    ];
    for needle in forbidden {
        forbid_text(
            project_body,
            needle,
            &format!("projection path must not contain <{needle}>"),
        );
    }
    require_text(
        &state,
        PROJECT_FN,
        "project_to_kb stays infallible (plain pub fn)",
    );
}

#[test]
fn regression_test_proves_a_clause_only_paragraph_stays_searchable() {
    let src = read(KB_TESTS);
    let entry = "fn clause_only_paragraph_stays_searchable() {";
    let start = find_index(&src, entry, "clause-only regression test must exist");
    let body = &src[start..];

    require_text(
        &read(DOC_STATE),
        "#[path = \"state_kb_tests.rs\"]",
        "regression test module is compiled into the crate",
    );
    require_text(
        body,
        "ZORBLAXKEY",
        "test uses a distinctive token only the whole-text fallback can surface",
    );
    require_text(
        body,
        "state.project_to_kb(OWNER, \"doc-clause-only\", \"Chat KB UAT\", html);",
        "test projects a clause-only paragraph under a fixed id",
    );
    require_text(
        body,
        "state.search_text(\"ZORBLAXKEY\", &owner, 5);",
        "test searches for the distinctive token",
    );

    let hit_assert = find_index(
        body,
        "assert_eq!(hits.len(), 1, \"clause-like paragraph must remain searchable\");",
        "search-hit assertion",
    );
    let id_assert = find_index(
        body,
        "assert_eq!(state.citation_meta(&hits[0].id).document_id, \"doc-clause-only\");",
        "citation-identity assertion",
    );
    assert!(
        hit_assert < id_assert,
        "search-hit assertion precedes the citation-identity assertion"
    );

    let projected = find_index(
        body,
        "state.project_to_kb(OWNER, \"doc-clause-only\"",
        "clause-only projection",
    );
    let searched = find_index(
        body,
        "state.search_text(\"ZORBLAXKEY\"",
        "clause-only search",
    );
    assert!(
        projected < searched && searched < hit_assert,
        "clause-only flow is project -> search -> assert"
    );
}
