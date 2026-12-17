use super::support::{require_text, suite};
use super::stream_model::{Action, Focus, StreamView};

#[test]
fn reconcile_and_action_sources_preserve_streaming_chrome() {
    let reconcile = suite("chat/messages/70a_stream_reconcile.js");
    require_text(&reconcile, "function gbStreamIsActionChrome", "action chrome guard");
    require_text(
        &reconcile,
        "node.classList.contains(\"message-actions\")",
        "action bar is recognised as preserved chrome",
    );
    require_text(&reconcile, "function gbStreamIsPreserved", "preserved nodes helper");
    require_text(
        &reconcile,
        "return gbStreamIsLiveArtifact(node) || gbStreamIsActionChrome(node);",
        "live artifact and action chrome are preserved",
    );
    require_text(&reconcile, "preserved.push(current[i])", "reconciler retains preserved nodes");

    let helpers = suite("chat/messages/50_message_a_helpers.js");
    for needle in [
        "function gbChatFocusedAction",
        "function gbChatFocusAction",
        "function gbChatRestoreActionFocus",
        "gb-actions-open",
        "data-copied",
        "Message copied",
        "Copied",
    ] {
        require_text(&helpers, needle, "chat action focus/copy source contract");
    }
    let stream = suite("chat/messages/70_stream.js");
    require_text(
        &stream,
        "var actionFocus = typeof gbChatFocusedAction",
        "stream completion captures the focused action",
    );
    require_text(
        &stream,
        "gbChatRestoreActionFocus(actionFocus)",
        "stream completion restores the focused action",
    );
}

#[test]
fn streaming_chunks_keep_the_same_action_bar_and_copy_button() {
    let mut view = StreamView::new();
    let message_id = view.start_streaming("Resumo.");
    let bar = view.bar_node_id(&message_id).unwrap_or_else(|| { assert!(false, "bar id"); unreachable!() });
    let copy = view
        .button_node_id(&message_id, Action::Copy)
        .unwrap_or_else(|| { assert!(false, "Copy button exists"); unreachable!() });
    assert_eq!(view.action_count(&message_id), 6, "six actions available");
    view.focus_action(&message_id, Action::Copy);
    assert_eq!(
        view.focus,
        Focus::Action {
            message_id: message_id.clone(),
            action: Action::Copy
        },
        "Copy button starts focused"
    );

    view.update("Resumo.\n\nPrazo: 12 dias.");
    assert_eq!(view.bar_node_id(&message_id), Some(bar), "action bar node is not replaced");
    assert_eq!(
        view.button_node_id(&message_id, Action::Copy),
        Some(copy),
        "Copy button node is not replaced"
    );
    assert!(view.button(&message_id, Action::Copy).unwrap_or_else(|| { assert!(false, "copy"); unreachable!() }).connected);
    assert!(matches!(
        view.focus,
        Focus::Action { action: Action::Copy, .. }
    ));
    assert!(view.messages[0].bar_is_last, "action bar stays at the end of the bubble");
    assert_eq!(view.action_count(&message_id), 6, "actions are not duplicated");

    view.update("Resumo.\n\nPrazo: 12 dias.\n\nSegue anexo.");
    view.update("Resumo.\n\nPrazo: 12 dias.\n\nSegue anexo.\n\nFim.");
    assert_eq!(view.button_node_id(&message_id, Action::Copy), Some(copy));
    assert!(matches!(
        view.focus,
        Focus::Action { action: Action::Copy, .. }
    ));
    assert_eq!(view.action_count(&message_id), 6);
}

#[test]
fn copy_updates_the_same_button_in_place_and_announces() {
    let mut view = StreamView::new();
    let message_id = view.start_streaming("Resumo.");
    let copy = view
        .button_node_id(&message_id, Action::Copy)
        .unwrap_or_else(|| { assert!(false, "Copy button exists"); unreachable!() });
    view.focus_action(&message_id, Action::Copy);
    let full = "Resumo.\n\nPrazo: 12 dias.";
    view.update(full);

    view.click_copy(&message_id);
    assert_eq!(view.saved_text, full, "Copy writes the current streamed text");
    let button = view.button(&message_id, Action::Copy).unwrap_or_else(|| { assert!(false, "copy button"); unreachable!() });
    assert!(button.copied, "the same button shows the copied state");
    assert_eq!(button.aria_label, "Copied");
    assert_eq!(button.title, "Copied");
    assert!(matches!(
        view.focus,
        Focus::Action { action: Action::Copy, .. }
    ));
    assert_eq!(view.button_node_id(&message_id, Action::Copy), Some(copy));
    assert!(view.announcements.iter().any(|entry| entry == "Message copied"));

    view.run_timers();
    let button = view.button(&message_id, Action::Copy).unwrap_or_else(|| { assert!(false, "copy button"); unreachable!() });
    assert!(!button.copied, "copied state clears in place");
    assert_eq!(button.aria_label, "Copy");
    assert_eq!(button.title, "Copy");
    assert_eq!(view.button_node_id(&message_id, Action::Copy), Some(copy));
}

