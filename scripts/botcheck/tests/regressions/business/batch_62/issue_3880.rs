use super::review_model::{ReviewWorld, COMMANDS};
use super::support::{require_absent, require_match, require_text, suite};

fn assert_rows_hit(world: &mut ReviewWorld, label: &str) {
    let items = world.layout_menu();
    assert_eq!(items.len(), 7, "{label}: seven review rows");
    for (index, item) in items.iter().enumerate() {
        let Some(box_rect) = world.node_rect(*item) else {
            assert!(false, "{label}: row {index} has no rect");
            continue;
        };
        assert!(
            box_rect.width() > 0.0 && box_rect.height() > 0.0,
            "{label}: row {index} has a real size"
        );
        let x = (box_rect.left + box_rect.right) / 2.0;
        let y = (box_rect.top + box_rect.bottom) / 2.0;
        assert_eq!(
            world.hit_test(x, y),
            Some(*item),
            "{label}: row {index} wins the pointer hit"
        );
        assert!(
            y > 36.0,
            "{label}: row {index} is painted below the toolbar row"
        );
    }
}

#[test]
fn slides_review_menu_3880() {
    let outline = suite("slides/slides-outline.css");
    require_match(
        &outline,
        r"\.slides-review-menu\s*\{[^}]*position:\s*fixed",
        "the menu is viewport-fixed",
    );
    require_match(
        &outline,
        r"\.slides-review-menu\s*\{[^}]*max-height:\s*calc\(100vh - 16px\)",
        "the menu height is clamped to the viewport",
    );
    require_absent(
        &outline,
        r"\.slides-review-menu\s*\{[^}]*top:\s*100%",
        "the menu is no longer top:100% of the clipping toolbar row",
    );
    require_match(
        &outline,
        r"\.slides-review-menu\s*\{[^}]*z-index:\s*var\(--z-popover\)",
        "the menu keeps the popover stacking layer",
    );
    let css = suite("slides/slides.css");
    require_match(
        &css,
        r"\.slides-toolbar \.toolbar-right\s*\{[^}]*overflow-y:\s*hidden",
        "the toolbar right group still clips its vertical overflow",
    );
    let module = suite("slides/modules/28_outline_init.js");
    require_text(
        &module,
        "getBoundingClientRect",
        "the menu is placed from the trigger rect",
    );
    require_text(
        &module,
        "\"resize\"",
        "resize repositions the menu",
    );
    require_text(
        &module,
        "\"scroll\"",
        "toolbar scroll repositions the menu",
    );

    // Review opens as a visible, hit-testable menu at 865 and 1440 px.
    for (width, height) in [(865.0, 800.0), (1440.0, 900.0)] {
        let mut world = ReviewWorld::new(width, height);
        let label = format!("{width}px");
        assert!(world.menu_hidden(), "{label}: collapsed initially");
        world.trigger_click();
        assert!(!world.menu_hidden(), "{label}: menu opened");
        assert!(
            world.aria_expanded(),
            "{label}: aria-expanded is true"
        );
        assert_eq!(
            world.parent_of(world.menu),
            Some(world.shell),
            "{label}: menu is hosted outside the toolbar"
        );
        assert!(
            !world.is_descendant_of(world.menu, world.right),
            "{label}: menu is not inside the clipping toolbar"
        );
        let items = world.menu_items();
        assert_eq!(
            world.active_element,
            items.first().copied(),
            "{label}: first row focused"
        );

        world.layout_menu();
        let Some(box_rect) = world.menu_rect() else {
            assert!(false, "{label}: menu has no rect");
            continue;
        };
        assert!(
            box_rect.left >= 0.0
                && box_rect.top >= 0.0
                && box_rect.right <= width
                && box_rect.bottom <= height,
            "{label}: the whole menu is inside the viewport"
        );
        assert!(
            box_rect.top >= world.trigger_rect().bottom,
            "{label}: the menu starts below the trigger"
        );
        assert!(
            box_rect.intersects(&world.canvas_rect()),
            "{label}: the menu overlaps the editing surface"
        );
        assert!(
            world.node_z(world.menu) > world.node_z(world.canvas),
            "{label}: the menu paints above the editing surface"
        );
        assert_rows_hit(&mut world, &label);
    }

    // Negative control: the old absolute-in-toolbar menu loses every hit.
    let mut old_world = ReviewWorld::new(865.0, 800.0);
    let (wrap, old_menu) = old_world.add_old_menu();
    assert_eq!(
        old_world.parent_of(old_menu),
        Some(wrap),
        "the control menu is nested in the clipping toolbar"
    );
    let clip_bottom = old_world.clip_bottom(old_menu);
    assert!(
        clip_bottom <= 31.0,
        "the toolbar right group clips the control menu below its row (got {clip_bottom})"
    );
    let old_items = old_world.layout_old_menu(old_menu);
    assert_eq!(old_items.len(), 7, "seven control rows");
    let mut misses = 0usize;
    for item in old_items {
        let Some(box_rect) = old_world.node_rect(item) else {
            continue;
        };
        let x = (box_rect.left + box_rect.right) / 2.0;
        let y = (box_rect.top + box_rect.bottom) / 2.0;
        if old_world.hit_test(x, y) != Some(item) {
            misses += 1;
        }
    }
    assert_eq!(
        misses, 7,
        "all seven rows miss the pointer hit in the old nested geometry"
    );

    // Every one of the seven rows dispatches its own review command.
    let mut command_world = ReviewWorld::new(865.0, 800.0);
    for (index, name) in COMMANDS.iter().enumerate() {
        if command_world.menu_hidden() {
            command_world.trigger_click();
        }
        let items = command_world.layout_menu();
        assert_eq!(items.len(), 7, "seven rows for command dispatch");
        command_world.focus_item(index);
        assert_eq!(
            command_world.active_element,
            items.get(index).copied(),
            "row {index} takes keyboard focus"
        );
        command_world.click_item(index);
        assert_eq!(
            command_world.command_count(name),
            1,
            "row {index} dispatched {name}"
        );
        assert!(
            command_world.menu_hidden(),
            "row {index} closed the menu"
        );
        assert_eq!(
            command_world.panels_closed,
            index + 1,
            "row {index} closed open panels"
        );
    }
    assert_eq!(command_world.open_calls.len(), 7);

    // Escape, outside click, focus return and resize keep the menu usable.
    let mut world = ReviewWorld::new(1440.0, 900.0);
    world.trigger_click();
    let items = world.menu_items();
    assert_eq!(
        world.active_element,
        items.first().copied(),
        "first row focused"
    );
    world.menu_keydown("ArrowDown");
    assert_eq!(
        world.active_element,
        items.get(1).copied(),
        "ArrowDown moved focus"
    );
    world.menu_keydown("ArrowUp");
    assert_eq!(
        world.active_element,
        items.first().copied(),
        "ArrowUp moved focus"
    );
    world.menu_keydown("Escape");
    assert!(world.menu_hidden(), "Escape on a row closed the menu");
    assert_eq!(
        world.active_element,
        Some(world.trigger),
        "focus returned to the trigger"
    );

    world.trigger_click();
    assert!(!world.menu_hidden(), "menu reopened");
    world.document_escape();
    assert!(
        world.menu_hidden(),
        "Escape outside the menu closed it"
    );
    assert_eq!(
        world.active_element,
        Some(world.trigger),
        "focus returned from the document Escape"
    );

    world.trigger_click();
    world.canvas_click();
    assert!(
        world.menu_hidden(),
        "outside click closed the menu"
    );

    world.trigger_click();
    world.layout_menu();
    world.resize_to(865.0, 800.0);
    world.layout_menu();
    let Some(box_rect) = world.menu_rect() else {
        assert!(false, "resized menu has no rect");
        return;
    };
    assert!(
        box_rect.right <= 865.0,
        "the resized menu stays inside the viewport"
    );
    assert!(
        box_rect.left >= 8.0,
        "the resized menu keeps the viewport margin"
    );
    assert_rows_hit(&mut world, "after resize");
}
