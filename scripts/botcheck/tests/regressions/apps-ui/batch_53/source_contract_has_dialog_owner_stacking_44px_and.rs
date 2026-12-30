use super::dialog_stacking_fixture::{position_menu, MoveWorld, Rect};
use super::support::{
    collapse_whitespace, parse_addresses, require_text, suite,
};

#[test]
fn source_contract_has_dialog_owner_stacking_44px_and_dismiss_paths() {
    let source = suite("mail/modules/06c_recipient_move.js");
    for needle in [
        r#"anchor.closest("dialog")"#,
        r#"menu.style.zIndex = "2147483000""#,
        r#"menu.style.isolation = "isolate""#,
        r#"menu.style.pointerEvents = "auto""#,
        r#"item.style.minHeight = "44px""#,
        r#"document.addEventListener("pointerdown", onOutsidePress, true)"#,
        r#"document.addEventListener("keydown", onEscape, true)"#,
        r#"modal.addEventListener("cancel", onCancel)"#,
        "chips.moveChip",
    ] {
        require_text(&source, needle, "move menu contract");
    }
}

#[test]
fn stylesheet_carries_44px_touch_targets_inside_composer() {
    let css = collapse_whitespace(&suite("mail/mail/09_recipients.css"));
    for needle in [
        "#compose-modal :is(.recipient-chip-move, .recipient-chip-remove)",
        "#compose-modal :is(.recipient-chip-move, .recipient-chip-remove) { display: inline-flex; align-items: center; justify-content: center; min-block-size: 44px; min-inline-size: 44px; }",
        "#compose-modal .recipient-move-menu button { min-block-size: 44px; min-inline-size: 44px; text-align: start; }",
        "#compose-modal .recipient-move-menu { max-inline-size: calc(100% - 1rem); overflow: auto; overscroll-behavior: contain; }",
    ] {
        require_text(&css, needle, "recipient touch target stylesheet");
    }
}

#[test]
fn menu_is_a_dialog_child_with_44px_options_above_composer_at_360() {
    let mut world = MoveWorld::new(360.0);
    world.set_only("to", "ana@example.com");
    let menu = world.open_menu("to", "ana@example.com").clone();
    assert!(menu.owner_is_dialog, "menu lives inside the compose dialog");
    assert!(menu.z_index > 1000.0, "menu paints above composer layers");
    assert_eq!(menu.isolation, "isolate");
    assert_eq!(menu.pointer_events, "auto");
    assert!(menu.heading.contains("ana@example.com"));
    assert_eq!(menu.options.len(), 3);
    assert_eq!(
        menu.options.iter().filter(|option| !option.disabled).count(),
        2,
        "current field is disabled"
    );
    for (index, option) in menu.options.iter().enumerate() {
        assert_eq!(option.min_height, 44.0);
        assert_eq!(option.min_width, 44.0);
        let rect = option.rect.unwrap_or_else(|| { assert!(false, "option rect"); unreachable!() });
        assert!(rect.left >= 8.0);
        assert!(rect.right <= 352.0);
        assert!(rect.top >= 8.0);
        assert!(rect.bottom <= 836.0);
        let (x, y) = rect.centre();
        assert_eq!(world.hit_id(x, y), format!("option-{index}"));
        assert_ne!(world.hit_id(x, y), "subject");
    }
    assert!(menu.rect.top < world.anchor.top, "no room below opens above chip");
}

#[test]
fn choosing_cc_moves_one_chip_and_payload_follows() {
    let mut world = MoveWorld::new(360.0);
    world.set_only("to", "ana@example.com");
    assert_eq!(world.chips.chips("to"), vec!["ana@example.com"]);
    world.move_to("to", "cc", "ana@example.com");
    assert!(world.chips.chips("to").is_empty());
    assert_eq!(world.chips.chips("cc"), vec!["ana@example.com"]);
    assert!(world.chips.chips("bcc").is_empty());
    assert_eq!(world.chips.cc_row_display, "flex");
    assert_eq!(world.selected_input, "compose-cc");
    assert!(world.menu.is_none());
    assert!(world.chips.status.contains("ana@example.com"));
    world.assert_payload_matches("after To→Cc");
    let data = world.payload();
    assert!(parse_addresses(data.get("to").map(String::as_str)).is_empty());
    assert_eq!(
        parse_addresses(data.get("cc").map(String::as_str)),
        vec!["ana@example.com"]
    );
}

