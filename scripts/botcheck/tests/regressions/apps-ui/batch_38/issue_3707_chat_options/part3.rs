use super::*;

#[test]
fn popup_starts_closed_and_trigger_advertises_it() {
    let f = Fixture::new();
    assert!(f.doc.nodes[f.panel].hidden, "panel starts hidden");
    assert_eq!(f.doc.attr(f.btn, "aria-expanded"), Some("false"));
    assert_eq!(f.doc.attr(f.btn, "aria-controls"), Some("chatControlsPanel"));
    let Some(label) = f.doc.query(f.btn, ".chat-controls-label") else {
        assert!(false, "label");
        return;
    };
    assert_eq!(f.doc.text_content(label), "Options", "trigger is labelled");
    let Some(summary) = f.doc.query(f.btn, ".chat-controls-summary") else {
        assert!(false, "summary");
        return;
    };
    assert!(f.doc.text_content(summary).contains("Web"), "capability summary is visible");
    assert_eq!(f.doc.attr(f.panel, "role"), Some("dialog"));
    assert_eq!(f.doc.attr(f.panel, "aria-labelledby"), Some("chatControlsTitle"));
}

#[test]
fn keyboard_open_focuses_current_option_and_registers_overlay() {
    let mut f = Fixture::new();
    f.open_keyboard();
    assert!(!f.doc.nodes[f.panel].hidden, "panel opens");
    assert_eq!(f.doc.attr(f.btn, "aria-expanded"), Some("true"));
    assert_eq!(f.keyboard_overlays.last().copied(), Some(f.panel), "GBKeyboard owns open surface");
    let Some(active) = f.doc.active_element else {
        assert!(false, "focus moved into popup");
        return;
    };
    assert!(f.doc.contains(f.panel, active), "focus is inside popup");
    assert_eq!(f.doc.id(active), "cc-web", "current option receives focus");
}

#[test]
fn escape_from_trigger_closes_and_returns_focus() {
    let mut f = Fixture::new();
    f.open_keyboard();
    f.doc.focus(f.btn);
    assert!(f.key_escape(f.btn), "Escape is handled");
    assert!(f.doc.nodes[f.panel].hidden, "panel closes");
    assert_eq!(f.doc.attr(f.btn, "aria-expanded"), Some("false"));
    assert_eq!(f.doc.active_element, Some(f.btn), "focus returns to trigger");
    assert!(f.keyboard_overlays.is_empty(), "overlay registration is released");
}

#[test]
fn escape_from_descendant_closes_the_same_panel() {
    let mut f = Fixture::new();
    f.open_keyboard();
    let Some(media) = f.doc.query(f.panel, "#cc-media") else {
        assert!(false, "media select");
        return;
    };
    f.doc.focus(media);
    assert!(f.key_escape(media));
    assert!(f.doc.nodes[f.panel].hidden, "panel closes from descendant");
    assert_eq!(f.doc.active_element, Some(f.btn));
}

#[test]
fn escape_leaves_popup_when_nested_surface_owns_focus() {
    let mut f = Fixture::new();
    f.open_keyboard();
    let nested = f.doc.create_element("div");
    f.doc.set_id(nested, "gbParityUsageDrawer");
    let close = f.doc.create_element("button");
    f.doc.append_child(nested, close);
    let body = f.doc.body;
    f.doc.append_child(body, nested);
    f.doc.focus(close);
    assert!(!f.key_escape(close));
    assert!(!f.doc.nodes[f.panel].hidden, "lower popup stays open");
    assert_eq!(f.keyboard_overlays.last().copied(), Some(f.panel));
}

#[test]
fn outside_dismissal_keeps_draft_and_does_not_force_focus_back() {
    let mut f = Fixture::new();
    f.open_keyboard();
    f.doc.nodes[f.textarea].value = "keep this draft".to_string();
    let outside = f.doc.create_element("div");
    let body = f.doc.body;
    f.doc.append_child(body, outside);
    f.doc.focus(outside);
    f.document_click(outside);
    assert!(f.doc.nodes[f.panel].hidden, "outside click closes popup");
    assert_eq!(f.doc.nodes[f.textarea].value, "keep this draft");
    assert_eq!(f.doc.active_element, Some(outside), "outside dismissal does not steal focus");
}

