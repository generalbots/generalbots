use super::*;

#[test]
fn thumb_window_visible_range_and_bounded_rail() {
    let range = visible_range(0.0, 480.0, 120, 96.0, 2);
    assert_eq!((range.start, range.end), (0, 9));
    let deep = visible_range(96.0 * 60.0, 480.0, 120, 96.0, 2);
    assert_eq!((deep.start, deep.end), (58, 67));
    let empty = visible_range(0.0, 480.0, 0, 96.0, 2);
    assert_eq!(empty.count, 0);

    let mut world = World::new();
    let nodes = world.fixture("rail", 120);
    assert!(world.ensure("rail", rail_config(), nodes));
    assert!(world.active("rail"));
    assert!(!world.active("other-host"));
    let mounted = world.mounted_count("rail");
    assert!(mounted > 0 && mounted <= 12, "mounted={mounted}");
    assert_eq!(world.nodes("rail", ".sl-thumb").len(), 120);
    let state = world.state_attr("rail");
    assert_eq!(state.map(|s| s.total_attr), Some(120));
    assert_eq!(state.map(|s| (s.before_spacer, s.after_spacer)), Some((true, true)));
}

#[test]
fn thumb_window_jump_reconcile_update_and_htmx_swap() {
    let mut world = World::new();
    let nodes = world.fixture("rail", 120);
    assert!(world.ensure("rail", rail_config(), nodes));
    let jumped = world.scroll_to_index("rail", 100);
    match jumped {
        Some((index, scroll_top, start, end)) => {
            assert_eq!(index, 100);
            assert_eq!(scroll_top, 9408);
            assert!(start <= 100 && end > 100);
        }
        None => assert!(false, "rail should be scrollable"),
    }
    let indexes = world.mounted_indexes("rail");
    assert!(indexes.contains(&100));
    assert!(world.mounted_count("rail") <= 12);

    // Reconcile after a fresh render with one edited preview.
    let before = world.nodes("rail", ".sl-thumb");
    let fresh: Vec<Node> = (0..120)
        .map(|index| {
            let preview = if index == 55 {
                "edited-preview-55".to_string()
            } else {
                format!("preview-{index}")
            };
            world.thumb(index, &preview)
        })
        .collect();
    let result = world.reconcile("rail", fresh);
    assert!(result.start <= result.end);
    assert_eq!(result.reused, 119);
    assert_eq!(result.replaced, 1);
    assert_eq!(result.added, 0);
    assert_eq!(result.removed, 0);
    let after = world.nodes("rail", ".sl-thumb");
    assert_eq!(after.len(), 120);
    assert_eq!(after[54].id, before[54].id);
    assert_ne!(after[55].id, before[55].id);
    assert_eq!(after[55].preview, "edited-preview-55");
    assert!(world.mounted_count("rail") <= 12);

    // Update of an identical preview does not touch the record node.
    let mut update_world = World::new();
    let update_nodes = update_world.fixture("rail", 120);
    assert!(update_world.ensure("rail", rail_config(), update_nodes));
    let node55 = update_world.nodes("rail", ".sl-thumb")[55].clone();
    let fresh55 = update_world.thumb(55, "preview-55");
    let (changed, reused) = update_world.update("rail", 55, fresh55);
    assert!(!changed);
    assert!(reused);
    assert_eq!(
        update_world.nodes("rail", ".sl-thumb")[55].id,
        node55.id
    );

    // HTMX swap reconciles the fresh render instead of re-mounting old nodes.
    let mut swap_world = World::new();
    let nodes = swap_world.fixture("rail", 120);
    assert!(swap_world.ensure("rail", rail_config(), nodes));
    let before_swap = swap_world.nodes("rail", ".sl-thumb");
    let fresh_swap: Vec<Node> = (0..120)
        .map(|index| {
            let preview = if index == 55 {
                "edited-preview-55".to_string()
            } else {
                format!("preview-{index}")
            };
            swap_world.thumb(index, &preview)
        })
        .collect();
    swap_world.reconcile("rail", fresh_swap);
    let state = swap_world.state_attr("rail");
    assert!(state.map(|s| s.active).unwrap_or(false));
    assert_eq!(state.map(|s| s.records.len()), Some(120));
    let after_swap = swap_world.nodes("rail", ".sl-thumb");
    assert_eq!(after_swap[54].id, before_swap[54].id);
    assert_ne!(after_swap[55].id, before_swap[55].id);
    assert_eq!(after_swap[55].preview, "edited-preview-55");
    assert!(swap_world.mounted_count("rail") <= 12);
}

#[test]
fn thumb_window_sorter_shares_bounded_window() {
    let mut world = World::new();
    let nodes = world.fixture("grid", 120);
    let config = Config {
        selector: ".sl-sorter-item".to_string(),
        threshold: 100,
        overscan: 2,
        item_height: 160.0,
        viewport: 480.0,
    };
    assert!(world.ensure("grid", config, nodes));
    let mounted = world.mounted_count("grid");
    assert!(mounted > 0 && mounted <= 8, "sorter mounted={mounted}");
    assert_eq!(world.nodes("grid", ".sl-sorter-item").len(), 120);
    match world.scroll_to_index("grid", 100) {
        Some((_, _, start, end)) => assert!(start <= 100 && end > 100),
        None => assert!(false, "sorter should scroll to requested slide"),
    }
}
