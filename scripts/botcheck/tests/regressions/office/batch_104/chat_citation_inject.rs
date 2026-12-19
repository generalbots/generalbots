//! Port of webtest-office-fidelity/31_chat_citation_inject.js.

use super::support::{
    between, find_index, forbid_match, forbid_text, ordered, read, require_match, require_text,
    window,
};
use regex::Regex;

const SUB_ROUTES: &str = "botserver/src/main_module/routes/feature_merge_office/sub_routes.rs";
const PIPELINE: &str = "botserver/src/core/bot/pipeline/enriched_llm/mod.rs";
const CITATION: &str = "botserver/src/core/bot/pipeline/enriched_llm/citation_inject.rs";

#[test]
fn docs_feature_block_publishes_arc_doc_state_into_app_state_extensions() {
    let src = read(SUB_ROUTES);
    let docs_block = between(
        &src,
        "#[cfg(feature = \"docs\")]",
        "#[cfg(feature = \"paper\")]",
        "docs feature block",
    );

    require_text(
        docs_block,
        "let docs_state = Arc::new(botdocs::state::DocState::with_in_memory_kb_index(",
        "docs block builds shared DocState with in-memory KB index",
    );
    require_text(
        docs_block,
        "app_state.extensions.insert_blocking(docs_state.clone());",
        "shared DocState is published into AppState.extensions",
    );

    let built = find_index(docs_block, "let docs_state = Arc::new(", "docs state construction");
    let published = find_index(
        docs_block,
        "app_state.extensions.insert_blocking(docs_state.clone());",
        "docs state publication",
    );
    assert!(built < published, "state must exist before it is published");
    require_text(
        docs_block,
        ".with_state(docs_state)",
        "the same state also drives the docs routes",
    );
    forbid_text(
        docs_block,
        "insert_blocking(HTML",
        "extensions must never receive document content",
    );
    forbid_text(
        docs_block,
        "insert_blocking(content",
        "extensions must never receive document content",
    );
}

#[test]
fn citation_injection_runs_after_inject_kb_and_fails_closed() {
    let pipeline = read(PIPELINE);
    let turn = between(
        &pipeline,
        "pub(super) async fn build_and_stream(",
        "#[cfg(feature = \"docs\")]\nmod citation_inject;",
        "build_and_stream span",
    );
    let call = "citation_inject::inject_saved_doc_citations(";
    let inject_kb = "super::kb::inject_kb(";

    require_text(turn, inject_kb, "KB injection must be part of the turn");
    require_text(
        turn,
        call,
        "build_and_stream must invoke citation injection seam",
    );
    ordered(
        turn,
        inject_kb,
        call,
        "citation injection must run after inject_kb",
    );

    let from = find_index(turn, call, "citation injection call");
    let args = window(turn, from, 320);
    for arg in [
        "&state.extensions,",
        "&state.bucket_name,",
        "user_id,",
        "&user_query,",
        "&mut messages_val,",
    ] {
        require_text(args, arg, &format!("citation injection must pass {arg}"));
    }
    require_text(args, ".await;", "citation injection must be awaited");

    let citation = read(CITATION);
    require_text(
        &citation,
        "if user_id.is_nil() {\n        return None;\n    }",
        "nil principal resolves to no UserContext",
    );

    let guards = [
        (
            "let Some(principal) = principal_for(user_id, bucket_name) else {",
            "unresolved principal returns before any search or prompt mutation",
        ),
        (
            "let Some(docs) = docs_from(extensions).await else {",
            "unpublished Docs state returns before any search or prompt mutation",
        ),
    ];
    for (guard, label) in guards {
        let at = find_index(&citation, guard, label);
        let span = window(&citation, at, 420);
        let ret = match span.find("return;") {
            Some(pos) => pos,
            None => {
                assert!(false, "{label}: missing early return");
                0
            }
        };
        let search = match span.find("docs.search_text") {
            Some(pos) => pos,
            None => {
                assert!(false, "{label}: missing docs.search_text guard window");
                0
            }
        };
        assert!(ret < search, "{label}");
    }

    require_text(
        &citation,
        "extensions.get::<Arc<DocState>>().await",
        "docs_from resolves Arc<DocState> published by producer",
    );
    require_text(
        &citation,
        "extensions.get::<DocState>().await",
        "docs_from also tolerates directly inserted DocState",
    );

    let guarded = between(
        &citation,
        "pub(super) async fn inject_saved_doc_citations(",
        "#[cfg(test)]",
        "injection seam span",
    );
    let append = find_index(guarded, "append_lines(messages, &lines);", "prompt append");
    let principal_guard = find_index(
        guarded,
        "let Some(principal) = principal_for(user_id, bucket_name) else",
        "principal fail-closed guard",
    );
    let docs_guard = find_index(
        guarded,
        "let Some(docs) = docs_from(extensions).await else",
        "docs fail-closed guard",
    );
    assert!(
        principal_guard < docs_guard && docs_guard < append,
        "both fail-closed guards must precede the prompt append"
    );
}

