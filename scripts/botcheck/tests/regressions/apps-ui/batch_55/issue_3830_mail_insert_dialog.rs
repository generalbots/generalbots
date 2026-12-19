use crate::apps_ui::batch_55::folder_root::insert_world::World;
use crate::apps_ui::batch_55::folder_root::support::{regex, require_absent, require_before, require_match, require_text, suite};

const MODULES: [&str; 2] = [
    "mail/modules/02e_insert_dialog.js",
    "mail/modules/02f_insert_dialog_form.js",
];

#[test]
fn form_lives_inside_composer_paints_above_it_and_receives_focus() {
    let mut world = World::make(390.0, 844.0, "link");
    assert!(world.open("link"), "opening the link form succeeds");
    let layer = world.layer_id().unwrap_or_else(|| { assert!(false, "dialog layer is rendered"); unreachable!() });
    let form = world
        .by_class(layer, "mail-insert-card")
        .unwrap_or_else(|| { assert!(false, "form card"); unreachable!() });
    assert_eq!(world.nodes[layer].parent, Some(world.modal));
    assert_ne!(world.nodes[layer].parent, Some(world.body));
    assert_eq!(world.nodes[world.modal].children.last().copied(), Some(layer));
    assert!(world.contains(world.modal, layer));
    assert_eq!(world.layer_count(), 1);

    let title = world.get_id("mail-insert-title").unwrap_or_else(|| { assert!(false, "title"); unreachable!() });
    assert!(
        world.nodes[title].text.to_ascii_lowercase().contains("insert link"),
        "the link action has a descriptive title"
    );
    let url = world.get_id("mail-insert-url").unwrap_or_else(|| { assert!(false, "address field"); unreachable!() });
    assert_eq!(world.get_attr(url, "aria-describedby"), Some("mail-insert-error"));
    let text = world.get_id("mail-insert-text").unwrap_or_else(|| { assert!(false, "optional text field"); unreachable!() });
    assert_eq!(world.active, Some(url));
    let error = world.get_id("mail-insert-error").unwrap_or_else(|| { assert!(false, "error region"); unreachable!() });
    assert!(world.nodes[error].hidden);

    let tab = world.press("Tab", false);
    assert!(tab.default_prevented, "Tab is trapped inside the insert form");
    assert_eq!(world.active, Some(text), "Tab moves to the optional text field");
    let back = world.press("Tab", true);
    assert!(back.default_prevented);
    assert_eq!(world.active, Some(url), "Shift+Tab moves back to the address field");

    let cancel = world.by_class(form, "mail-insert-cancel").unwrap_or_else(|| { assert!(false, "cancel"); unreachable!() });
    let confirm = world.by_class(form, "mail-insert-confirm").unwrap_or_else(|| { assert!(false, "confirm"); unreachable!() });
    assert!(world.nodes[cancel].text.to_ascii_lowercase().contains("cancel"));
    assert!(world.nodes[confirm].text.to_ascii_lowercase().contains("insert"));

    let css = world.css();
    assert!(regex(r"\.mail-insert-field :is\(input\)\{[^}]*min-block-size:44px").is_match(&css));
    assert!(regex(r"\.mail-insert-actions button\{[^}]*min-block-size:44px").is_match(&css));
    assert!(regex(r"\.mail-insert-actions button\{[^}]*min-inline-size:44px").is_match(&css));
    assert!(regex(r"\.mail-insert-layer\{[^}]*position:fixed").is_match(&css));
    assert!(regex(r"\.mail-insert-layer\{[^}]*inset:0").is_match(&css));
    assert_eq!(world.native_prompt, 0);
    assert_eq!(world.gb_prompt, 0);
}

