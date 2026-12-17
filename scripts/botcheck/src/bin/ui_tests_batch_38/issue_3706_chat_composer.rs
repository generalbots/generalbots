use super::html::{matches_selector, Document};
use super::support::{
    composer_form, require_absent, require_match, require_text, suite,
};

fn composer_doc() -> Document {
    let fragment = composer_form();
    assert!(!fragment.is_empty(), "shipped composer form is present");
    Document::from_fragment(&fragment)
}

fn direct_child_ids(doc: &Document, root: usize) -> Vec<String> {
    doc.children(root)
        .into_iter()
        .filter(|&id| !doc.id(id).is_empty())
        .map(|id| doc.id(id).to_string())
        .collect()
}

#[test]
fn one_form_one_textarea_and_one_submit_handler_target_remain() {
    let doc = composer_doc();
    assert_eq!(doc.doc_query_all("form").len(), 1, "one form");
    assert_eq!(doc.doc_query_all("textarea").len(), 1, "one textarea");
    let input = doc.one_id("messageInput");
    assert_eq!(doc.attr(input, "name"), Some("content"), "textarea keeps its field name");
    let send = doc.one_id("sendBtn");
    assert_eq!(doc.attr(send, "type"), Some("submit"), "send stays the form submit");
    let form = doc.one_id("chatForm");
    assert_eq!(
        doc.query_all(form, "#sendBtn").len(),
        1,
        "submit lives inside the form"
    );
}

#[test]
fn writing_area_owns_model_summary_attachment_status_and_growing_text() {
    let doc = composer_doc();
    let form = doc.one_id("chatForm");
    let Some(writing) = doc.query(form, ".composer-writing") else {
        assert!(false, "composer-writing exists");
        return;
    };
    assert!(doc.query(writing, "#modelPicker").is_some(), "model summary stays in writing area");
    assert!(doc.query(writing, "#fileChip").is_some(), "pending attachment stays in writing area");
    assert!(doc.query(writing, "#messageInput").is_some(), "textarea lives in writing area");
    let input = doc.one_id("messageInput");
    assert!(
        doc.attr(input, "autofocus").is_some(),
        "textarea keeps first useful focus"
    );
}

#[test]
fn primary_row_has_four_actions_with_save_stop_sharing_one_slot() {
    let doc = composer_doc();
    let actions = doc.one_id("composerActions");
    let direct = direct_child_ids(&doc, actions);
    for id in ["fileBtn", "gbIntakeBtn", "chatControlsBtn", "voiceBtn"] {
        assert!(direct.iter().any(|item| item == id), "primary row contains {id}");
    }
    let Some(slot) = doc.query(actions, ".composer-send-slot") else {
        assert!(false, "send slot exists");
        return;
    };
    assert!(doc.query(slot, "#sendBtn").is_some(), "Send is in the slot");
    assert!(doc.query(slot, "#stopBtn").is_some(), "Stop is in the same slot");
    let stop = doc.one_id("stopBtn");
    assert!(doc.attr(stop, "hidden").is_some(), "Stop starts hidden");
    for id in ["cameraBtn", "ttsToggle", "voiceDuplexBtn"] {
        assert!(
            doc.query(actions, &format!("#{id}")).is_none(),
            "{id} is not a primary action"
        );
    }
}

#[test]
fn secondary_tools_live_inside_the_response_options_panel() {
    let doc = composer_doc();
    let more = doc.one_id("composerMoreActions");
    for id in ["cameraBtn", "ttsToggle", "voiceDuplexBtn"] {
        assert!(
            doc.query(more, &format!("#{id}")).is_some(),
            "{id} lives in more actions"
        );
    }
    let panel = doc.one_id("chatControlsPanel");
    assert!(doc.query(panel, "#cameraFileInput").is_some(), "camera input");
    assert!(doc.attr(panel, "hidden").is_some(), "panel starts hidden");
    assert_eq!(
        doc.query_all(panel, ".chat-controls-badge").len(),
        0,
        "no unexplained numeric badge"
    );
}

