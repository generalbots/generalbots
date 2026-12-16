//! Assertions for the #3464/#3465 selection and Chat handoff port.

use super::common::{check, suite_file};
use super::t3464_selection_model::*;

#[test]
fn issue_3464_selection_contract_and_prefill() {
    let first = normalize(&SelectionInput {
        app: Some(" Calendar ".to_string()),
        id: Some(" 42 ".to_string()),
        kind: Some(" event ".to_string()),
        title: Some("  Week   planning ".to_string()),
    });
    let normalized = match first {
        Some(value) => value,
        None => panic!("calendar selection normalizes"),
    };
    check(
        normalized
            == Selection {
                app: "calendar".to_string(),
                id: "42".to_string(),
                kind: "event".to_string(),
                title: "Week planning".to_string(),
            },
        "normalize trims and joins whitespace",
    );
    let missing = normalize(&SelectionInput {
        app: Some("calendar".to_string()),
        ..SelectionInput::default()
    });
    check(missing.is_none(), "a selection needs an id or a title");
    let capped = normalize(&SelectionInput {
        app: Some("calendar".to_string()),
        id: Some("1".to_string()),
        kind: Some("event".to_string()),
        title: Some("x".repeat(500)),
    });
    check(
        capped.map(|value| value.title.chars().count()) == Some(200),
        "titles are capped at 200 characters",
    );

    let mut shell = Shell::new();
    let first_sel = shell
        .set(
            &SelectionInput {
                app: Some("calendar".to_string()),
                id: Some("42".to_string()),
                kind: Some("event".to_string()),
                title: Some("Week planning".to_string()),
            },
            true,
        )
        .unwrap_or_else(|| panic!("selection set"));
    check(first_sel.title == "Week planning", "set returns the normalized selection");
    check(shell.snapshot() == Some(first_sel.clone()), "snapshot exposes the wire contract");
    check(shell.snapshot().map(|sel| sel.id) == Some("42".to_string()), "active selection readable");
    check(shell.storage_writes == 0, "no name, id or title is written to storage");
    check(shell.pill_visible, "the pill is the shell affordance");

    let handed = shell
        .handoff(&SelectionInput {
            app: Some("billing".to_string()),
            id: Some("inv-7".to_string()),
            kind: Some("invoice".to_string()),
            title: Some("Invoice 7".to_string()),
        })
        .unwrap_or_else(|| panic!("handoff returns selection"));
    check(handed.id == "inv-7", "the handoff keeps the selection");
    check(shell.opened_windows == 1, "the handoff opens Chat in a window");
    check(shell.send_message_calls == 0, "the handoff never sends a message");
    check(!shell.pill_visible, "the pill yields to Chat after the handoff");

    let line = prefill_line(&first_sel);
    check(line.contains("Week planning"), "the context line names the selection");
    let kept = replace_prefill("my draft", "", &line);
    check(kept == format!("{line}\nmy draft"), "the draft is kept below the context line");
    let retro = normalize(&SelectionInput {
        app: Some("calendar".to_string()),
        id: Some("43".to_string()),
        kind: Some("event".to_string()),
        title: Some("Retro".to_string()),
    })
    .unwrap_or_else(|| panic!("retro selection"));
    let retro_line = prefill_line(&retro);
    let replaced = replace_prefill(&kept, &line, &retro_line);
    check(
        replaced.contains("Retro") && !replaced.contains("Week planning"),
        "a new selection replaces the previous line",
    );
    check(replaced.ends_with("my draft"), "replacing the context never touches the draft");
    check(
        clear_prefill(&replaced, &retro_line) == "my draft",
        "removing the context leaves the draft",
    );
}

#[test]
fn issue_3464_shell_context_menu_offers_ask_chat() {
    let mut shell = Shell::new();
    let row = SelectionInput {
        app: Some("billing".to_string()),
        id: Some("inv-9".to_string()),
        kind: Some("invoice".to_string()),
        title: Some("Invoice 9".to_string()),
    };
    let prevented = shell.open_context_menu(&row);
    check(prevented, "the shell takes the context menu for a selectable row");
    check(shell.menu_visible, "the context menu is the shell-owned surface");
    let actions: Vec<String> = shell
        .menu_items
        .iter()
        .filter_map(|item| match item {
            MenuItem::Action { label } => Some(label.clone()),
            MenuItem::Separator => None,
        })
        .collect();
    check(
        actions.first().map(String::as_str) == Some("Ask Chat about this"),
        "the first action hands the selection to Chat",
    );
    shell.click_first_menu_item();
    check(shell.opened_windows == 1, "the menu action performs the same handoff");
    shell.clear();
    check(shell.snapshot().is_none(), "clear removes the active selection");
}

