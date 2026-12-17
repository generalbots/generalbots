use super::support::{require_text, suite};
use super::docs_structure_model::{deliver, replay, tag_count, DocHarness};

#[test]
fn docs_enter_structure_source_contracts() {
    let editor = suite("docs/modules/03_editor.js");
    require_text(&editor, "docsCollabStructurePayload", "editor emits structural events");
    require_text(
        &editor,
        "window.GBCollab.sendEdit(structure);",
        "editor sends the structural event",
    );
    let structure = suite("docs/modules/05a_collab_structure.js");
    for needle in [
        "window.docsCollabStructurePayload = docsCollabStructurePayload;",
        "window.docsApplyStructureEdit = docsApplyStructureEdit;",
        "inputType === \"insertParagraph\"",
        "inputType === \"insertLineBreak\"",
    ] {
        require_text(&structure, needle, "docs structure operation contract");
    }
    let collab = suite("docs/modules/05_collab.js");
    require_text(
        &collab,
        "msg.format === \"paragraph\" || msg.format === \"lineBreak\"",
        "collab receive path dispatches structural events",
    );
    require_text(
        &collab,
        "docsApplyStructureEdit(article, msg)",
        "collab apply path installs block snapshots",
    );
}

#[test]
fn enter_emits_one_paragraph_event_and_peer_matches_author() {
    let mut author = DocHarness::new("<p>ABCD</p>");
    let mut peer = DocHarness::new("<p>ABCD</p>");
    author.press("Enter", "<p>AB</p><p>CD</p>", 2);
    assert_eq!(author.edits.len(), 1, "Enter emits exactly one collaboration event");
    let edit = author.edits[0].clone();
    assert_eq!(edit.format, "paragraph");
    assert_eq!(edit.position, 2);
    assert!(edit.content.find("\"first\"").unwrap_or(0) > 0);
    assert!(edit.content.find("\"second\"").unwrap_or(0) > 0);
    assert_eq!(edit.length, 0);
    assert_eq!(edit.remove_length, 0);
    deliver(&mut author, &mut peer, 1);
    assert_eq!(peer.html(), author.html());
    assert_eq!(peer.html(), "<p>AB</p><p>CD</p>");
    assert_eq!(peer.text(), "ABCD");
    assert_eq!(tag_count(&peer.html(), "p"), 2);
}

#[test]
fn shift_enter_emits_line_break_and_peer_matches_author() {
    let mut author = DocHarness::new("<p>ABCD</p>");
    let mut peer = DocHarness::new("<p>ABCD</p>");
    author.press("Shift+Enter", "<p>AB<br>CD</p>", 2);
    assert_eq!(author.edits.len(), 1, "Shift+Enter emits one event");
    let edit = author.edits[0].clone();
    assert_eq!(edit.format, "lineBreak");
    assert_eq!(edit.position, 2);
    assert_eq!(edit.length, 0);
    assert_eq!(edit.remove_length, 0);
    assert!(edit.content.contains("\"block\""));
    deliver(&mut author, &mut peer, 1);
    assert_eq!(peer.html(), author.html());
    assert_eq!(peer.html(), "<p>AB<br>CD</p>");
    assert_eq!(peer.text(), "ABCD");
    assert_eq!(tag_count(&peer.html(), "br"), 1);
    assert_eq!(tag_count(&peer.html(), "p"), 1);
}

#[test]
fn replaying_paragraph_and_line_break_events_is_idempotent() {
    let mut author = DocHarness::new("<p>ABCD</p>");
    let mut peer = DocHarness::new("<p>ABCD</p>");
    author.press("Enter", "<p>AB</p><p>CD</p>", 2);
    deliver(&mut author, &mut peer, 2);
    assert_eq!(peer.html(), "<p>AB</p><p>CD</p>");
    assert_eq!(peer.text(), "ABCD");
    assert_eq!(tag_count(&peer.html(), "p"), 2);

    let mut soft_author = DocHarness::new("<p>ABCD</p>");
    let mut soft_peer = DocHarness::new("<p>ABCD</p>");
    soft_author.press("Shift+Enter", "<p>AB<br>CD</p>", 2);
    deliver(&mut soft_author, &mut soft_peer, 2);
    assert_eq!(soft_peer.html(), "<p>AB<br>CD</p>");
    assert_eq!(soft_peer.text(), "ABCD");
    assert_eq!(tag_count(&soft_peer.html(), "br"), 1);
}

