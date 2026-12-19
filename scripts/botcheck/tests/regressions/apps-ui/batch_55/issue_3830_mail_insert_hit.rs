use crate::apps_ui::batch_55::folder_root::insert_hit::assert_hit;
use crate::apps_ui::batch_55::folder_root::insert_world::World;
use crate::apps_ui::batch_55::folder_root::support::{read, require_absent, require_match, require_text, suite};

const FORM: &str = "mail/modules/02f_insert_dialog_form.js";
const MODULE: &str = "mail/modules/02e_insert_dialog.js";

#[test]
fn shipped_insert_form_styles_and_top_layer_contract() {
    let css = suite(FORM);
    require_match(
        &css,
        r"\.mail-insert-layer\{[^}]*position:fixed",
        "layer is a fixed overlay over the composer",
    );
    require_match(
        &css,
        r"\.mail-insert-layer\{[^}]*inset:0",
        "layer fills the composer",
    );
    require_match(
        &css,
        r"\.mail-insert-layer\{[^}]*z-index:var\(--z-overlay\)",
        "layer declares its own stacking order",
    );
    require_match(
        &css,
        r"\.mail-insert-field :is\(input\)\{[^}]*min-block-size:44px",
        "address fields are 44px tall",
    );
    require_match(
        &css,
        r"\.mail-insert-actions button\{[^}]*min-block-size:44px",
        "Insert and Cancel are 44px tall",
    );
    require_match(
        &css,
        r"\.mail-insert-actions button\{[^}]*min-inline-size:44px",
        "Insert and Cancel are 44px wide",
    );
    let tokens = read("botui/ui/suite/identity/tokens.css");
    require_match(&tokens, r"--z-overlay:\s*1600", "layer token resolves above composer");
    let module = suite(MODULE);
    require_absent(&module, r"GBModal\.prompt", "insert module never uses GBModal.prompt");
    require_absent(&module, r"window\.prompt", "insert module never uses window.prompt");
    require_match(&module, r"ownerDialog\(", "host dialog resolved from the editor");
}

#[test]
fn field_and_actions_win_the_overlapping_hit_test_at_phone_widths() {
    for (width, height) in [(320.0, 568.0), (390.0, 844.0)] {
        for kind in ["link", "image"] {
            let world = World::make(width, height, kind);
            let layer = world.layer_id().unwrap_or_else(|| { assert!(false, "layer"); unreachable!() });
            assert_eq!(world.nodes[layer].id, "mail-insert-dialog");
            let form = world
                .by_class(layer, "mail-insert-card")
                .unwrap_or_else(|| { assert!(false, "form card"); unreachable!() });
            let url = world.get_id("mail-insert-url").unwrap_or_else(|| { assert!(false, "url input"); unreachable!() });
            let cancel = world.by_class(form, "mail-insert-cancel").unwrap_or_else(|| { assert!(false, "cancel"); unreachable!() });
            let confirm = world.by_class(form, "mail-insert-confirm").unwrap_or_else(|| { assert!(false, "confirm"); unreachable!() });
            assert_hit(&world, url, "address field");
            assert_hit(&world, confirm, "Insert action");
            assert_hit(&world, cancel, "Cancel action");
            assert_eq!(world.active, Some(url));
            assert!(world.nodes[world.compose_body].children.is_empty());
        }
    }
}

#[test]
fn negative_control_body_hosted_form_loses_hit_and_focus_to_compose() {
    let mut world = World::make(390.0, 844.0, "link");
    let layer = world.layer_id().unwrap_or_else(|| { assert!(false, "control layer"); unreachable!() });
    let url = world.get_id("mail-insert-url").unwrap_or_else(|| { assert!(false, "url field"); unreachable!() });
    let point = world.centre(url);
    world.move_to_body(layer);
    assert_eq!(world.nodes[layer].parent, Some(world.body));
    assert_eq!(
        world.hit_test(point.0, point.1),
        Some(world.compose_body),
        "a body-hosted form loses the hit to #compose-body"
    );
    world.active = Some(world.compose_body);
    world.focus(url);
    assert_eq!(
        world.active,
        Some(world.compose_body),
        "a body-hosted field cannot take focus through the modal"
    );
    assert!(world.nodes[url].focus_denied >= 1);
    require_text(
        &suite("mail/modules/02f_insert_dialog_form.js"),
        "window.GBMailInsertDialogForm = { ensureStyle: ensureStyle, create: create };",
        "form factory is exported",
    );
}
