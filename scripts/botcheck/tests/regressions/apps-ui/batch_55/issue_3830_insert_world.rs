use crate::apps_ui::batch_55::folder_root::insert_hit::assert_hit;
use crate::apps_ui::batch_55::folder_root::insert_world::{has_class, NodeId, World};

fn form_node(world: &World) -> NodeId {
    let layer = world.layer_id().unwrap_or_else(|| { assert!(false, "live layer"); unreachable!() });
    world
        .by_class(layer, "mail-insert-card")
        .unwrap_or_else(|| { assert!(false, "shipped form markup is complete"); unreachable!() })
}

#[test]
fn insert_world_mounts_form_in_top_layer_and_hits_its_controls() {
    let mut world = World::make(390.0, 844.0, "link");
    let layer = world.layer_id().unwrap_or_else(|| { assert!(false, "a dialog layer is rendered"); unreachable!() });
    assert_eq!(world.nodes[layer].id, "mail-insert-dialog");
    assert_eq!(world.nodes[layer].parent, Some(world.modal));
    assert!(world.contains(world.modal, layer));
    assert_eq!(
        world.nodes[world.modal].children.last().copied(),
        Some(layer),
        "the form belongs to #compose-modal, not <body>"
    );
    assert_eq!(world.native_prompt, 0);
    assert_eq!(world.gb_prompt, 0);

    let form = form_node(&world);
    let url = world.get_id("mail-insert-url").unwrap_or_else(|| { assert!(false, "address field"); unreachable!() });
    let text = world.get_id("mail-insert-text").unwrap_or_else(|| { assert!(false, "optional field"); unreachable!() });
    let cancel = world.by_class(form, "mail-insert-cancel").unwrap_or_else(|| { assert!(false, "cancel button"); unreachable!() });
    let confirm = world.by_class(form, "mail-insert-confirm").unwrap_or_else(|| { assert!(false, "confirm button"); unreachable!() });
    assert!(has_class(&world.nodes[form].class, "mail-insert-card"));
    assert!(has_class(&world.nodes[cancel].class, "mail-insert-cancel"));
    assert!(has_class(&world.nodes[confirm].class, "mail-insert-confirm"));
    assert_eq!(world.active, Some(url), "the address field receives focus");
    assert!(world.nodes[world.compose_body].children.is_empty());

    let url_point = assert_hit(&world, url, "address field");
    assert_hit(&world, confirm, "Insert action");
    let cancel_point = assert_hit(&world, cancel, "Cancel action");

    let body_focus = world.nodes[world.compose_body].focus_count;
    let taps = world.tap(url_point.0, url_point.1);
    for (kind, target) in &taps {
        assert!(
            *target == url || world.contains(layer, *target),
            "the {kind} of the tap stayed on the form"
        );
    }
    assert_eq!(
        world.nodes[world.compose_body].focus_count,
        body_focus,
        "a tap on the form never focuses the message editor"
    );
    assert!(world.nodes[world.compose_body].children.is_empty());
    assert_eq!(world.nodes[layer].parent, Some(world.modal));

    let cancel_taps = world.tap(cancel_point.0, cancel_point.1);
    for (kind, target) in &cancel_taps {
        assert!(
            *target == cancel || world.contains(layer, *target),
            "the {kind} of the Cancel tap stayed on the form"
        );
    }
    assert!(world.nodes[world.compose_body].children.is_empty());
    assert!(
        !world.nodes[world.modal].children.contains(&layer),
        "Cancel removes the layer"
    );
    assert_eq!(world.active, Some(world.compose_body));
    assert_eq!(world.modal_close, 0);

    assert!(world.open("link"), "the form reopens");
    let layers = world.nodes[world.modal]
        .children
        .iter()
        .filter(|child| world.nodes[**child].id == "mail-insert-dialog")
        .count();
    assert_eq!(layers, 1, "reopening leaves one form");
    assert_eq!(world.active, world.get_id("mail-insert-url"));
    world.close(true);
    assert_eq!(world.active, Some(world.compose_body));
    assert_eq!(world.modal_close, 0);
}

#[test]
fn insert_world_geometry_tracks_every_reported_phone_width() {
    for (width, height) in [(320.0, 568.0), (390.0, 844.0)] {
        for kind in ["link", "image"] {
            let world = World::make(width, height, kind);
            let layer = world.layer_id().unwrap_or_else(|| { assert!(false, "layer"); unreachable!() });
            assert_eq!(world.nodes[layer].parent, Some(world.modal));
            assert_eq!(world.nodes[layer].id, "mail-insert-dialog");
            let form = form_node(&world);
            let url = world.get_id("mail-insert-url").unwrap_or_else(|| { assert!(false, "url"); unreachable!() });
            let cancel = world.by_class(form, "mail-insert-cancel").unwrap_or_else(|| { assert!(false, "cancel"); unreachable!() });
            let confirm = world.by_class(form, "mail-insert-confirm").unwrap_or_else(|| { assert!(false, "confirm"); unreachable!() });
            assert_hit(&world, url, "address field");
            assert_hit(&world, confirm, "Insert action");
            assert_hit(&world, cancel, "Cancel action");
            assert!(world.nodes[world.compose_body].children.is_empty());
            assert_eq!(world.active, Some(url));
            assert_eq!(world.modal_close, 0);
        }
    }
}
