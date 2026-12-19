use super::stream_model::{descendants, text_content, StreamView};
use super::support::{read, require_text};
use std::rc::Rc;

#[test]
fn streaming_reconciler_sources_keep_block_identity_contracts() {
    let reconcile = read("botui/ui/suite/chat/messages/70a_stream_reconcile.js");
    let stream = read("botui/ui/suite/chat/messages/70_stream.js");
    require_text(&reconcile, "function reconcileStreamingContent(container, prefixHtml, bodyHtml)", "reconciler exists");
    require_text(&reconcile, "function gbStreamSelectionSnapshot(container)", "selection snapshot");
    require_text(&reconcile, "function gbStreamRestoreSelection(container, snapshot)", "selection restore");
    require_text(&reconcile, "function gbStreamReconcileNodes(container, current, desired, anchor)", "node reconciler");
    require_text(&reconcile, "function gbStreamIsActionChrome(node)", "action chrome preserved");
    require_text(&reconcile, "function gbStreamPrefixLength(container, desiredPrefix)", "prefix reconciliation");
    require_text(&reconcile, r"/^(UL|OL|BLOCKQUOTE|TABLE|THEAD|TBODY|TR|DL)$/.test(current.nodeName)", "recursive container tags");
    require_text(&reconcile, "container.__gbStreamPrefixCount = desiredPrefix.length;", "prefix count stored");
    require_text(&stream, "function updateStreaming(content)", "updateStreaming exists");
    require_text(&stream, "reconcileStreamingContent(msgContent, thinkingHtml + toolExecHeader, parsed);", "streaming uses reconciler");
    require_text(&stream, "renderThinkingSection(ChatState.currentReasoning)", "thinking prefix rendered");
}

#[test]
fn completed_paragraph_keeps_identity_and_selection_across_appended_chunks() {
    let mut view = StreamView::new();
    view.update("Alpha beta.\n\nNext", "");
    let first = match view.paragraphs().first() {
        Some(node) => node.clone(),
        None => { assert!(false, "first paragraph not rendered"); unreachable!() },
    };
    view.select(first.clone());
    assert_eq!(view.selected(), "Alpha beta.", "selection starts on completed paragraph");
    view.update("Alpha beta.\n\nNext sentence.", "");
    assert!(view.is_connected(&first), "completed paragraph stays mounted");
    let paragraphs = view.paragraphs();
    assert!(Rc::ptr_eq(&paragraphs[0], &first), "completed paragraph is the same node");
    assert_eq!(view.selected(), "Alpha beta.", "selection still reads completed paragraph");
    assert_eq!(paragraphs.len(), 2, "exactly two paragraphs, no duplicate");
    assert_eq!(text_content(&paragraphs[1]), "Next sentence.", "tail reconciled to new text");
}

#[test]
fn selection_survives_later_paragraphs_and_lists() {
    let mut view = StreamView::new();
    view.update("Alpha beta.\n\nNext sentence.", "");
    let paragraphs = view.paragraphs();
    let first = paragraphs[0].clone();
    let second = paragraphs[1].clone();
    view.select(first.clone());
    view.update("Alpha beta.\n\nNext sentence.\n\n- one\n- two", "");
    assert!(view.is_connected(&first) && view.is_connected(&second), "both completed paragraphs stay mounted");
    let updated = view.paragraphs();
    assert!(Rc::ptr_eq(&updated[0], &first) && Rc::ptr_eq(&updated[1], &second), "paragraph identities preserved");
    assert_eq!(view.selected(), "Alpha beta.", "selection survives appended list");
    let list = match view.query_tag("UL") {
        Some(node) => node,
        None => { assert!(false, "list missing"); unreachable!() },
    };
    assert_eq!(descendants(&list, "LI").len(), 2, "list appended once");

    view.select(second.clone());
    view.update("Alpha beta.\n\nNext sentence.\n\n- one\n- two\n\nDone.", "");
    assert!(view.is_connected(&second), "second paragraph stays mounted");
    let final_paragraphs = view.paragraphs();
    assert!(Rc::ptr_eq(&final_paragraphs[1], &second), "second paragraph identity preserved");
    assert_eq!(view.selected(), "Next sentence.", "selection follows completed second paragraph");
}

