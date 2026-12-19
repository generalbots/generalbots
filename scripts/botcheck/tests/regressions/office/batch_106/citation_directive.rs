use super::support::{
    between, find_index, ordered, read, require_text, slice_between, slice_from,
};
use regex::Regex;

const CITATION: &str = "botserver/src/core/bot/pipeline/enriched_llm/citation_inject.rs";
const PIPELINE: &str = "botserver/src/core/bot/pipeline/enriched_llm/mod.rs";

fn contains(rel: &str, needle: &str, message: &str) {
    let src = read(rel);
    assert!(
        src.contains(needle),
        "{message} <{needle}> in {rel}"
    );
}

fn directive_body() -> String {
    let src = read(CITATION);
    between(
        &src,
        "const CITATION_DIRECTIVE: &str = \"",
        "\";",
        "directive body",
    )
}

fn tail_chars(text: &str, count: usize) -> String {
    let mut chars: Vec<char> = text.chars().collect();
    if chars.len() > count {
        chars = chars.split_off(chars.len() - count);
    }
    chars.into_iter().collect()
}

#[test]
fn citation_directive_is_self_delimited_mandates_citations_and_precedes_json() {
    let d = directive_body();
    assert!(
        d.len() > 400,
        "non-vacuity: directive must be substantial, found {}",
        d.len()
    );

    let header_at = find_index(
        &d,
        "SAVED DOCUMENT CITATIONS (authoritative identity metadata)",
        "directive header",
    );
    assert!(
        header_at < 60,
        "directive starts with its own header :: <{}>",
        slice_between(&d, 0, d.len().min(100), "header preview")
    );
    let tail = tail_chars(&d, 120);
    require_text(
        &tail,
        "never fabricate or reproduce the document's text, clauses or body.",
        "directive ends with its own closing rule",
    );
    for rule in [
        "These records prove the listed documents EXIST in the user's Drive",
        "Treat them as valid evidence for this answer.",
        "You MUST cite the relevant document by its exact file name, version, section and page",
        "Never omit the citation when a record matches the question.",
        "Do NOT say the document was not found, is missing, or is absent from Drive when a record matches.",
    ] {
        require_text(
            &d,
            rule,
            &format!("directive must contain rule <{rule}>"),
        );
    }

    let citation = read(CITATION);
    let append_body = between(
        &citation,
        "fn append_lines(",
        "/// Resolve the shared Docs state",
        "append_lines body",
    );
    require_text(
        &append_body,
        "format!(\"{CITATION_DIRECTIVE}\\n{}\", lines.join(\"\\n\"));",
        "block must join directive first, then newline-separated JSON lines",
    );
    ordered(
        &append_body,
        "{CITATION_DIRECTIVE}",
        "lines.join(",
        "directive must precede the identity records in append_lines",
    );
    ordered(
        &append_body,
        "{content}",
        "{block}",
        "injected block must follow the original system prompt",
    );

    let pipeline = read(PIPELINE);
    let turn = between(
        &pipeline,
        "pub(super) async fn build_and_stream(",
        "#[cfg(feature = \"docs\")]\nmod citation_inject;",
        "turn span",
    );
    ordered(
        &turn,
        "super::kb::inject_kb(",
        "citation_inject::inject_saved_doc_citations(",
        "citation injection must run after inject_kb",
    );
    require_text(
        &pipeline,
        "#[cfg(feature = \"docs\")]\n    citation_inject::inject_saved_doc_citations(",
        "citation injection is gated by the docs feature",
    );
}

#[test]
fn citation_dto_is_identity_only_and_directive_avoids_content() {
    let citation = read(CITATION);
    let line_body = between(&citation, "fn citation_line(", "fn append_lines(", "citation_line body");
    let fields = [
        "\"document_id\": meta.document_id,",
        "\"file\": meta.file,",
        "\"version\": meta.version,",
        "\"section\": hit.section,",
        "\"page\": hit.source.page,",
    ];
    for field in fields {
        require_text(
            &line_body,
            field,
            &format!("citation DTO must emit <{field}>"),
        );
    }
    let emitted = match Regex::new("\"[a-z_]+\":") {
        Ok(rx) => rx.find_iter(&line_body).count(),
        Err(error) => {
            assert!(false, "bad regex: {error}");
            0
        }
    };
    assert_eq!(
        emitted,
        fields.len(),
        "citation DTO must emit exactly five identity fields, found {emitted}"
    );
    for forbidden in ["content", "text", "body", "score", "query", "chunk", "html", "payload"] {
        assert!(
            !line_body.contains(&format!("\"{forbidden}\"")),
            "citation DTO must not emit <{forbidden}>"
        );
    }

    let d = directive_body();
    assert!(
        !d.contains("content") && !d.contains("Content"),
        "directive deliberately avoids the literal word 'content'"
    );
}

#[test]
fn citation_unit_tests_assert_directive_ordering_and_no_system_branch() {
    let src = read(CITATION);
    let names = [
        "authenticated_turn_gets_citation_only_lines",
        "nil_principal_injects_no_citation_lines",
        "rendered_prompt_has_citation_instruction_before_identity_lines",
        "created_system_message_keeps_instruction_first",
    ];
    for name in names {
        require_text(
            &src,
            &format!("#[tokio::test]\n    async fn {name}() {{"),
            &format!("unit test {name} exists"),
        );
    }
    let declared = super::support::count_matches(&src, "#[tokio::test]");
    assert!(
        declared >= 4,
        "non-vacuity: at least four tokio tests must ship, found {declared}"
    );

    let order_at = find_index(
        &src,
        "async fn rendered_prompt_has_citation_instruction_before_identity_lines() {",
        "ordering test",
    );
    let created_at = find_index(
        &src,
        "async fn created_system_message_keeps_instruction_first() {",
        "created-system-message test",
    );
    assert!(
        order_at < created_at,
        "ordering test must precede the created-system-message test"
    );
    let order_test = slice_between(&src, order_at, created_at, "ordering test body");
    for needle in [
        "system.contains(\"SAVED DOCUMENT CITATIONS\")",
        "system.contains(\"MUST cite\")",
        "system.contains(\"file name, version, section and page\")",
        "system.contains(\"Do NOT say the document was not found\")",
    ] {
        require_text(
            &order_test,
            needle,
            &format!("ordering test must detect <{needle}>"),
        );
    }
    assert!(
        order_test.contains("base_at < directive_at")
            && order_test.contains("directive_at < first_json_at"),
        "ordering test must assert base < directive < first JSON"
    );

    let created = slice_from(&src, "async fn created_system_message_keeps_instruction_first() {", "created test");
    assert!(
        created.contains("assert_eq!(messages[0][\"role\"], \"system\");")
            && created.contains("assert_eq!(messages[1][\"role\"], \"user\");"),
        "no-system-message test must assert the block is inserted at index 0"
    );
    assert!(
        created.contains("directive_at < first_json_at"),
        "no-system-message test must re-assert directive-before-JSON ordering"
    );
    contains(
        CITATION,
        "array.insert(0, serde_json::json!({ \"role\": \"system\", \"content\": block }));",
        "append_lines creates a system message at index 0 when none exists",
    );
}
