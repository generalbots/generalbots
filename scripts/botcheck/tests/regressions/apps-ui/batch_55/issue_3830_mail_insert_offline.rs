use crate::apps_ui::batch_55::folder_root::insert_world::World;
use crate::apps_ui::batch_55::folder_root::support::{
    locale_catalog, regex, require_text, suite, LOCALES,
};
use std::collections::{BTreeMap, BTreeSet};

const MODULES: [&str; 2] = [
    "mail/modules/02e_insert_dialog.js",
    "mail/modules/02f_insert_dialog_form.js",
];

const REQUIRED_KEYS: [&str; 9] = [
    "action-cancel",
    "error-unexpected",
    "error-validation-url",
    "mail-command-insert-image",
    "mail-command-insert-link",
    "mail-signature-link-label",
    "mail-signature-link-url",
    "slides-charts-alt-text",
    "slides-insert-url-label",
];

fn form_node(world: &World) -> usize {
    let layer = world.layer_id().unwrap_or_else(|| { assert!(false, "live layer"); unreachable!() });
    world.by_class(layer, "mail-insert-card").unwrap_or_else(|| { assert!(false, "form"); unreachable!() })
}

fn assert_nothing_inserted(world: &World, kind: &str) {
    assert!(
        world.nodes[world.compose_body].children.is_empty(),
        "{kind}: message unchanged until Insert is confirmed"
    );
    let layer = world.layer_id().unwrap_or_else(|| { assert!(false, "form stays open"); unreachable!() });
    assert_eq!(world.nodes[layer].parent, Some(world.modal));
}

#[test]
fn both_actions_mount_the_real_form_inside_the_composer_top_layer() {
    struct Expected {
        title: &'static str,
        url_label: &'static str,
        text_label: &'static str,
        confirm: &'static str,
    }
    for kind in ["link", "image"] {
        let expected = if kind == "image" {
            Expected {
                title: "Insert image",
                url_label: "Image URL",
                text_label: "Alt text",
                confirm: "Insert image",
            }
        } else {
            Expected {
                title: "Insert link",
                url_label: "Link address",
                text_label: "Link label",
                confirm: "Insert link",
            }
        };
        let mut world = World::make(390.0, 844.0, kind);
        assert!(world.open(kind), "{kind}: the form opens");
        let layer = world.layer_id().unwrap_or_else(|| { assert!(false, "layer rendered"); unreachable!() });
        let form = form_node(&world);
        assert_eq!(world.nodes[layer].parent, Some(world.modal));
        assert_ne!(world.nodes[layer].parent, Some(world.body));
        assert!(world.contains(world.modal, layer));
        assert_eq!(world.nodes[world.modal].children.last().copied(), Some(layer));
        assert_eq!(world.nodes[form].listeners.get("submit").copied(), Some(1));
        assert_eq!(world.native_prompt, 0);
        assert_eq!(world.gb_prompt, 0);
        assert_eq!(world.modal_close, 0);

        let title = world.get_id("mail-insert-title").unwrap_or_else(|| { assert!(false, "title"); unreachable!() });
        assert_eq!(world.nodes[title].text, expected.title);
        assert_eq!(world.get_attr(form, "aria-labelledby"), Some(world.nodes[title].id.as_str()));
        let url = world.get_id("mail-insert-url").unwrap_or_else(|| { assert!(false, "url input"); unreachable!() });
        let text = world.get_id("mail-insert-text").unwrap_or_else(|| { assert!(false, "text input"); unreachable!() });
        assert_eq!(world.nodes[url].name, "url");
        assert_eq!(world.nodes[url].input_type, "url");
        assert!(world.nodes[url].required);
        assert_eq!(world.get_attr(url, "required"), Some(""));
        assert_eq!(world.get_attr(url, "aria-describedby"), Some("mail-insert-error"));
        assert_eq!(world.nodes[text].name, "text");
        assert_eq!(world.nodes[text].input_type, "text");
        assert_eq!(world.label_for("mail-insert-url").as_deref(), Some(expected.url_label));
        assert_eq!(world.label_for("mail-insert-text").as_deref(), Some(expected.text_label));
        assert_eq!(world.active, Some(url));
        let confirm = world.by_class(form, "mail-insert-confirm").unwrap_or_else(|| { assert!(false, "confirm"); unreachable!() });
        let cancel = world.by_class(form, "mail-insert-cancel").unwrap_or_else(|| { assert!(false, "cancel"); unreachable!() });
        assert_eq!(world.nodes[confirm].text, expected.confirm);
        assert_eq!(world.nodes[cancel].text, "Cancel");
        let error = world.get_id("mail-insert-error").unwrap_or_else(|| { assert!(false, "error"); unreachable!() });
        assert!(world.nodes[error].hidden);
        assert_eq!(world.get_attr(error, "role"), Some("status"));
        assert_eq!(world.get_attr(error, "aria-live"), Some("polite"));
        let css = world.css();
        assert!(regex(r"\.mail-insert-layer\{[^}]*position:fixed").is_match(&css));
        assert!(regex(r"\.mail-insert-layer\{[^}]*z-index:var\(--z-overlay\)").is_match(&css));
        assert!(regex(r"\.mail-insert-field :is\(input\)\{[^}]*min-block-size:44px").is_match(&css));
        assert!(regex(r"\.mail-insert-actions button\{[^}]*min-block-size:44px").is_match(&css));
    }
}