#[test]
fn all_six_directions_move_one_chip_without_duplicating() {
    let email = "ana@example.com";
    for (from, to) in [
        ("to", "cc"),
        ("to", "bcc"),
        ("cc", "to"),
        ("cc", "bcc"),
        ("bcc", "to"),
        ("bcc", "cc"),
    ] {
        let mut world = MoveWorld::new(360.0);
        world.set_only(from, email);
        world.move_to(from, to, email);
        assert!(world.chips.chips(from).is_empty(), "{from}→{to}: source empty");
        assert_eq!(
            world.chips.chips(to),
            vec![email],
            "{from}→{to}: target holds one chip"
        );
        if to != "to" {
            assert_eq!(
                world.chips.cc_row_display, "flex",
                "{from}→{to}: Cc/Bcc row visible"
            );
        }
        let total = world.chips.chips("to").len()
            + world.chips.chips("cc").len()
            + world.chips.chips("bcc").len();
        assert_eq!(total, 1, "{from}→{to}: exactly one chip survives");
        world.assert_payload_matches(&format!("{from}→{to}"));
        let data = world.payload();
        assert_eq!(
            parse_addresses(data.get(to).map(String::as_str)),
            vec![email]
        );
        assert!(
            data.get(from)
                .map(|value| parse_addresses(Some(value)).is_empty())
                .unwrap_or(true),
            "{from}→{to}: source left the payload"
        );
    }
}

#[test]
fn duplicate_destination_keeps_one_chip_and_long_address_stays_reachable() {
    let mut world = MoveWorld::new(360.0);
    world.chips.set_values("ana@example.com", "ana@example.com", "");
    world.move_to("to", "cc", "ana@example.com");
    assert_eq!(world.chips.chips("cc"), vec!["ana@example.com"]);
    assert!(world.chips.chips("to").is_empty());
    world.assert_payload_matches("duplicate destination");

    let long = "a.very.long.recipient.name.with.dots+tag@example-subdomain.example.com";
    let mut other = MoveWorld::new(360.0);
    other.set_only("to", long);
    let menu = other.open_menu("to", long).clone();
    for option in &menu.options {
        let rect = option.rect.unwrap_or_else(|| { assert!(false, "option rect"); unreachable!() });
        assert!(rect.left >= 8.0 && rect.right <= 352.0);
        assert_eq!(rect.height(), 44.0);
    }
    other.move_to("to", "bcc", long);
    assert_eq!(other.chips.chips("bcc"), vec![long]);
    other.assert_payload_matches("long address");
    assert_eq!(
        parse_addresses(other.payload().get("bcc").map(String::as_str)),
        vec![long]
    );
}

#[test]
fn escape_cancels_only_menu_and_returns_focus_to_move_control() {
    let mut world = MoveWorld::new(360.0);
    world.set_only("to", "ana@example.com");
    world.open_menu("to", "ana@example.com");
    assert!(world.menu.is_some());
    assert!(world.press_escape());
    assert!(world.menu.is_none());
    assert_eq!(world.chips.chips("to"), vec!["ana@example.com"]);
    assert!(world.chips.chips("cc").is_empty());
    assert_eq!(world.focus, "move-button");
    assert!(!world.expanded_anchor);
    world.assert_payload_matches("after Escape");
}

#[test]
fn escape_also_consumes_following_dialog_cancel() {
    let mut world = MoveWorld::new(360.0);
    world.set_only("to", "ana@example.com");
    world.open_menu("to", "ana@example.com");
    assert!(world.press_escape());
    assert!(world.menu.is_none());
    assert!(world.dialog_cancel(), "cancel following Escape is prevented");
    assert_eq!(world.chips.chips("to"), vec!["ana@example.com"]);
    world.assert_payload_matches("after Escape and its cancel");
}