#[test]
fn one_control_change_writes_one_preference_and_opening_enables_nothing() {
    let mut f = Fixture::new();
    let before = f.get_state();
    f.writes = 0;
    f.open_keyboard();
    assert_eq!(f.get_state(), before, "opening keeps every capability as it was");
    assert_eq!(f.writes, 0, "opening writes nothing");
    f.change_control("cc-web", false);
    assert_eq!(f.writes, 1, "one change writes one record");
    assert!(!f.get_state().web, "the one preference changes");
}

#[test]
fn live_generation_stays_tied_to_agent_and_cannot_be_turned_on_directly() {
    let mut f = Fixture::new();
    f.set_state(Patch {
        agent: Some(false),
        app_automation: Some(false),
        ..Patch::default()
    });
    f.open_keyboard();
    let Some(app) = f.doc.query(f.panel, "#cc-app") else {
        assert!(false, "live checkbox");
        return;
    };
    assert!(f.doc.nodes[app].disabled, "Live generation disabled without Agent");
    assert!(!f.doc.nodes[app].checked, "Live generation off without Agent");
    f.change_control("cc-app", true);
    assert!(!f.get_state().app_automation, "direct change cannot enable Live generation");
    let Some(row) = f.doc.closest(app, ".chat-controls-row") else {
        assert!(false, "live row");
        return;
    };
    let Some(small) = f.doc.query(row, "small") else {
        assert!(false, "hint");
        return;
    };
    assert!(
        f.doc.text_content(small).contains("Requires Agent"),
        "dependency is explained inline"
    );
}

#[test]
fn popup_groups_model_response_settings_usage_and_tools() {
    let mut f = Fixture::new();
    f.open_keyboard();
    let Some(model) = f.doc.query(f.panel, "#ccModelDestination") else {
        assert!(false, "model section");
        return;
    };
    let Some(response) = f.doc.query(f.panel, "#ccResponseSettings") else {
        assert!(false, "response section");
        return;
    };
    let Some(usage) = f.doc.query(f.panel, "#ccUsageSettings") else {
        assert!(false, "usage section");
        return;
    };
    let Some(tools) = f.doc.query(f.panel, "#ccMoreTools") else {
        assert!(false, "tools section");
        return;
    };
    for node in [model, response, usage, tools] {
        assert!(f.doc.contains(f.panel, node), "section lives in popup");
    }
    let order: Vec<String> = f
        .doc
        .children(f.panel)
        .into_iter()
        .map(|node| f.doc.id(node).to_string())
        .collect();
    let at = |id: &str| match order.iter().position(|item| item.as_str() == id) {
        Some(index) => index,
        None => {
            assert!(false, "section order");
            usize::MAX
        }
    };
    assert!(at("ccModelDestination") < at("ccResponseSettings"));
    assert!(at("ccResponseSettings") < at("ccUsageSettings"));
    assert!(at("ccUsageSettings") < at("ccMoreTools"));
    let Some(summary) = f.doc.query(f.panel, "#cc-model-summary") else {
        assert!(false, "model summary");
        return;
    };
    assert!(
        f.doc.text_content(summary).contains("Balanced · on this computer"),
        "current model and destination visible"
    );
}

#[test]
fn change_model_closes_popup_and_focuses_existing_model_dock() {
    let mut f = Fixture::new();
    f.open_keyboard();
    let Some(change) = f.doc.query(f.panel, "#cc-model-change") else {
        assert!(false, "change button");
        return;
    };
    f.click_model_change();
    let _ = change;
    assert!(f.doc.nodes[f.panel].hidden, "popup closes");
    assert_eq!(f.doc.active_element, Some(f.model_button), "focus moves to model dock");
}