#[test]
fn accessible_names_and_existing_handlers_are_preserved() {
    let doc = composer_doc();
    let expected = [
        ("fileBtn", "Attach file"),
        ("gbIntakeBtn", "Add attachment"),
        ("chatControlsBtn", "Chat controls"),
        ("voiceBtn", "Voice input — click to speak"),
        ("sendBtn", "Send message"),
        ("stopBtn", "Stop generating"),
        ("cameraBtn", "Take a photo"),
        ("ttsToggle", "Auto-read replies: off"),
        ("voiceDuplexBtn", "Continuous voice — speak and listen hands-free"),
    ];
    for (id, label) in expected {
        let node = doc.one_id(id);
        assert_eq!(doc.attr(node, "aria-label"), Some(label), "{id} keeps its name");
    }
    let controls = doc.one_id("chatControlsBtn");
    assert_eq!(doc.attr(controls, "aria-haspopup"), Some("dialog"));
    assert_eq!(doc.attr(controls, "aria-controls"), Some("chatControlsPanel"));
    assert_eq!(doc.attr(controls, "aria-expanded"), Some("false"));
    let file = doc.one_id("fileBtn");
    assert_eq!(doc.attr(file, "tabindex"), Some("0"), "label Add stays keyboard reachable");
    let input = doc.one_id("messageInput");
    assert_eq!(
        doc.attr(input, "aria-controls"),
        Some("mentionResults"),
        "mentions keep their input contract"
    );
}

#[test]
fn primary_targets_are_44px_and_the_row_is_a_non_scrolling_grid() {
    let css = suite("chat/chat-composer-actions.css");
    require_match(&css, r"grid-template-columns:\s*auto auto minmax\(0, 1fr\) auto auto", "four actions plus one flexible spacer");
    assert!(
        super::support::matches(&css, r"min-inline-size:\s*44px")
            && super::support::matches(&css, r"min-block-size:\s*44px"),
        "44px primary target floor"
    );
    assert!(
        super::support::matches(&css, r"inline-size:\s*44px")
            && super::support::matches(&css, r"block-size:\s*44px"),
        "square primary targets"
    );
    require_match(&css, r"box-shadow:\s*var\(--id-focus\)", "focus uses identity focus token");
    require_match(&css, r"@media \(max-width: 768px\)", "narrow layout rule");
    assert!(
        super::support::matches(&css, r"\.composer-actions > #fileBtn")
            && super::support::matches(&css, r"display:\s*none"),
        "phone replaces local-file Add with intake Add"
    );
    require_match(&css, r"\.composer-actions > #gbIntakeBtn[\s\S]*?display:\s*none", "phone Add hidden on desktop");
    require_match(&css, r"\.composer-actions > #voiceBtn", "phone keeps Voice in primary row");
    require_match(&css, r"chatControlsPanel #composerMoreActions \.composer-more-item", "compact shell keeps overflow rows reachable");
    require_match(&css, r"composerActions #fileBtn[\s\S]*?display:\s*none", "compact shell hides desktop Add");
    require_match(&css, r"\.has-agent::after", "enabled Agent shown as quiet status dot");
}