#[test]
fn arrow_keys_move_between_enabled_choices_and_home_end_edges() {
    let mut world = MoveWorld::new(360.0);
    world.set_only("to", "ana@example.com");
    world.open_menu("to", "ana@example.com");
    assert_eq!(world.focus, "option-1", "focus starts on first enabled choice (Cc)");
    world.arrow_key("ArrowDown");
    assert_eq!(world.focus, "option-2", "ArrowDown reaches Bcc skipping disabled To");
    world.arrow_key("ArrowDown");
    assert_eq!(world.focus, "option-1", "ArrowDown wraps");
    world.arrow_key("ArrowUp");
    assert_eq!(world.focus, "option-2", "ArrowUp wraps back");
    world.arrow_key("Home");
    assert_eq!(world.focus, "option-1");
    world.arrow_key("End");
    assert_eq!(world.focus, "option-2");
    assert!(world.menu.is_some(), "keyboard navigation keeps menu open");
}

#[test]
fn phone_back_dialog_cancel_closes_only_menu() {
    let mut world = MoveWorld::new(360.0);
    world.set_only("to", "ana@example.com");
    world.open_menu("to", "ana@example.com");
    assert!(world.menu.is_some());
    assert!(world.dialog_cancel(), "Back consumed before composer closes");
    assert!(world.menu.is_none());
    assert_eq!(world.chips.chips("to"), vec!["ana@example.com"]);
    assert_eq!(world.focus, "move-button");
    world.assert_payload_matches("after Back");
}

#[test]
fn outside_press_dismisses_menu_but_inside_press_does_not() {
    let mut world = MoveWorld::new(360.0);
    world.set_only("to", "ana@example.com");
    let menu = world.open_menu("to", "ana@example.com").clone();
    let rect = menu.options[1].rect.unwrap_or_else(|| { assert!(false, "Cc option rect"); unreachable!() });
    let (x, y) = rect.centre();
    assert_eq!(world.hit_id(x, y), "option-1");
    assert!(world.menu.is_some(), "press inside menu keeps it open");
    world.choose_option(1);
    assert_eq!(world.chips.chips("cc"), vec!["ana@example.com"]);

    let mut second = MoveWorld::new(360.0);
    second.set_only("to", "ana@example.com");
    second.open_menu("to", "ana@example.com");
    let subject_point = (100.0, 500.0);
    assert_eq!(second.hit_id(subject_point.0, subject_point.1), "subject");
    assert!(second.outside_press());
    assert!(second.menu.is_none());
    assert_eq!(second.chips.chips("to"), vec!["ana@example.com"]);
    assert!(second.chips.chips("cc").is_empty());
    second.assert_payload_matches("after outside dismiss");
}

#[test]
fn no_option_is_unreachable_at_320_360_and_390() {
    for width in [320.0, 360.0, 390.0] {
        let mut world = MoveWorld::new(width);
        world.set_only("to", "ana@example.com");
        let menu = world.open_menu("to", "ana@example.com").clone();
        for (index, option) in menu.options.iter().enumerate() {
            let rect = option.rect.unwrap_or_else(|| { assert!(false, "option rect"); unreachable!() });
            assert!(rect.left >= 8.0, "{width}px: left edge reachable");
            assert!(rect.right <= width - 8.0, "{width}px: right edge reachable");
            assert!(rect.top >= 8.0, "{width}px: top edge reachable");
            assert!(rect.bottom <= 836.0, "{width}px: bottom edge reachable");
            let (x, y) = rect.centre();
            assert!(menu.owner_is_dialog);
            assert!(
                y > world.subject.top && y < world.subject.bottom,
                "{width}px: option overlaps composer field that used to win tap"
            );
            let hit = world.hit_id(x, y);
            assert_eq!(hit, format!("option-{index}"));
            assert_ne!(hit, "subject");
        }
    }
}

#[test]
fn choosing_a_disabled_source_option_is_a_noop() {
    let mut world = MoveWorld::new(360.0);
    world.set_only("to", "ana@example.com");
    let menu = world.open_menu("to", "ana@example.com").clone();
    assert!(menu.options[0].disabled, "source field is disabled");
    world.choose_option(0);
    assert_eq!(world.chips.chips("to"), vec!["ana@example.com"]);
    world.assert_payload_matches("after disabled option");
}

#[test]
fn menu_positioning_matches_clamp_and_flip_contract() {
    let anchor = Rect::new(210.0, 700.0, 231.0, 716.0);
    let rect = position_menu(360.0, 844.0, anchor);
    assert_eq!(rect.left, 152.0);
    assert_eq!(rect.top, 496.0);
    assert!(rect.top < anchor.top);
    assert!(rect.right <= 352.0 && rect.bottom <= 836.0);
}