#[test]
fn inline_marks_lists_and_attributes_survive_structural_splits() {
    let mark_html = "<p><strong>ABCD</strong></p>";
    let mut author = DocHarness::new(mark_html);
    let mut peer = DocHarness::new(mark_html);
    author.press("Enter", "<p><strong>AB</strong></p><p><strong>CD</strong></p>", 2);
    assert_eq!(author.edits[0].format, "paragraph");
    deliver(&mut author, &mut peer, 2);
    assert_eq!(peer.html(), "<p><strong>AB</strong></p><p><strong>CD</strong></p>");
    assert_eq!(peer.html(), author.html());
    assert_eq!(tag_count(&peer.html(), "strong"), 2);
    assert_eq!(peer.text(), "ABCD");

    let mut soft_author = DocHarness::new(mark_html);
    let mut soft_peer = DocHarness::new(mark_html);
    soft_author.press("Shift+Enter", "<p><strong>AB<br>CD</strong></p>", 2);
    deliver(&mut soft_author, &mut soft_peer, 2);
    assert_eq!(soft_peer.html(), "<p><strong>AB<br>CD</strong></p>");
    assert_eq!(soft_peer.html(), soft_author.html());
    assert_eq!(tag_count(&soft_peer.html(), "strong"), 1);
    assert_eq!(tag_count(&soft_peer.html(), "br"), 1);

    let list_html = "<ul><li>ABCD</li></ul>";
    let mut list_author = DocHarness::new(list_html);
    let mut list_peer = DocHarness::new(list_html);
    list_author.press("Enter", "<ul><li>AB</li><li>CD</li></ul>", 2);
    deliver(&mut list_author, &mut list_peer, 2);
    assert_eq!(list_peer.html(), "<ul><li>AB</li><li>CD</li></ul>");
    assert_eq!(list_peer.html(), list_author.html());
    assert_eq!(tag_count(&list_peer.html(), "ul"), 1);
    assert_eq!(tag_count(&list_peer.html(), "li"), 2);

    let attr_html = "<p class=\"lead\">ABCD</p><p>EF</p>";
    let attr_after = "<p class=\"lead\">AB</p><p class=\"lead\">CD</p><p>EF</p>";
    let mut attr_author = DocHarness::new(attr_html);
    let mut attr_peer = DocHarness::new(attr_html);
    attr_author.press("Enter", attr_after, 2);
    deliver(&mut attr_author, &mut attr_peer, 2);
    assert_eq!(attr_peer.html(), attr_after);
    assert_eq!(attr_peer.html(), attr_author.html());
    assert_eq!(tag_count(&attr_peer.html(), "p"), 3);
}

#[test]
fn typing_stays_a_text_delta_and_disconnected_collaborator_gets_no_event() {
    let mut author = DocHarness::new("<p>ABCD</p>");
    let edit = author
        .type_text("<p>ABxCD</p>", "x", 2)
        .unwrap_or_else(|| { assert!(false, "typing emits one event"); unreachable!() });
    assert_eq!(author.edits.len(), 1);
    assert_eq!(edit.content, "x");
    assert_eq!(edit.length, 1);
    assert_eq!(edit.remove_length, 0);
    assert!(edit.format.is_empty());

    let mut disconnected = DocHarness::new("<p>ABCD</p>");
    disconnected.connected = false;
    disconnected.press("Enter", "<p>AB</p><p>CD</p>", 2);
    assert_eq!(disconnected.edits.len(), 0);
    assert_eq!(disconnected.html(), "<p>AB</p><p>CD</p>");
}

#[test]
fn recorded_events_replay_independently_onto_a_fresh_peer() {
    let mut author = DocHarness::new("<p>ABCD</p>");
    author.press("Enter", "<p>AB</p><p>CD</p>", 2);
    let paragraph = author.edits.remove(0);
    assert_eq!(replay("<p>ABCD</p>", &paragraph), "<p>AB</p><p>CD</p>");

    let mut soft = DocHarness::new("<p>ABCD</p>");
    soft.press("Shift+Enter", "<p>AB<br>CD</p>", 2);
    let line_break = soft.edits.remove(0);
    assert_eq!(replay("<p>ABCD</p>", &line_break), "<p>AB<br>CD</p>");
}