#[test]
fn invalid_link_and_image_addresses_are_rejected_inline_and_change_nothing() {
    let cases: [(&str, [&str; 4]); 2] = [
        ("link", ["", "example.com", "javascript:alert(1)", "https://"]),
        (
            "image",
            ["data:image/png;base64,AAAA", "ftp://example.com/chart.png", "https://", ""],
        ),
    ];
    for (kind, values) in cases {
        for value in values {
            let mut world = World::make(390.0, 844.0, kind);
            let url = world.get_id("mail-insert-url").unwrap_or_else(|| { assert!(false, "url"); unreachable!() });
            world.nodes[url].value = value.to_string();
            assert!(world.submit(), "{kind}: submit is handled for {value:?}");
            let error = world.get_id("mail-insert-error").unwrap_or_else(|| { assert!(false, "error"); unreachable!() });
            assert!(!world.nodes[error].hidden, "{kind}: invalid {value:?} is reported inline");
            assert!(
                world.nodes[error].text.to_ascii_lowercase().contains("valid"),
                "{kind}: feedback explains what is wrong"
            );
            assert_eq!(world.get_attr(url, "aria-invalid"), Some("true"));
            assert_eq!(world.active, Some(url));
            assert_nothing_inserted(&world, kind);
        }
    }
}

#[test]
fn insert_adds_exactly_one_link_with_text_and_one_image_with_alt() {
    let mut link_world = World::make(390.0, 844.0, "link");
    let url = link_world.get_id("mail-insert-url").unwrap_or_else(|| { assert!(false, "url"); unreachable!() });
    let text = link_world.get_id("mail-insert-text").unwrap_or_else(|| { assert!(false, "text"); unreachable!() });
    link_world.nodes[url].value = "https://example.com/page".to_string();
    link_world.nodes[text].value = "Example page".to_string();
    assert_nothing_inserted(&link_world, "link");
    assert!(link_world.submit());
    assert_eq!(link_world.nodes[link_world.compose_body].children.len(), 1);
    let link = link_world.nodes[link_world.compose_body].children[0];
    assert_eq!(link_world.nodes[link].tag, "A");
    assert_eq!(link_world.get_attr(link, "href"), Some("https://example.com/page"));
    assert_eq!(link_world.get_attr(link, "target"), Some("_blank"));
    assert_eq!(link_world.get_attr(link, "rel"), Some("noopener noreferrer"));
    assert_eq!(link_world.nodes[link].text, "Example page");
    assert!(link_world.layer_id().is_none());
    assert_eq!(link_world.last_layer.and_then(|id| link_world.nodes[id].parent), None);
    assert_eq!(link_world.active, Some(link_world.compose_body));
    assert_eq!(link_world.modal_close, 0);

    let mut blank_world = World::make(390.0, 844.0, "link");
    let blank_url = blank_world.get_id("mail-insert-url").unwrap_or_else(|| { assert!(false, "url"); unreachable!() });
    blank_world.nodes[blank_url].value = "mailto:ana@example.com".to_string();
    assert!(blank_world.submit());
    let blank_link = blank_world.nodes[blank_world.compose_body].children[0];
    assert_eq!(blank_world.nodes[blank_link].text, "mailto:ana@example.com");

    let mut image_world = World::make(390.0, 844.0, "image");
    let image_url = image_world.get_id("mail-insert-url").unwrap_or_else(|| { assert!(false, "url"); unreachable!() });
    let image_text = image_world.get_id("mail-insert-text").unwrap_or_else(|| { assert!(false, "text"); unreachable!() });
    image_world.nodes[image_url].value = "https://example.com/chart.png".to_string();
    image_world.nodes[image_text].value = "Quarterly chart".to_string();
    assert_nothing_inserted(&image_world, "image");
    assert!(image_world.submit());
    assert_eq!(image_world.nodes[image_world.compose_body].children.len(), 1);
    let image = image_world.nodes[image_world.compose_body].children[0];
    assert_eq!(image_world.nodes[image].tag, "IMG");
    assert_eq!(image_world.get_attr(image, "src"), Some("https://example.com/chart.png"));
    assert_eq!(image_world.get_attr(image, "alt"), Some("Quarterly chart"));
    assert_eq!(image_world.nodes[image].style_max_width, "100%");
    assert!(image_world.layer_id().is_none());
    assert_eq!(image_world.last_layer.and_then(|id| image_world.nodes[id].parent), None);
    assert_eq!(image_world.active, Some(image_world.compose_body));
}