#[test]
fn citation_lines_are_identity_only_capped_at_three_and_unit_tested() {
    let citation = read(CITATION);
    let line_body = between(&citation, "fn citation_line(", "fn append_lines(", "citation_line span");

    let fields = [
        "\"document_id\": meta.document_id,",
        "\"file\": meta.file,",
        "\"version\": meta.version,",
        "\"section\": hit.section,",
        "\"page\": hit.source.page,",
    ];
    for field in fields {
        require_text(line_body, field, &format!("citation line must include {field}"));
    }
    let emitted_rx = match Regex::new(r#""[a-z_]+":"#) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad emitted field regex: {error}");
            return;
        }
    };
    let emitted = emitted_rx.find_iter(line_body).count();
    assert_eq!(
        emitted,
        fields.len(),
        "citation line must contain exactly the five allowed fields, found {emitted}"
    );

    for forbidden in ["content", "text", "body", "score", "query", "chunk", "html", "payload"] {
        forbid_text(
            line_body,
            &format!("\"{forbidden}\""),
            &format!("citation line must not emit {forbidden}"),
        );
    }

    require_text(
        &citation,
        "const MAX_CITATIONS: usize = 3;",
        "hard ceiling is three citation lines",
    );
    require_text(
        &citation,
        "docs.search_text(user_query, &principal, MAX_CITATIONS)",
        "search itself is capped at MAX_CITATIONS",
    );
    require_text(
        &citation,
        ".take(MAX_CITATIONS)",
        "collected hits are capped at MAX_CITATIONS",
    );
    require_text(
        &citation,
        r#"lines.join("\n")"#,
        "each citation is one newline-separated line",
    );

    require_text(&citation, "#[cfg(test)]", "unit test module compiled into crate");
    require_text(
        &citation,
        "#[tokio::test]\n    async fn authenticated_turn_gets_citation_only_lines() {",
        "authenticated citation-only test exists",
    );
    require_text(
        &citation,
        "#[tokio::test]\n    async fn nil_principal_injects_no_citation_lines() {",
        "nil-principal fail-closed test exists",
    );
    require_text(
        &citation,
        "for leaked in [\"ninety days\", \"ZANZIBARCLAUSE\", \"content\", \"payload\"]",
        "authenticated test asserts bytes and content fields never leak",
    );
    require_text(
        &citation,
        "assert_eq!(system_content(&messages), \"base prompt\");",
        "nil-principal test asserts system message is untouched",
    );

    let test_start = find_index(
        &citation,
        "async fn authenticated_turn_gets_citation_only_lines() {",
        "authenticated test span",
    );
    let test_span = &citation[test_start..];
    require_text(
        test_span,
        "citations >= 1 && citations <= MAX_CITATIONS",
        "test asserts injected line count stays within cap",
    );
    require_match(
        &citation,
        r"for leaked in \[",
        "leak checklist remains looped",
    );
}
