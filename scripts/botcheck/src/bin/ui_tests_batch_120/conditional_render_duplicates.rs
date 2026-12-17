use super::conditional_render_model::*;
use std::collections::HashMap;

#[test]
fn conditional_render_duplicates_color_scale_and_between_behaviour() {
    let empty = HashMap::new();
    let mut grid = make_grid(1, 5, 1);
    for (col, value) in ["A", "B", "A", "C", ""].iter().enumerate() {
        set_cell(&mut grid, 0, col as i64, value);
    }
    let rules = vec![make_rule(0, 0, 0, 4, "duplicates", "countif", green())];
    apply_rules(&mut grid, &rules, &empty);
    assert_eq!(bg(&grid, 0, 0), s(GREEN.0));
    assert_eq!(bg(&grid, 0, 1), None);
    assert_eq!(bg(&grid, 0, 2), s(GREEN.0));
    assert_eq!(bg(&grid, 0, 3), None);
    assert_eq!(bg(&grid, 0, 4), None);

    let mut grid = make_grid(1, 2, 1);
    set_cell(&mut grid, 0, 0, "10");
    set_cell(&mut grid, 0, 1, "-5");
    let rules = vec![make_rule(
        0,
        0,
        0,
        1,
        "colorScale",
        "min:max",
        Some(Style {
            background: s("#fff3cd"),
            color: s("#000000"),
        }),
    )];
    apply_rules(&mut grid, &rules, &empty);
    assert_eq!(bg(&grid, 0, 0), s("#fff3cd"));
    assert_eq!(bg(&grid, 0, 1), s("#fff3cd"));

    let mut grid = make_grid(1, 2, 1);
    set_cell(&mut grid, 0, 0, "3");
    set_cell(&mut grid, 0, 1, "3");
    let rules = vec![
        make_rule(0, 0, 0, 0, "cellValue", "1:5", red()),
        make_rule(0, 0, 1, 1, "cellValue", "between:1:5", green()),
    ];
    apply_rules(&mut grid, &rules, &empty);
    assert_eq!(bg(&grid, 0, 0), None, "'1:5' is silently ignored by evalRule");
    assert_eq!(bg(&grid, 0, 1), s(GREEN.0), "'between:1:5' is the recognised form");
}

