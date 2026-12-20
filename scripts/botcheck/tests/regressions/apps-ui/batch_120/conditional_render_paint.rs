use super::conditional_render_model::*;
use std::collections::HashMap;

#[test]
fn conditional_render_paints_negative_red_positive_green_and_composes() {
    let mut grid = make_grid(1, 4, 1);
    for (col, value) in [-100, 0, 250, -7].iter().enumerate() {
        set_cell(&mut grid, 0, col as i64, &value.to_string());
    }
    let rules = vec![make_rule(0, 0, 0, 11, "cellValue", "<0", red())];
    let empty = HashMap::new();
    apply_rules(&mut grid, &rules, &empty);
    assert_eq!(bg(&grid, 0, 0), s(RED.0));
    assert_eq!(grid.nodes.get(&(0, 0)).and_then(|n| n.color.clone()), s(RED.1));
    assert_eq!(bg(&grid, 0, 1), None);
    assert_eq!(bg(&grid, 0, 2), None);
    assert_eq!(bg(&grid, 0, 3), s(RED.0));

    let mut grid = make_grid(1, 4, 1);
    for (col, value) in [-100, 0, 250, 7].iter().enumerate() {
        set_cell(&mut grid, 0, col as i64, &value.to_string());
    }
    let rules = vec![make_rule(0, 0, 0, 11, "cellValue", ">0", green())];
    apply_rules(&mut grid, &rules, &empty);
    assert_eq!(bg(&grid, 0, 0), None);
    assert_eq!(bg(&grid, 0, 1), None);
    assert_eq!(bg(&grid, 0, 2), s(GREEN.0));
    assert_eq!(bg(&grid, 0, 3), s(GREEN.0));

    let mut grid = make_grid(1, 12, 1);
    let values = [-500, 200, 0, -30, 900, 0, 45, -12, 300, 0, -75, 600];
    for (col, value) in values.iter().enumerate() {
        set_cell(&mut grid, 0, col as i64, &value.to_string());
    }
    let rules = vec![
        make_rule(0, 0, 0, 11, "cellValue", "<0", red()),
        make_rule(0, 0, 0, 11, "cellValue", ">0", green()),
    ];
    apply_rules(&mut grid, &rules, &empty);
    for (col, value) in values.iter().enumerate() {
        let expected = if *value < 0 {
            s(RED.0)
        } else if *value > 0 {
            s(GREEN.0)
        } else {
            None
        };
        assert_eq!(bg(&grid, 0, col as i64), expected, "col {col}");
    }
}

