use super::find_model::FindOptions;
use super::scoped_model::{ScopedDoc, ScopedMatch};
use super::support::{require_text, suite};

const FIXTURE: &str =
    "<table><tbody><tr><td><p>cat</p></td></tr></tbody></table><p>c<strong>at</strong></p>";

fn range_keys(matches: &[ScopedMatch]) -> Vec<String> {
    matches
        .iter()
        .map(|item| {
            item.segments
                .iter()
                .map(|segment| format!("{}:{}:{}", segment.node, segment.start, segment.end))
                .collect::<Vec<_>>()
                .join("|")
        })
        .collect()
}

#[test]
fn overlapping_td_and_p_scopes_are_collapsed() {
    let doc = ScopedDoc::from_fixture(FIXTURE);
    let body: Vec<_> = doc
        .body_scopes()
        .into_iter()
        .filter(|(scope, _, _)| scope == "body")
        .collect();
    assert_eq!(body.len(), 2);
    for (outer_index, outer) in body.iter().enumerate() {
        for (inner_index, inner) in body.iter().enumerate() {
            if outer_index == inner_index {
                continue;
            }
            let contains = doc.contains_node(outer.1, inner.1);
            let same_text = doc.text_content_of(outer.1) == doc.text_content_of(inner.1);
            assert!(
                !(contains && same_text),
                "a wrapper and its identical child must not both be searched"
            );
        }
    }
}

#[test]
fn concatenated_block_text_matches_word_split_by_strong() {
    let doc = ScopedDoc::from_fixture(FIXTURE);
    let matches = doc.find_matches("cat", &FindOptions::default());
    assert_eq!(matches.len(), 2);
    assert!(matches.iter().all(|item| item.text == "cat"));
    assert_ne!(matches[0].node, matches[1].node);
    assert!(matches.iter().any(|item| item.segments.len() == 2));
    let keys = range_keys(&matches);
    assert_ne!(keys[0], keys[1]);
}

#[test]
fn replace_all_writes_tiger_twice_never_tigerer() {
    let mut doc = ScopedDoc::from_fixture(FIXTURE);
    let count = doc.replace_all("cat", "tiger");
    assert_eq!(count, 2);
    let cells = doc.nodes_with_tag("td");
    let paragraphs = doc.nodes_with_tag("p");
    assert_eq!(cells.len(), 1);
    assert_eq!(doc.text_content_of(cells[0]), "tiger");
    assert_eq!(paragraphs.len(), 2);
    for paragraph in paragraphs {
        assert_eq!(doc.text_content_of(paragraph), "tiger");
    }
    assert_eq!(doc.text_content_of(doc.article()), "tigertiger");
    assert!(!doc.inner_html().contains("tigerer"));
    assert_eq!(
        doc.statuses.last().map(String::as_str),
        Some("Replaced 2 occurrences")
    );
}

#[test]
fn shipped_modules_collapse_scopes_and_search_logical_runs() {
    let core = suite("docs/modules/19_nav_core.js");
    for needle in [
        "function isExactTextWrapper(node, nodes)",
        "if (isExactTextWrapper(node, nodes)) return;",
        "if (String(inner.textContent || \"\") === text) return true;",
    ] {
        require_text(&core, needle, "nav core scope wrapper filter");
    }
    let find = suite("docs/modules/21_find_replace.js");
    for needle in [
        "function collectRuns(scope, style)",
        "function isRunBarrier(element)",
        "var BLOCK_TAGS = {",
        "var PROTECTED_TAGS = {",
        "var seen = Object.create(null);",
        "if (seen[key]) continue;",
        "NS.status(tr(\"docs-find-replaced\", \"Replaced {$n} occurrences\", { n: count }));",
    ] {
        require_text(&find, needle, "find/replace logical run contract");
    }
}