#[test]
fn completion_moves_focus_to_the_same_settled_action() {
    let mut view = StreamView::new();
    let message_id = view.start_streaming("Resumo.");
    let copy = view
        .button_node_id(&message_id, Action::Copy)
        .unwrap_or_else(|| { assert!(false, "Copy button exists"); unreachable!() });
    view.focus_action(&message_id, Action::Copy);
    view.update("Resumo.\n\nPrazo: 12 dias.");
    assert!(matches!(
        view.focus,
        Focus::Action { action: Action::Copy, .. }
    ));

    view.process_complete("", true);
    assert!(view.index_of("streaming-3859").is_none(), "streaming bubble finalized");
    assert_eq!(
        view.messages.iter().filter(|message| !message.streaming).count(),
        1,
        "one settled message"
    );
    let settled_id = view
        .messages
        .iter()
        .find(|message| !message.streaming)
        .map(|message| message.id.clone())
        .unwrap_or_else(|| { assert!(false, "settled message id"); unreachable!() });
    assert_eq!(view.action_count(&settled_id), 6);
    assert!(
        view.button_node_id(&settled_id, Action::Copy).is_some()
            && view.button_node_id(&settled_id, Action::Copy) != Some(copy),
        "focus target belongs to the settled message"
    );
    assert_eq!(
        view.focus,
        Focus::Action {
            message_id: settled_id.clone(),
            action: Action::Copy
        },
        "focus follows the Copy action, not body"
    );
    assert!(view.button(&settled_id, Action::Copy).unwrap_or_else(|| { assert!(false, "settled copy"); unreachable!() }).connected);
    assert!(view.actions_open(&settled_id), "settled action bar is revealed");
    view.blur_action(&settled_id);
    assert!(
        !view.actions_open(&settled_id),
        "action bar returns to hidden-by-default after focus leaves"
    );
}

#[test]
fn completion_preserves_edit_or_regenerate_or_outside_focus() {
    let mut edit_view = StreamView::new();
    let message_id = edit_view.start_streaming("Resumo.");
    edit_view.focus_action(&message_id, Action::Edit);
    edit_view.update("Resumo.\n\nPrazo: 12 dias.");
    edit_view.process_complete("", true);
    let edit_settled_id = {
        let settled = edit_view
            .messages
            .iter()
            .find(|message| !message.streaming)
            .unwrap_or_else(|| { assert!(false, "settled edit message"); unreachable!() });
        assert_eq!(
            settled
                .buttons
                .iter()
                .filter(|button| button.action == Action::Edit)
                .count(),
            1
        );
        settled.id.clone()
    };
    assert_eq!(
        edit_view.focus,
        Focus::Action {
            message_id: edit_settled_id,
            action: Action::Edit
        },
        "focus follows the Edit action the user chose"
    );

    let mut regenerate_view = StreamView::new();
    let message_id = regenerate_view.start_streaming("Resumo.");
    regenerate_view.focus_action(&message_id, Action::Regenerate);
    regenerate_view.update("Resumo.\n\nPrazo: 12 dias.");
    regenerate_view.process_complete("", true);
    let regenerate_settled_id = {
        let settled = regenerate_view
            .messages
            .iter()
            .find(|message| !message.streaming)
            .unwrap_or_else(|| { assert!(false, "settled regenerate message"); unreachable!() });
        assert_eq!(
            settled
                .buttons
                .iter()
                .filter(|button| button.action == Action::Regenerate)
                .count(),
            1
        );
        settled.id.clone()
    };
    assert_eq!(
        regenerate_view.focus,
        Focus::Action {
            message_id: regenerate_settled_id,
            action: Action::Regenerate
        },
        "focus follows Regenerate"
    );

    let mut outside = StreamView::new();
    let message_id = outside.start_streaming("Resumo.");
    outside.focus = Focus::Composer;
    outside.update("Resumo.\n\nPrazo: 12 dias.");
    outside.process_complete("", true);
    assert_eq!(outside.focus, Focus::Composer, "composer keeps focus");
    assert!(outside.index_of(&message_id).is_none());
}
