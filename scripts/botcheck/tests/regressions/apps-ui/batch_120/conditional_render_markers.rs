use super::conditional_render_model::*;
use std::collections::HashMap;

#[test]
fn conditional_render_validation_and_comment_markers_are_idempotent() {
    let empty_rules: Vec<Rule> = Vec::new();
    let mut validations = HashMap::new();
    validations.insert(
        (0, 0),
        Validation { validation_type: "number".to_string(), ..Validation::default() },
    );
    let mut grid = make_grid(1, 3, 1);
    set_cell(&mut grid, 0, 0, "1");
    set_note(&mut grid, 0, 1, "2", "<note>");
    set_cell(&mut grid, 0, 2, "3");
    apply_rules(&mut grid, &empty_rules, &validations);
    let n0 = match grid.nodes.get(&(0, 0)) {
        Some(node) => node,
        None => {
            assert!(false, "missing cell node 0,0");
            return;
        }
    };
    assert_eq!(n0.dot_count, 1, "validation dot missing");
    let n1 = match grid.nodes.get(&(0, 1)) {
        Some(node) => node,
        None => {
            assert!(false, "missing cell node 0,1");
            return;
        }
    };
    assert_eq!(n1.comment_count, 1, "comment marker missing");
    assert_eq!(n1.dot_count, 0);

    let rules = vec![make_rule(0, 0, 0, 11, "cellValue", "text:contains:<never>", red())];
    apply_rules(&mut grid, &rules, &validations);
    let n0 = match grid.nodes.get(&(0, 0)) {
        Some(node) => node,
        None => return,
    };
    assert_eq!(n0.dot_count, 1);
    assert_eq!(n0.comment_count, 0);
    let n1 = match grid.nodes.get(&(0, 1)) {
        Some(node) => node,
        None => return,
    };
    assert_eq!(n1.comment_count, 1);
    assert_eq!(n1.dot_count, 0);
    assert_eq!(n1.row, Some(0));
    assert_eq!(n1.col, Some(1));
    assert_eq!(n1.title.as_deref(), Some("<note>"));
    apply_rules(&mut grid, &rules, &validations);
    assert_eq!(grid.nodes.get(&(0, 0)).map(|n| n.dot_count), Some(1));
    assert_eq!(grid.nodes.get(&(0, 1)).map(|n| n.comment_count), Some(1));
}

