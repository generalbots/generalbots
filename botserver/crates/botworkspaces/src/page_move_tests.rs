//! Tree-move math for #3550. These pin the sibling ordering, the cycle guard
//! used during a drag, and the fact that a move only ever produces parent and
//! position updates — never a content write that could clobber block edits.
use super::*;

fn id(n: u8) -> Uuid {
    Uuid::from_u128(u128::from(n))
}

fn row(page_id: Uuid, parent_id: Option<Uuid>, position: i32) -> DbWorkspacePage {
    let now = Utc::now();
    DbWorkspacePage {
        id: page_id,
        workspace_id: Uuid::nil(),
        parent_id,
        title: format!("Page {page_id}"),
        icon_type: None,
        icon_value: None,
        cover_image: None,
        content: serde_json::json!([]),
        properties: serde_json::json!({}),
        is_template: false,
        template_id: None,
        is_public: false,
        public_edit: false,
        position,
        created_by: Uuid::nil(),
        last_edited_by: Some(Uuid::nil()),
        created_at: now,
        updated_at: now,
    }
}

/// root(1) -> child(2) -> grandchild(3); sibling(4) also under root.
fn tree_rows() -> Vec<DbWorkspacePage> {
    vec![
        row(id(1), None, 0),
        row(id(2), Some(id(1)), 0),
        row(id(3), Some(id(2)), 0),
        row(id(4), Some(id(1)), 1),
    ]
}

#[test]
fn siblings_are_sorted_by_position_and_exclude_the_moved_page() {
    let rows = vec![
        row(id(1), None, 2),
        row(id(2), None, 0),
        row(id(3), None, 1),
        row(id(4), Some(id(9)), 0),
    ];

    assert_eq!(sibling_ids(&rows, None, None), vec![id(2), id(3), id(1)]);
    assert_eq!(sibling_ids(&rows, None, Some(id(3))), vec![id(2), id(1)]);
    assert_eq!(sibling_ids(&rows, Some(id(9)), None), vec![id(4)]);
    assert!(sibling_ids(&rows, Some(id(8)), None).is_empty());
}

#[test]
fn a_move_appends_when_no_index_is_given() {
    let order = order_after_move(&[id(2), id(3)], id(4), None);

    assert_eq!(order, vec![id(2), id(3), id(4)]);
}

#[test]
fn a_move_clamps_an_index_past_the_end() {
    let order = order_after_move(&[id(2), id(3)], id(4), Some(99));

    assert_eq!(order, vec![id(2), id(3), id(4)]);
}

#[test]
fn a_move_inserts_at_the_requested_index() {
    let order = order_after_move(&[id(2), id(3)], id(4), Some(0));

    assert_eq!(order, vec![id(4), id(2), id(3)]);
}

#[test]
fn moving_a_page_to_its_own_index_is_stable() {
    let current = vec![id(2), id(3), id(4)];

    assert_eq!(order_after_move(&current, id(3), Some(1)), current);
}

#[test]
fn dropping_past_a_later_sibling_accounts_for_the_removed_slot() {
    let current = vec![id(1), id(2), id(3)];

    assert_eq!(
        order_after_move(&current, id(1), Some(2)),
        vec![id(2), id(1), id(3)]
    );
    assert_eq!(
        order_after_move(&current, id(1), Some(3)),
        vec![id(2), id(3), id(1)]
    );
    assert_eq!(
        order_after_move(&current, id(3), Some(1)),
        vec![id(1), id(3), id(2)]
    );
}

#[test]
fn a_cross_parent_drop_uses_the_destination_index_directly() {
    let destination = vec![id(4), id(5)];

    assert_eq!(
        order_after_move(&destination, id(1), Some(1)),
        vec![id(4), id(1), id(5)]
    );
}

#[test]
fn a_stale_expected_placement_is_detected() {
    let current = PagePlacement {
        parent_id: Some(id(1)),
        position: 2,
    };

    assert!(!placement_is_stale(None, current));
    assert!(!placement_is_stale(Some(current), current));
    assert!(placement_is_stale(
        Some(PagePlacement {
            parent_id: Some(id(1)),
            position: 3,
        }),
        current
    ));
    assert!(placement_is_stale(
        Some(PagePlacement {
            parent_id: None,
            position: 2,
        }),
        current
    ));
}

#[test]
fn updates_are_contiguous_and_only_carry_placement() {
    let updates = placement_updates(&[id(2), id(1), id(3)], Some(id(7)));

    assert_eq!(updates.len(), 3);
    for (index, update) in updates.iter().enumerate() {
        assert_eq!(update.parent_id, Some(id(7)));
        assert_eq!(update.position, index as i32);
    }
    assert_eq!(updates[1].page_id, id(1));
}

#[test]
fn a_page_cannot_be_moved_into_itself() {
    let parents = parent_index(&tree_rows());

    assert_eq!(
        can_move_page_in_tree(id(2), Some(id(2)), &parents),
        Err(PageMoveError::SelfParent)
    );
}

#[test]
fn a_page_cannot_be_moved_into_its_own_descendant() {
    let parents = parent_index(&tree_rows());

    assert_eq!(
        can_move_page_in_tree(id(1), Some(id(3)), &parents),
        Err(PageMoveError::IntoDescendant)
    );
}

#[test]
fn valid_moves_and_root_moves_are_allowed() {
    let parents = parent_index(&tree_rows());

    assert!(can_move_page_in_tree(id(3), Some(id(4)), &parents).is_ok());
    assert!(can_move_page_in_tree(id(3), None, &parents).is_ok());
}

#[test]
fn a_vanished_destination_is_a_conflict() {
    let parents = parent_index(&tree_rows());

    assert_eq!(
        can_move_page_in_tree(id(2), Some(id(9)), &parents),
        Err(PageMoveError::ParentMissing)
    );
}

#[test]
fn a_corrupt_parent_cycle_terminates() {
    let parents = HashMap::from([(id(1), Some(id(2))), (id(2), Some(id(1)))]);

    assert!(!is_descendant_in_tree(id(1), id(8), &parents));
    assert!(can_move_page_in_tree(id(1), Some(id(3)), &parents).is_err());
}