#[test]
fn invalid_addresses_show_inline_feedback_and_change_nothing() {
    let mut app = World::make(390.0, 844.0, "link");
    let url = app.get_id("mail-insert-url").unwrap_or_else(|| { assert!(false, "url"); unreachable!() });
    for value in ["javascript:alert(1)", "data:text/html,<b>x</b>", "https://", "example.com", ""] {
        app.nodes[url].value = value.to_string();
        assert!(app.submit(), "submit is handled for {value:?}");
        let error = app.get_id("mail-insert-error").unwrap_or_else(|| { assert!(false, "error"); unreachable!() });
        assert!(!app.nodes[error].hidden, "invalid address reported inline");
        assert!(app.nodes[error].text.to_ascii_lowercase().contains("valid"));
        assert_eq!(app.get_attr(url, "aria-invalid"), Some("true"));
        assert!(app.nodes[app.compose_body].children.is_empty());
        assert!(app.layer_id().is_some(), "dialog stays open");
        assert_eq!(app.active, Some(url));
    }
    app.input_url("https://example.com");
    let error = app.get_id("mail-insert-error").unwrap_or_else(|| { assert!(false, "error"); unreachable!() });
    assert!(app.nodes[error].hidden, "editing the address clears the error");

    let mut image = World::make(390.0, 844.0, "image");
    let image_url = image.get_id("mail-insert-url").unwrap_or_else(|| { assert!(false, "image url"); unreachable!() });
    image.nodes[image_url].value = "data:image/svg+xml,<svg/>".to_string();
    assert!(image.submit());
    assert!(image.nodes[image.compose_body].children.is_empty());
    let image_error = image.get_id("mail-insert-error").unwrap_or_else(|| { assert!(false, "image error"); unreachable!() });
    assert!(!image.nodes[image_error].hidden);
}

#[test]
fn insert_adds_one_link_at_saved_selection_with_optional_text() {
    let mut app = World::make(390.0, 844.0, "link");
    let url = app.get_id("mail-insert-url").unwrap_or_else(|| { assert!(false, "url"); unreachable!() });
    let text = app.get_id("mail-insert-text").unwrap_or_else(|| { assert!(false, "text"); unreachable!() });
    app.nodes[url].value = "https://example.com/page".to_string();
    app.nodes[text].value = "Example page".to_string();
    assert!(app.submit());
    assert_eq!(app.nodes[app.compose_body].children.len(), 1);
    let link = app.nodes[app.compose_body].children[0];
    assert_eq!(app.nodes[link].tag, "A");
    assert_eq!(app.get_attr(link, "href"), Some("https://example.com/page"));
    assert_eq!(app.get_attr(link, "target"), Some("_blank"));
    assert_eq!(app.get_attr(link, "rel"), Some("noopener noreferrer"));
    assert_eq!(app.nodes[link].text, "Example page");
    assert!(app.layer_id().is_none());
    assert_eq!(app.active, Some(app.compose_body));
    assert_eq!(app.modal_close, 0);
    assert_eq!(app.gb_prompt, 0);

    assert!(app.open("link"));
    let second_url = app.get_id("mail-insert-url").unwrap_or_else(|| { assert!(false, "second url"); unreachable!() });
    app.nodes[second_url].value = "https://example.com/two".to_string();
    assert!(app.submit());
    assert_eq!(app.nodes[app.compose_body].children.len(), 2);
    let second = app.nodes[app.compose_body].children[1];
    assert_eq!(app.get_attr(second, "href"), Some("https://example.com/two"));
    assert_eq!(app.layer_count(), 0);

    assert!(app.open("link"));
    assert!(app.open("link"));
    assert_eq!(app.layer_count(), 1, "opening twice does not duplicate the form");
}

#[test]
fn blank_text_falls_back_to_address_and_image_description_becomes_alt() {
    let mut app = World::make(390.0, 844.0, "link");
    let url = app.get_id("mail-insert-url").unwrap_or_else(|| { assert!(false, "url"); unreachable!() });
    app.nodes[url].value = "mailto:ana@example.com".to_string();
    assert!(app.submit());
    let first = app.nodes[app.compose_body].children[0];
    assert_eq!(app.nodes[first].text, "mailto:ana@example.com");

    assert!(app.open("image"));
    let image_url = app.get_id("mail-insert-url").unwrap_or_else(|| { assert!(false, "image url"); unreachable!() });
    let image_text = app.get_id("mail-insert-text").unwrap_or_else(|| { assert!(false, "image text"); unreachable!() });
    app.nodes[image_url].value = "https://example.com/chart.png".to_string();
    app.nodes[image_text].value = "Quarterly chart".to_string();
    assert!(app.submit());
    let image = app.nodes[app.compose_body].children[1];
    assert_eq!(app.nodes[image].tag, "IMG");
    assert_eq!(app.get_attr(image, "src"), Some("https://example.com/chart.png"));
    assert_eq!(app.get_attr(image, "alt"), Some("Quarterly chart"));
    assert_eq!(app.nodes[image].style_max_width, "100%");
}