#[test]
fn completed_list_item_keeps_identity_and_selection_while_list_grows() {
    let mut view = StreamView::new();
    view.update("Alpha beta.\n\n- one", "");
    let first_item = match view.query_tag("LI") {
        Some(node) => node,
        None => { assert!(false, "first list item not rendered"); unreachable!() },
    };
    let list = match view.query_tag("UL") {
        Some(node) => node,
        None => { assert!(false, "list missing"); unreachable!() },
    };
    view.select(first_item.clone());
    view.update("Alpha beta.\n\n- one\n- two", "");
    let updated_list = match view.query_tag("UL") {
        Some(node) => node,
        None => { assert!(false, "list missing after update"); unreachable!() },
    };
    assert!(Rc::ptr_eq(&updated_list, &list), "list element stays mounted");
    let updated_item = match view.query_tag("LI") {
        Some(node) => node,
        None => { assert!(false, "first item missing after update"); unreachable!() },
    };
    assert!(Rc::ptr_eq(&updated_item, &first_item), "completed item keeps its node");
    assert_eq!(text_content(&first_item), "one", "completed item text unchanged");
    assert_eq!(descendants(&updated_list, "LI").len(), 2, "second item appended once");
    assert_eq!(view.selected(), "one", "selection stays on completed item");
}

#[test]
fn completed_code_block_is_not_rerendered_when_paragraph_appended() {
    let mut view = StreamView::new();
    view.update("Alpha beta.\n\n```js\nconst x = 1;\n```", "");
    let first = match view.paragraphs().first() {
        Some(node) => node.clone(),
        None => { assert!(false, "paragraph missing"); unreachable!() },
    };
    let pre = match view.query_tag("PRE") {
        Some(node) => node,
        None => { assert!(false, "code block not rendered"); unreachable!() },
    };
    view.select(first.clone());
    view.update("Alpha beta.\n\n```js\nconst x = 1;\n```\n\nAfter code.", "");
    let updated_pre = match view.query_tag("PRE") {
        Some(node) => node,
        None => { assert!(false, "code block missing after update"); unreachable!() },
    };
    assert!(Rc::ptr_eq(&updated_pre, &pre), "code block identity preserved");
    assert!(view.is_connected(&pre), "code block stays mounted");
    assert_eq!(view.selected(), "Alpha beta.", "selection survives append");
}

#[test]
fn growing_reasoning_replaces_only_the_thinking_prefix() {
    let mut view = StreamView::new();
    view.update("Alpha beta.\n\nNext sentence.", "");
    let first = match view.paragraphs().first() {
        Some(node) => node.clone(),
        None => { assert!(false, "paragraph missing"); unreachable!() },
    };
    view.select(first.clone());
    view.update("Alpha beta.\n\nNext sentence.", "step");
    assert!(view.query_class("thinking-section").is_some(), "thinking prefix rendered");
    let after_prefix = view.paragraphs();
    assert!(view.is_connected(&first) && Rc::ptr_eq(&after_prefix[0], &first), "paragraph survives reasoning growth");
    assert_eq!(view.selected(), "Alpha beta.", "selection survives reasoning growth");
    view.update("Alpha beta.\n\nNext sentence.", "step further");
    assert!(view.is_connected(&first) && view.selected() == "Alpha beta.", "selection survives next reasoning chunk");
    view.update("Alpha beta.\n\nNext sentence.", "");
    assert!(view.query_class("thinking-section").is_none(), "thinking prefix removed");
    let final_paragraphs = view.paragraphs();
    assert!(view.is_connected(&first) && Rc::ptr_eq(&final_paragraphs[0], &first), "paragraph survives removing prefix");
    assert_eq!(view.selected(), "Alpha beta.", "selection survives removing prefix");
}

#[test]
fn identical_flush_does_not_touch_the_bubble() {
    let mut view = StreamView::new();
    view.update("Alpha beta.\n\nNext sentence.", "");
    let paragraphs = view.paragraphs();
    let first = paragraphs[0].clone();
    let second = paragraphs[1].clone();
    view.select(first.clone());
    view.update("Alpha beta.\n\nNext sentence.", "");
    let updated = view.paragraphs();
    assert!(Rc::ptr_eq(&updated[0], &first) && Rc::ptr_eq(&updated[1], &second), "same nodes after identical chunk");
    assert_eq!(view.selected(), "Alpha beta.", "selection untouched by identical chunk");
    assert_eq!(updated.len(), 2, "no duplicated blocks");
}
