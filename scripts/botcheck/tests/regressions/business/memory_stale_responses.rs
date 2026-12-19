//! Static regression contract for Vibe 5 issue #4423.
//!
//! Memory Save/Forget requests are asynchronous.  A late response must be
//! scoped to the request, workspace and selection that created it; otherwise
//! an older draft can replace the currently selected memory.

use std::fs;

fn repo_file(path: &str) -> String {
    let root = std::env::var("CARGO_MANIFEST_DIR")
        .unwrap_or_else(|_| "/workspace/work/generalbots/scripts/botcheck".to_string());
    fs::read_to_string(format!("{root}/../../{path}")).expect("repository file exists")
}

fn section<'a>(source: &'a str, start: &str, end: &str) -> &'a str {
    let from = source.find(start).expect("section start exists");
    let rest = &source[from..];
    let to = rest.find(end).expect("section end exists");
    &rest[..to]
}

#[test]
fn stale_memory_save_and_forget_responses_are_isolated() {
    let review = repo_file("botui/ui/suite/memory/memory-review.js");

    assert!(
        review.contains("var MEM_REVIEW_INSTANCE")
            && review.contains("var memTokenSequence = 0"),
        "each review instance gives asynchronous requests an identity"
    );
    assert!(
        review.contains("function memTokenKind(kind, itemId, revision)")
            && review.contains("memContext()")
            && review.contains("String(itemId)")
            && review.contains("String(revision || 0)"),
        "request tokens include workspace, item and draft revision"
    );
    assert!(
        review.contains("function memOwns(map, itemId, token, context)")
            && review.contains("map[itemId] === token")
            && review.contains("memContext() === context"),
        "late responses are ignored when request ownership or workspace changed"
    );

    let save = section(&review, "async function memSaveDraft", "function memCancelDraft");
    for expected in [
        "const itemId = item.id;",
        "const revision = MemState.draftRevision || 0;",
        "const selectionRevision = MemState.selectionRevision || 0;",
        "MemState.saveRequests[itemId] = token;",
        "if (!memOwns(MemState.saveRequests, itemId, token, context)) return;",
        "MemState.selectedId === itemId",
        "(MemState.draftRevision || 0) === revision",
        "(MemState.selectionRevision || 0) === selectionRevision",
    ] {
        assert!(save.contains(expected), "save guard contains `{expected}`");
    }
    assert!(
        save.matches("if (!memOwns(MemState.saveRequests, itemId, token, context)) return;").count() >= 2,
        "both successful and rejected late Save responses are ignored"
    );

    let forget = section(&review, "async function memForgetSelected", "async function togglePin");
    for expected in [
        "const itemId = item.id;",
        "MemState.forgetRequests[itemId] = token;",
        "if (!memOwns(MemState.forgetRequests, itemId, token, context)) return;",
        "MemState.items = MemState.items.filter(function (entry) { return entry.id !== itemId; });",
        "MemState.selectedId === itemId",
        "(MemState.draftRevision || 0) === revision",
        "(MemState.selectionRevision || 0) === selectionRevision",
        "MemState.forgetOpen = true;",
    ] {
        assert!(forget.contains(expected), "forget guard contains `{expected}`");
    }
    assert!(
        forget.matches("if (!memOwns(MemState.forgetRequests, itemId, token, context)) return;").count() >= 2,
        "both successful and rejected late Forget responses are ignored"
    );
}
