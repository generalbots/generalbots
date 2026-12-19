use crate::apps_ui::batch_59::folder_root::docs_model::{blocks_joined, blocks_text, replay_html, CollabEdit, DocsRun};
use crate::apps_ui::batch_59::folder_root::support::{js_len, plain_text, require_text, suite};

struct Peer {
    article: String,
}

impl Peer {
    fn new(html: &str) -> Self {
        Self {
            article: html.to_string(),
        }
    }

    fn apply(&mut self, edit: &CollabEdit) {
        self.article = replay_html(&self.article, edit);
    }
}

fn assert_one_complete_body_replace(author: &DocsRun, original_html: &str, label: &str) {
    assert_eq!(
        author.edits.len(),
        1,
        "{label}: no second synthetic delta may follow the translation"
    );
    let edit = &author.edits[0];
    assert_eq!(edit.position, 0, "{label}: replacement starts at position 0");
    assert_eq!(
        edit.remove_length,
        js_len(&plain_text(original_html)),
        "{label}: removeLength must cover complete pre-image"
    );
    assert_eq!(
        edit.format.as_deref(),
        Some("html"),
        "{label}: frame must be formatted-body replacement"
    );
    assert_eq!(edit.content, author.article, "{label}: content must be complete translated body");
    assert_eq!(
        edit.length,
        js_len(&edit.content),
        "{label}: length must be complete content length"
    );
    assert!(
        author.pending_replace.is_none(),
        "{label}: pending replacement must be consumed"
    );
}

fn assert_peer_equals_autosave(author: &DocsRun, peer: &Peer, label: &str) -> String {
    let saved = author
        .autosaves
        .last()
        .cloned()
        .unwrap_or_else(|| { assert!(false, "{label}: translation must autosave"); unreachable!() });
    assert_eq!(peer.article, saved, "{label}: peer replay equals autosaved body");
    assert_eq!(author.article, saved, "{label}: author body equals autosaved body");
    assert_eq!(
        blocks_text(&peer.article).join(" | "),
        blocks_text(&saved).join(" | "),
        "{label}: every replayed block matches saved block"
    );
    saved
}

fn run_translation(original: &str, translated: &str) -> (DocsRun, Peer) {
    let mut author = DocsRun::new(original, true, true);
    let peer = Peer::new(original);
    assert!(
        author.translate("English", translated),
        "the translation must succeed"
    );
    (author, peer)
}

#[test]
fn source_replays_one_formatted_body_instead_of_plain_delta() {
    let translate = suite("docs/modules/17_translate.js");
    require_text(&translate, "article.dispatchEvent(new Event(\"input\", { bubbles: true }));", "editor input event");
    require_text(&translate, "emitCompleteDocsReplace(replacement);", "fallback emits complete replace");
    require_text(&translate, "article.__docsPendingReplace = {", "pending body replacement queued");
    require_text(&translate, "format: \"html\"", "complete formatted-body event");
    require_text(&translate, "content: replacement.html,", "event carries translated HTML");
    require_text(&translate, "length: replacement.html.length,", "event length is HTML length");
    require_text(&translate, "removeLength: replacement.removeLength,", "event keeps pre-image length");
    require_text(&translate, "await fetch(\"/api/docs/autosave\", {", "autosave follows translation");

    let editor = suite("docs/modules/03_editor.js");
    require_text(&editor, "var replacement = article.__docsPendingReplace || null;", "editor consumes pending replacement");
    require_text(&editor, "format: \"html\"", "editor emits formatted-body event");
    require_text(&editor, "length: replacement.html.length,", "editor carries body length");
    require_text(&editor, "removeLength: replacement.removeLength,", "editor carries remove length");
    require_text(&editor, "nextLength = typeof replacement.textLength === \"number\"", "editor notes plain text length");

    let collab = suite("docs/modules/05_collab.js");
    require_text(&collab, "if (msg.format === \"html\" && typeof msg.content === \"string\") {", "peer html receive branch");
    require_text(
        &collab,
        "article.innerHTML = typeof docsSanitizeHtml === \"function\" ? docsSanitizeHtml(msg.content) : \"\";",
        "peer swaps complete body",
    );
    require_text(&collab, "applyDeltaEdit(article, pos, msg.content, removeLength);", "text delta fallback remains");
    let state = suite("docs/modules/01_state.js");
    require_text(&state, "function applyDeltaEdit(article, position, content, removeLength)", "delta helper still exists");
}