#[test]
fn selected_text_prefills_an_editable_link_label() {
    let mut app = World::new(390.0, 844.0, "Existing words");
    assert!(app.open("link"));
    let text = app.get_id("mail-insert-text").unwrap_or_else(|| { assert!(false, "text"); unreachable!() });
    let url = app.get_id("mail-insert-url").unwrap_or_else(|| { assert!(false, "url"); unreachable!() });
    assert_eq!(app.nodes[text].value, "Existing words");
    app.nodes[text].value = "Better words".to_string();
    app.nodes[url].value = "https://example.com/selected".to_string();
    assert!(app.submit());
    let link = app.nodes[app.compose_body].children[0];
    assert_eq!(app.nodes[link].tag, "A");
    assert_eq!(app.get_attr(link, "href"), Some("https://example.com/selected"));
    assert_eq!(app.nodes[link].text, "Better words");

    let mut untouched = World::new(390.0, 844.0, "Keep these words");
    assert!(untouched.open("link"));
    let url = untouched.get_id("mail-insert-url").unwrap_or_else(|| { assert!(false, "url"); unreachable!() });
    untouched.nodes[url].value = "https://example.com/keep".to_string();
    assert!(untouched.submit());
    let link = untouched.nodes[untouched.compose_body].children[0];
    assert_eq!(untouched.nodes[link].text, "Keep these words");
}

#[test]
fn cancel_escape_and_dialog_cancel_change_nothing_and_keep_compose_open() {
    let mut app = World::make(390.0, 844.0, "link");
    let url = app.get_id("mail-insert-url").unwrap_or_else(|| { assert!(false, "url"); unreachable!() });
    let text = app.get_id("mail-insert-text").unwrap_or_else(|| { assert!(false, "text"); unreachable!() });
    app.nodes[url].value = "https://example.com/cancelled".to_string();
    app.nodes[text].value = "Should not appear".to_string();
    app.click_cancel();
    assert!(app.nodes[app.compose_body].children.is_empty());
    assert!(app.layer_id().is_none());
    assert_eq!(app.active, Some(app.compose_body));
    assert_eq!(app.modal_close, 0);

    assert!(app.open("image"));
    let url = app.get_id("mail-insert-url").unwrap_or_else(|| { assert!(false, "url"); unreachable!() });
    app.nodes[url].value = "https://example.com/never.png".to_string();
    let escape = app.press("Escape", false);
    assert!(escape.default_prevented);
    assert!(escape.stopped);
    assert!(app.nodes[app.compose_body].children.is_empty());
    assert!(app.layer_id().is_none());
    assert_eq!(app.active, Some(app.compose_body));
    assert_eq!(app.modal_close, 0);

    assert!(app.open("image"));
    let cancel = app.dialog_cancel();
    assert!(cancel.default_prevented, "native dialog cancel event intercepted");
    assert!(app.layer_id().is_none());
    assert!(app.nodes[app.compose_body].children.is_empty());
    assert_eq!(app.modal_close, 0);
}

#[test]
fn shipped_panel_handlers_delegate_and_pages_load_modules_in_order() {
    let panels = suite("mail/modules/02_panels_compose.js");
    require_text(&panels, "window.GBMailInsertDialog.open(\"link\")", "insertLink delegates");
    require_text(&panels, "window.GBMailInsertDialog.open(\"image\")", "insertImage delegates");
    require_absent(&panels, r"GBModal\.prompt\s*\(", "old prompt call is gone");
    let module = MODULES
        .iter()
        .map(|file| suite(file))
        .collect::<Vec<_>>()
        .join("\n");
    require_absent(&module, r"GBModal\.prompt", "insert modules do not use GBModal.prompt");
    require_absent(&module, r"window\.prompt", "insert modules do not use window.prompt");
    require_match(&panels, r"function insertLink\(\)", "toolbar handler present");
    let mut world = World::make(390.0, 844.0, "link");
    assert!(world.open("link"));
    assert_eq!(world.layer_count(), 1);

    for file in ["mail/mail.html", "mail/partials/03_content.html"] {
        let text = suite(file);
        let panels_at = text.find("modules/02_panels_compose.js");
        let form_at = text.find("modules/02f_insert_dialog_form.js");
        let module_at = text.find("modules/02e_insert_dialog.js");
        let panels_at = panels_at.unwrap_or_else(|| { assert!(false, "{file} loads panel module"); unreachable!() });
        let form_at = form_at.unwrap_or_else(|| { assert!(false, "{file} loads insert form markup"); unreachable!() });
        let module_at = module_at.unwrap_or_else(|| { assert!(false, "{file} loads insert behaviour"); unreachable!() });
        assert!(form_at > panels_at, "{file} loads form after panel handlers");
        assert!(module_at > form_at, "{file} loads behaviour after markup");
        require_before(
            &text,
            "modules/02_panels_compose.js",
            "modules/02f_insert_dialog_form.js",
            file,
        );
    }
}