#[test]
fn escape_dismisses_only_the_form_inserts_nothing_and_keeps_compose_open() {
    for kind in ["link", "image"] {
        let mut world = World::make(320.0, 568.0, kind);
        let form = form_node(&world);
        let url = world.get_id("mail-insert-url").unwrap_or_else(|| { assert!(false, "url"); unreachable!() });
        world.nodes[url].value = "https://example.com/cancelled".to_string();
        let outcome = world.press("Escape", false);
        assert!(outcome.default_prevented, "{kind}: Escape handled by insert form");
        assert!(outcome.stopped, "{kind}: Escape does not reach composer");
        assert!(world.nodes[world.compose_body].children.is_empty());
        assert!(world.layer_id().is_none());
        assert_eq!(world.last_layer.and_then(|id| world.nodes[id].parent), None);
        assert_eq!(world.active, Some(world.compose_body));
        assert_eq!(world.modal_close, 0);
        let form_after = world.get_id("mail-insert-dialog");
        assert!(
            form_after.map(|id| id != form).unwrap_or(true),
            "{kind}: the form closes"
        );
    }
}

#[test]
fn every_form_string_exists_with_its_fallback_in_all_ten_catalogs() {
    let source = MODULES
        .iter()
        .map(|file| suite(file))
        .collect::<Vec<_>>()
        .join("\n");
    let pattern = regex(r#"tr\("([a-z0-9-]+)",\s*"([^"]*)"\)"#);
    let mut pairs = BTreeMap::new();
    for capture in pattern.captures_iter(&source) {
        let key = capture.get(1).unwrap_or_else(|| { assert!(false, "key"); unreachable!() }).as_str().to_string();
        let fallback = capture.get(2).unwrap_or_else(|| { assert!(false, "fallback"); unreachable!() }).as_str().to_string();
        pairs.insert(key, fallback);
    }
    let found: BTreeSet<String> = pairs.keys().cloned().collect();
    let required: BTreeSet<String> = REQUIRED_KEYS.iter().map(|key| key.to_string()).collect();
    assert_eq!(found, required, "insert modules declare exactly the expected keys");

    for &locale in LOCALES {
        let catalog = locale_catalog(locale);
        for key in REQUIRED_KEYS {
            let value = catalog
                .get(key)
                .unwrap_or_else(|| { assert!(false, "{locale}: {key} is missing"); unreachable!() });
            assert!(!value.is_empty(), "{locale}: {key} is empty");
            if locale == "en" {
                assert_eq!(
                    value,
                    pairs.get(key).unwrap_or_else(|| { assert!(false, "shipped fallback"); unreachable!() }),
                    "en: {key} matches the shipped English fallback"
                );
            }
        }
    }

    let toolbar = suite("mail/partials/05_compose_toolbar.html");
    for key in ["mail-command-insert-link", "mail-command-insert-image"] {
        require_text(
            &toolbar,
            &format!("data-i18n-title=\"{key}\""),
            "toolbar title key",
        );
        require_text(
            &toolbar,
            &format!("data-i18n-aria-label=\"{key}\""),
            "toolbar aria label key",
        );
    }
}