#[test]
fn multi_block_translation_peer_replay_equals_autosaved_html() {
    let original = "<h1>Preço</h1><p>Olá <strong>mundo</strong> 😀</p><p>Prazo 42</p><blockquote>Nota do revisor</blockquote>";
    let translated = "<h1>Price</h1><p>Hello <strong>world</strong> 😀</p><p>Deadline 42</p><blockquote>Reviewer note</blockquote>";
    let (author, mut peer) = run_translation(original, translated);
    assert_one_complete_body_replace(&author, original, "multi-block");
    for edit in &author.edits {
        peer.apply(edit);
    }
    let saved = assert_peer_equals_autosave(&author, &peer, "multi-block");
    assert!(saved.contains("<strong>world</strong>"), "inline mark survives replay");
    assert!(saved.contains("😀"), "emoji survives replay");
    assert_eq!(blocks_text(&saved).len(), 4, "all four translated blocks present");
    assert!(saved.contains("Deadline 42"), "third block carries translation");
    assert!(saved.contains("Reviewer note"), "fourth block carries translation");
}

#[test]
fn mixed_changed_and_unchanged_blocks_keep_every_block_exact() {
    let original = "<h2>Preço</h2><p>42</p><p>Prazo</p>";
    let translated = "<h2>Price</h2><p>42</p><p>Deadline</p>";
    let (author, mut peer) = run_translation(original, translated);
    assert_one_complete_body_replace(&author, original, "mixed blocks");
    for edit in &author.edits {
        peer.apply(edit);
    }
    let saved = assert_peer_equals_autosave(&author, &peer, "mixed blocks");
    assert_eq!(
        blocks_joined(&saved),
        "h2:Price | p:42 | p:Deadline",
        "unchanged middle block stays and both changed blocks update"
    );
}

#[test]
fn translation_that_merges_blocks_replays_exactly() {
    let original = "<p>Um</p><p>Dois</p>";
    let translated = "<p>One and two</p>";
    let (author, mut peer) = run_translation(original, translated);
    assert_one_complete_body_replace(&author, original, "merged blocks");
    for edit in &author.edits {
        peer.apply(edit);
    }
    let saved = assert_peer_equals_autosave(&author, &peer, "merged blocks");
    assert_eq!(
        blocks_joined(&saved),
        "p:One and two",
        "replayed body has translated block count"
    );
}

#[test]
fn equal_length_blocks_still_emit_formatted_body() {
    let original = "<h1>Preço</h1><p>Prazo 42</p>";
    let translated = "<h1>Price</h1><p>Terms 42</p>";
    assert_eq!(
        js_len(&plain_text(original)),
        js_len(&plain_text(translated)),
        "fixture has equal plain-text length"
    );
    let (author, mut peer) = run_translation(original, translated);
    assert_one_complete_body_replace(&author, original, "equal length");
    for edit in &author.edits {
        peer.apply(edit);
    }
    let saved = assert_peer_equals_autosave(&author, &peer, "equal length");
    assert_eq!(
        blocks_joined(&saved),
        "h1:Price | p:Terms 42",
        "equal-length translation still reaches peer"
    );
}

#[test]
fn receipt_is_one_transaction_even_for_shorter_translation() {
    let original = "<p>Preço do produto quarenta e dois</p><p>Fim</p>";
    let translated = "<p>Price 42</p><p>End</p>";
    let (author, mut peer) = run_translation(original, translated);
    assert_one_complete_body_replace(&author, original, "shorter");
    assert_eq!(
        author.typing.len(),
        1,
        "sender announces typing once for the single transaction"
    );
    for edit in &author.edits {
        peer.apply(edit);
    }
    assert_peer_equals_autosave(&author, &peer, "shorter");
}
