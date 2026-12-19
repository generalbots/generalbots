use super::diagram_model::{add_node, create, demote, promote, remove_node, Uid};

#[test]
fn add_remove_promote_demote_reflow() {
    let mut uid = Uid::new();
    uid.reset();
    let mut diagram = create("process", Some(3), &mut uid);
    assert!(add_node(&mut diagram, &mut uid).is_some(), "addNode failed");
    assert_eq!(diagram.nodes.len(), 4);
    assert_eq!(diagram.connectors.len(), 3);
    let first_id = diagram.nodes[0].id.clone();
    assert!(remove_node(&mut diagram, &first_id, &mut uid), "removeNode failed");
    assert_eq!(diagram.nodes.len(), 3);
    assert_eq!(diagram.connectors.len(), 2);
    assert!(!remove_node(&mut diagram, "__missing__", &mut uid), "unknown id removed");

    uid.reset();
    let mut flat = create("process", Some(3), &mut uid);
    let before = flat.nodes[1].id.clone();
    assert!(promote(&mut flat, &before, &mut uid), "flat promote failed");
    assert_eq!(flat.nodes[0].id, before, "promote did not reorder");
    assert!(demote(&mut flat, &before, &mut uid), "flat demote failed");
    assert_eq!(flat.nodes[1].id, before, "demote did not restore order");

    uid.reset();
    let mut tree = create("org", Some(3), &mut uid);
    let child_id = tree.nodes[1].id.clone();
    let old_level = tree.nodes[1].level;
    assert!(demote(&mut tree, &child_id, &mut uid), "tree demote failed");
    let child = tree.nodes.iter().find(|n| n.id == child_id);
    let child_level = match child {
        Some(node) => node.level,
        None => old_level,
    };
    assert!(child_level > old_level, "tree demote did not lower level");
    assert!(promote(&mut tree, &child_id, &mut uid), "tree promote failed");
    let child = tree.nodes.iter().find(|n| n.id == child_id);
    let promoted_level = match child {
        Some(node) => node.level,
        None => child_level,
    };
    assert!(promoted_level <= old_level, "tree promote did not raise level");
}
