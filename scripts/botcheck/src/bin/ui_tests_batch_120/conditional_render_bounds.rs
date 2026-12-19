use super::conditional_render_model::*;
use std::collections::HashMap;

#[test]
fn conditional_render_respects_bounds_visible_window_and_operators() {
    let empty = HashMap::new();
    let mut grid = make_grid(6, 8, 6);
    for r in 0..6 {
        for c in 0..8 {
            set_cell(&mut grid, r, c, "1");
        }
    }
    let rules = vec![make_rule(1, 4, 2, 4, "cellValue", ">0", red())];
    apply_rules(&mut grid, &rules, &empty);
    for r in 0..6 {
        for c in 0..8 {
            let expected = if (1..=4).contains(&r) && (2..=4).contains(&c) {
                s(RED.0)
            } else {
                None
            };
            assert_eq!(bg(&grid, r, c), expected, "cell {r},{c}");
        }
    }

    let mut grid = make_grid(6, 1, 3);
    for r in 0..6 {
        set_cell(&mut grid, r, 0, "1");
    }
    let rules = vec![make_rule(0, 99, 0, 0, "cellValue", ">0", green())];
    apply_rules(&mut grid, &rules, &empty);
    assert_eq!(bg(&grid, 0, 0), s(GREEN.0));
    assert_eq!(bg(&grid, 2, 0), s(GREEN.0));
    assert_eq!(bg(&grid, 3, 0), None);
    assert_eq!(bg(&grid, 5, 0), None);

    let cases = [
        (5, ">=5", true),
        (-10, "<=-10", true),
        (4, "<>5", true),
        (7, "=7", true),
        (9, ">3", true),
        (2, ">3", false),
    ];
    let mut grid = make_grid(1, 6, 1);
    let mut rules = Vec::new();
    for (col, (value, cond, _)) in cases.iter().enumerate() {
        set_cell(&mut grid, 0, col as i64, &value.to_string());
        rules.push(make_rule(
            0,
            0,
            col as i64,
            col as i64,
            "cellValue",
            *cond,
            red(),
        ));
    }
    apply_rules(&mut grid, &rules, &empty);
    for (col, (_, _, hit)) in cases.iter().enumerate() {
        let expected = if *hit { s(RED.0) } else { None };
        assert_eq!(bg(&grid, 0, col as i64), expected);
    }

    let mut grid = make_grid(1, 4, 1);
    let texts = ["Hello World", "Worldly", "Say world", "Worldly"];
    for (col, value) in texts.iter().enumerate() {
        set_cell(&mut grid, 0, col as i64, value);
    }
    let rules = vec![
        make_rule(0, 0, 0, 0, "cellValue", "text:contains:WORLD", red()),
        make_rule(0, 0, 1, 1, "cellValue", "text:startswith:wor", red()),
        make_rule(0, 0, 2, 2, "cellValue", "text:endswith:WORLD", red()),
        make_rule(0, 0, 3, 3, "cellValue", "text:contains:xyz", red()),
    ];
    apply_rules(&mut grid, &rules, &empty);
    assert_eq!(bg(&grid, 0, 0), s(RED.0));
    assert_eq!(bg(&grid, 0, 1), s(RED.0));
    assert_eq!(bg(&grid, 0, 2), s(RED.0));
    assert_eq!(bg(&grid, 0, 3), None);
}