#[test]
fn handset_gets_modal_sheet_with_tab_containment() {
    let mut f = Fixture::new();
    f.inner_width = 390;
    f.open_keyboard();
    assert!(f.doc.has_class(f.panel, "is-sheet"), "panel becomes a sheet");
    assert_eq!(f.doc.attr(f.panel, "aria-modal"), Some("true"));
    let Some(scrim) = f.scrim else {
        assert!(false, "scrim exists");
        return;
    };
    assert!(!f.doc.nodes[scrim].hidden, "scrim is visible");
    let items = focusable(&f.doc, f.panel);
    let Some(last) = items.last().copied() else {
        assert!(false, "focusable items");
        return;
    };
    f.doc.focus(last);
    f.key_tab(last, false);
    assert_eq!(f.doc.active_element, Some(items[0]), "Tab wraps inside the sheet");
}

#[test]
fn enter_inside_control_never_submits_composer() {
    let mut f = Fixture::new();
    f.open_keyboard();
    let Some(web) = f.doc.query(f.panel, "#cc-web") else {
        assert!(false, "web checkbox");
        return;
    };
    assert!(f.panel_key_enter(web), "Enter is consumed inside the control");
}

#[test]
fn targets_44px_and_sheet_styling_are_shipped_in_css() {
    let css = suite("chat/chat-response-options.css");
    require_match(&css, r"\.chat-controls-row\s*\{[^}]*min-height:\s*44px", "option rows keep 44px");
    require_match(&css, r"\.chat-controls-row select\s*\{[^}]*min-height:\s*44px", "media selector is 44px");
    require_match(&css, r"\.chat-controls-model-change\s*\{[^}]*min-height:\s*44px", "Change model is 44px");
    require_match(&css, r"\.chat-controls-panel\.is-sheet\s*\{[^}]*position:\s*fixed", "handset sheet is fixed");
    require_match(&css, r"\.chat-controls-scrim\s*\{[^}]*z-index:\s*var\(--z-modal-backdrop\)", "scrim sits below sheet");
}

#[test]
fn controller_uses_overlay_owner_and_avoids_inline_display_fighting_hidden() {
    let source = suite("chat/modules/46_chat_controls.js");
    assert!(
        crate::apps_ui::batch_38::folder_root::support::matches(&source, r"GBKeyboard")
            && crate::apps_ui::batch_38::folder_root::support::matches(&source, r"registerOverlay")
            && crate::apps_ui::batch_38::folder_root::support::matches(&source, r"unregisterOverlay"),
        "existing overlay owner is used"
    );
    require_absent(&source, r"panel\.style\.display\s*=\s*open", "visibility is hidden attribute");
    require_match(&source, r"aria-expanded", "aria-expanded kept in sync");
    let core = suite("chat/modules/46_chat_controls_core.js");
    require_text(&core, "GBChatControls", "core state export");
    require_text(&core, "MEDIA_TYPES", "media types export");
}

#[test]
fn usage_meta_stays_direct_panel_child_so_both_observers_settle() {
    let mut f = Fixture::new();
    let meta = f.doc.create_element("div");
    f.doc.set_id(meta, "gbParityComposerMeta");
    let form = f.form;
    f.doc.append_child(form, meta);
    f.open_keyboard();
    let Some(usage) = f.doc.query(f.panel, "#ccUsageSettings") else {
        assert!(false, "usage");
        return;
    };
    let Some(tools) = f.doc.query(f.panel, "#ccMoreTools") else {
        assert!(false, "tools");
        return;
    };
    assert_eq!(f.doc.parent(meta), Some(f.panel), "meta not nested in a section");
    assert_eq!(f.doc.next_element_sibling(usage), Some(meta), "meta follows Usage heading");
    assert_eq!(f.doc.next_element_sibling(meta), Some(tools), "meta stays before More tools");
    f.render();
    assert_eq!(f.doc.parent(meta), Some(f.panel), "later render does not re-parent meta");
    assert_eq!(f.doc.next_element_sibling(meta), Some(tools), "later render keeps order stable");
}