#[test]
fn issue_3465_chat_handoff_keeps_draft_and_replaces_context() {
    let mut chat = Chat::new("my draft");
    chat.selection_set(&SelectionInput {
        app: Some("calendar".to_string()),
        id: Some("42".to_string()),
        kind: Some("event".to_string()),
        title: Some("Week planning".to_string()),
    });
    check(chat.input_value.contains("Week planning"), "Chat prefills the context");
    check(chat.input_value.ends_with("my draft"), "Chat keeps the existing draft");
    check(chat.send_message_calls == 0, "Chat does not send on handoff");

    chat.fire_gb_selection(&SelectionInput {
        app: Some("calendar".to_string()),
        id: Some("43".to_string()),
        kind: Some("event".to_string()),
        title: Some("Retro".to_string()),
    });
    check(chat.input_value.contains("Retro"), "a new selection reaches the composer");
    check(!chat.input_value.contains("Week planning"), "the previous context line is replaced");
    check(chat.input_value.ends_with("my draft"), "the draft survives a second handoff");
    check(chat.app_mounted, "the chat app stays mounted");

    chat.fire_message_sent();
    check(chat.active.is_none(), "sending consumes the selection");
    check(chat.input_value == "my draft", "the sent context does not leak into the next draft");

    chat.selection_set(&SelectionInput {
        app: Some("calendar".to_string()),
        id: Some("44".to_string()),
        kind: Some("event".to_string()),
        title: Some("Review".to_string()),
    });
    let chip = match &chat.chip {
        Some(value) => value,
        None => panic!("Chat shows its context chip"),
    };
    check(chip.id == "chatSelectionContext" && !chip.hidden, "Chat shows its context chip");
    check(chip.remove_class == "chat-selection-remove", "chip has a remove control");
    chat.click_remove_chip();
    check(chat.input_value == "my draft", "removing the chip keeps the draft");
    check(chat.active.is_none(), "removing the chip clears the selection");
}

#[test]
fn issue_3464_3465_selection_sources_keep_contracts() {
    let selection = suite_file("js/selection-context.js");
    for needle in [
        "var EVENT = \"gb:selection\";",
        "var PILL_ID = \"gb-selection-pill\";",
        "var LIMITS = { app: 48, id: 200, type: 48, title: 200 };",
        "function normalize(raw)",
        "function prefillLine(selection)",
        "function replacePrefill(draft, previousLine, nextLine)",
        "function clearPrefill(draft, line)",
        "function handoff(raw)",
        "manager.openDeepLink(\"chat\", {});",
        "window.GBSelection = {",
    ] {
        check(selection.contains(needle), &format!("selection-context.js lost contract: {needle}"));
    }
    check(
        !selection.contains("sendMessage("),
        "selection-context.js never sends a chat message",
    );
    let menu = suite_file("js/simple-context-menu.js");
    for needle in [
        "function candidate(target)",
        "function askChat(selection)",
        "window.GBSelection.handoff(selection)",
        "T(\"ctxmenu-ask-chat\", \"Ask Chat about this\")",
        "menu.className = \"desktop-context-menu simple-context-menu\";",
    ] {
        check(menu.contains(needle), &format!("simple-context-menu.js lost contract: {needle}"));
    }
    let chat = suite_file("chat/chat-selection-context.js");
    for needle in [
        "document.addEventListener(\"gb:selection\"",
        "window.addEventListener(\"gb-chat-message-sent\"",
        "id = \"chatSelectionContext\"",
        "className = \"chat-selection-remove\"",
        "function apply(raw, opts)",
        "window.GBChatSelection = {",
    ] {
        check(chat.contains(needle), &format!("chat-selection-context.js lost contract: {needle}"));
    }
}
