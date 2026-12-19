use super::support::{
    between, count_matches, find_index, from, ordered, read, require_file, require_text,
};

const CHUNKER: &str = "botserver/crates/botcore/src/kb/structured/chunker.rs";
const DOC_STATE: &str = "botserver/crates/botdocs/src/state.rs";

const NUMBERED_FN: &str = "fn numbered_heading(line: &str) -> Option<(usize, String, String)> {";
const SET_HEADING_FN: &str = "fn set_heading(";
const CHUNK_DOC_FN: &str = "pub fn chunk_document(";
const FLUSH_FN: &str = "fn flush(";

#[test]
fn numbered_heading_rejects_clause_prose_so_it_stays_in_body() {
    let numbered = between(CHUNKER, NUMBERED_FN, SET_HEADING_FN);
    let chunk_doc = between(CHUNKER, CHUNK_DOC_FN, FLUSH_FN);

    require_text(
        &numbered,
        "let title = candidate[number_end..]",
        "title is extracted before the prose screen",
    );
    let guard =
        "if line.chars().count() > 120 || matches!(title.chars().last(), Some('.' | '!' | '?')) {";
    ordered(
        &numbered,
        &[
            "// A clause number at the start of prose is not a heading: require a",
            "// short, title-like line so the sentence survives as body content.",
            guard,
        ],
        "numbered_heading prose guard",
    );
    let rejection = between(CHUNKER, guard, "let level = number.chars()");
    require_text(
        &rejection,
        "return None;",
        "long / sentence-ending lines are rejected, not turned into headings",
    );

    require_text(
        &chunk_doc,
        "if let Some((level, number, title)) = Self::numbered_heading(line) {",
        "chunk_document still routes candidate headings through numbered_heading",
    );
    assert_eq!(
        count_matches(&chunk_doc, "state.lines.push(line.to_string());"),
        2,
        "chunk_document must keep both the heading embed push and the generic body push"
    );
}

#[test]
fn short_clause_headings_keep_locator_and_embed_heading_text() {
    require_file(CHUNKER, NUMBERED_FN, "numbered_heading is still the heading parser");
    let branch_start = "if let Some((level, number, title)) = Self::numbered_heading(line) {";
    let embed_push = "state.lines.push(line.to_string());";
    let src = read(CHUNKER);
    let start = find_index(&src, branch_start, "numbered-heading branch");
    let tail = from(&src, branch_start, "numbered-heading branch");
    let offset = find_index(tail, embed_push, "heading embed push");
    let end = start + offset + embed_push.len();
    let branch = match src.get(start..end) {
        Some(part) => part,
        None => "",
    };

    ordered(
        branch,
        &[
            "let label = if title.is_empty() {",
            "Self::set_heading(&mut state.headings, level, label);",
            "if number.contains('.') {",
            "state.clause = Some(number);",
            "// Embed the heading text so heading-only queries can match.",
            "state.lines.push(line.to_string());",
        ],
        "short-heading locator and embed sequence",
    );

    let source_ref = between(
        CHUNKER,
        "fn source_ref(state: &SectionState) -> SourceRef {",
        "fn window_chunks(",
    );
    ordered(
        &source_ref,
        &[
            "} else if let Some(clause) = &state.clause {",
            "SourceRef::clause(clause.clone())",
        ],
        "clause locator becomes the chunk source",
    );
}

#[test]
fn clause_prose_regressions_and_botdocs_empty_chunk_fallback_remain() {
    let src = read(CHUNKER);
    require_file(CHUNKER, "#[cfg(test)]", "chunker test module is compiled in");

    let cases: &[(&str, &[&str])] = &[
        (
            "fn prose_clause_number_stays_in_body() {",
            &[
                "chunk(\"Clause 7.3:",
                "assert_eq!(c[0].source.kind, SourceKind::Page);",
                "ZORBLAXKEY",
            ],
        ),
        (
            "fn short_clause_heading_keeps_locator() {",
            &[
                "assert!(c.iter().any(|x| x.source.kind == SourceKind::Clause));",
                "assert!(c.iter().any(|x| x.source.locator == \"7.3\"));",
            ],
        ),
        (
            "fn heading_text_is_embedded_in_content() {",
            &["assert!(c.iter().any(|x| x.content.contains(\"Clause 7.3 Notice\")));"],
        ),
    ];

    let mut last: Option<usize> = None;
    for case in cases {
        let entry = case.0;
        let marks = case.1;
        let at = find_index(&src, entry, "chunker regression test");
        if let Some(previous) = last {
            assert!(
                at > previous,
                "regression test order broken at <{entry}>"
            );
        }
        last = Some(at);
        let body = from(&src, entry, "chunker regression test body");
        for marker in marks {
            require_text(
                body,
                *marker,
                &format!("<{entry}> must assert <{marker}>"),
            );
        }
    }

    let fallback = between(
        DOC_STATE,
        "if points.is_empty() {",
        "if let Err(e) = (self.kb_indexer)(points) {",
    );
    require_text(
        &fallback,
        "keep such non-empty documents searchable (#2499)",
        "the empty-chunk fallback is documented as the clause-paragraph guard",
    );
    ordered(
        &fallback,
        &[
            "build_index_document(&input)",
            "if !d.text.trim().is_empty() {",
            "content: d.text,",
            "points.push(chunk.to_upsert_point(DEFAULT_VECTOR_DIMENSION));",
        ],
        "botdocs whole-text fallback",
    );
    assert_eq!(
        count_matches(&fallback, "points.push("),
        1,
        "the fallback emits exactly one whole-text point"
    );
}