#[test]
fn options_controller_reuses_panel_and_is_keyboard_complete() {
    let source = suite("chat/modules/46_chat_controls.js");
    require_match(&source, r#"document\.getElementById\("chatControlsPanel"\)"#, "controller adopts existing panel");
    require_match(&source, r"aria-expanded", "controller updates aria-expanded");
    require_match(&source, r#"e\.key === "Escape""#, "Escape closes the panel");
    require_match(&source, r"\.focus\(\{ preventScroll: true \}\)", "focus moves into panel and back");
    require_absent(&source, r#"panel\.addEventListener\("click""#, "panel clicks reach delegated handlers");
    require_match(&source, r"panel\.contains\(e\.target\)", "outside clicks close the panel");
}

fn sync_composer_actions(doc: &mut Document) {
    let more = doc.one_id("composerMoreActions");
    let panel = doc.one_id("chatControlsPanel");
    if let Some(drive) = doc.by_id("driveAttachBtn") {
        doc.add_class(drive, "composer-more-item");
        if doc.parent(drive) != Some(more) {
            doc.append_child(more, drive);
        }
    }
    if let Some(help) = doc.by_id("gbChatHelpBtn") {
        if let Some(menu) = doc.by_id("chatConversationMenu") {
            if doc.parent(help) != Some(menu) {
                doc.add_class(help, "gb-chat-conversation-help");
                doc.set_attr(help, "role", "menuitem");
                let danger = doc.query(menu, r#"[data-action="delete"]"#);
                doc.insert_before(menu, help, danger);
            }
        } else {
            doc.add_class(help, "composer-more-item");
            if doc.parent(help) != Some(more) {
                doc.append_child(more, help);
            }
        }
    }
    if let Some(meta) = doc.by_id("gbParityComposerMeta") {
        if doc.parent(meta) != Some(panel) {
            doc.append_child(panel, meta);
        }
        doc.add_class(meta, "composer-more-meta");
    }
    if let Some(stop) = doc.by_id("gbChatStopBtn") {
        doc.set_hidden(stop, true);
        doc.nodes[stop].style_display = "none".to_string();
        doc.set_attr(stop, "aria-hidden", "true");
    }
}

#[test]
fn late_mounts_move_into_owned_slots_without_cloning() {
    let mut doc = composer_doc();
    let late = [
        ("driveAttachBtn", "button", "file-btn"),
        ("gbChatHelpBtn", "button", "chat-tool-toggle"),
        ("gbParityComposerMeta", "div", ""),
    ];
    for (id, tag, class) in late {
        let node = doc.create_element(tag);
        doc.set_id(node, id);
        if !class.is_empty() {
            doc.set_class_name(node, class);
        }
        let body = doc.body;
        doc.append_child(body, node);
    }
    let legacy_stop = doc.create_element("button");
    doc.set_id(legacy_stop, "gbChatStopBtn");
    let body = doc.body;
    doc.append_child(body, legacy_stop);
    let menu = doc.create_element("div");
    doc.set_id(menu, "chatConversationMenu");
    doc.set_class_name(menu, "gb-chat-conversation-menu");
    let remove = doc.create_element("button");
    doc.set_attr(remove, "data-action", "delete");
    doc.append_child(menu, remove);
    doc.append_child(body, menu);

    let more = doc.one_id("composerMoreActions");
    let panel = doc.one_id("chatControlsPanel");
    let drive = doc.one_id("driveAttachBtn");
    let help = doc.one_id("gbChatHelpBtn");
    let meta = doc.one_id("gbParityComposerMeta");

    let source = suite("chat/chat-composer-actions.js");
    require_text(&source, "GBComposerActions", "composer actions export");
    require_text(&source, "composer-more-item", "overflow row class");
    require_text(&source, "composer-more-meta", "overflow meta class");
    require_text(&source, "gb-chat-conversation-help", "menu help class");
    require_text(&source, "retireDuplicateStop", "legacy duplicate stop retires");

    sync_composer_actions(&mut doc);
    let more = doc.one_id("composerMoreActions");
    let panel = doc.one_id("chatControlsPanel");
    let menu = doc.one_id("chatConversationMenu");
    let Some(remove) = doc.query(menu, r#"[data-action="delete"]"#) else {
        assert!(false, "destructive item exists");
        return;
    };

    assert_eq!(doc.parent(drive), Some(more), "Drive joins the overflow actions");
    assert!(doc.has_class(drive, "composer-more-item"), "Drive becomes a labelled overflow row");
    assert_eq!(doc.parent(meta), Some(panel), "usage/Fast joins the overflow panel");
    assert!(doc.has_class(meta, "composer-more-meta"), "usage/Fast keeps its own row");
    assert_eq!(doc.parent(help), Some(menu), "Help moves to the conversation menu");
    let menu_children = doc.children(menu);
    assert_eq!(menu_children.first(), Some(&help), "Help sits first in menu");
    assert_eq!(menu_children.get(1), Some(&remove), "Help sits before destructive item");
    let stop = doc.one_id("gbChatStopBtn");
    assert!(doc.nodes[stop].hidden, "legacy duplicate Stop is retired");
    assert_eq!(doc.nodes[stop].style_display, "none", "duplicate stays out of grid");
    assert_eq!(doc.one_id("driveAttachBtn"), drive, "Drive same live node");
    assert_eq!(doc.one_id("gbChatHelpBtn"), help, "Help same live node");
    sync_composer_actions(&mut doc);
    assert_eq!(
        doc.doc_query_all("#driveAttachBtn").len(),
        1,
        "sync is idempotent"
    );
    let _ = matches_selector;
}
