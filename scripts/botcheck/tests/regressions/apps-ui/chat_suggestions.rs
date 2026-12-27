//! Offline source contract for Chat suggestion rendering (#4734).

use std::fs;
use std::path::PathBuf;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

#[test]
fn unusable_suggestions_clear_the_container_without_hiding_empty_state() {
    let path = repo_root().join("botui/ui/suite/chat/chat-suggestions.js");
    let source = fs::read_to_string(path).expect("read Chat suggestion renderer");
    let normalize = source
        .find("var usable = Array.isArray(suggestions)")
        .expect("suggestions are type checked before iteration");
    let empty = source
        .find("if (!usable.length)")
        .expect("empty and malformed payloads have a clear path");
    let hide = source
        .find("hideChatEmptyState()")
        .expect("valid suggestions hide the empty state");
    assert!(
        normalize < empty && empty < hide,
        "empty payloads must exit before hiding the empty state"
    );
    assert!(source.contains("suggestionsEl.classList.remove(\"has-bot-suggestions\")"));
    assert!(
        source.contains("chip.type = \"button\""),
        "suggestion chips must not submit an enclosing form"
    );
}
