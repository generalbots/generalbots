use super::conditional_render_model::*;
use std::collections::HashMap;

#[test]
fn conditional_render_is_deterministic_wire_edits_and_noop() {
    let empty = HashMap::new();
    let mut grid = make_grid(2, 3, 2);
    for r in 0..2 {
        for c in 0..3 {
            set_cell(&mut grid, r, c, if c == 1 { "5" } else { "-1" });
        }
    }
    let rules = vec![make_rule(0, 1, 0, 2, "cellValue", "<0", red())];
    apply_rules(&mut grid, &rules, &empty);
    let first = snapshot(&grid);
    clear_styles(&mut grid);
    apply_rules(&mut grid, &rules, &empty);
    assert_eq!(snapshot(&grid), first);

    let mut grid = make_grid(1, 2, 1);
    set_cell(&mut grid, 0, 0, "-5");
    set_cell(&mut grid, 0, 1, "5");
    let rules = vec![
        make_rule(0, 0, 0, 11, "cellValue", "<0", red()),
        make_rule(0, 0, 0, 11, "cellValue", ">0", green()),
    ];
    let mut wrapped = false;
    let mut wrap_count = 0usize;
    if !wrapped {
        wrapped = true;
        wrap_count += 1;
    }
    apply_rules(&mut grid, &rules, &empty);
    assert_eq!(grid.render_count, 0);
    assert_eq!(bg(&grid, 0, 0), s(RED.0));
    assert_eq!(bg(&grid, 0, 1), s(GREEN.0));
    clear_styles(&mut grid);
    grid.render_count += 1;
    apply_rules(&mut grid, &rules, &empty);
    assert_eq!(grid.render_count, 1);
    assert_eq!(bg(&grid, 0, 0), s(RED.0));
    if !wrapped {
        wrap_count += 1;
    }
    apply_rules(&mut grid, &rules, &empty);
    clear_styles(&mut grid);
    grid.render_count += 1;
    apply_rules(&mut grid, &rules, &empty);
    assert_eq!(grid.render_count, 2, "render must not be wrapped twice");
    assert_eq!(wrap_count, 1);
    assert_eq!(bg(&grid, 0, 0), s(RED.0));

    let mut grid = make_grid(1, 1, 1);
    set_cell(&mut grid, 0, 0, "-5");
    let mut live = vec![make_rule(0, 0, 0, 11, "cellValue", "<0", red())];
    apply_rules(&mut grid, &live, &empty);
    assert_eq!(bg(&grid, 0, 0), s(RED.0));
    live[0].condition = ">0".to_string();
    live[0].style = green();
    clear_styles(&mut grid);
    apply_rules(&mut grid, &live, &empty);
    assert_eq!(bg(&grid, 0, 0), None);
    set_cell(&mut grid, 0, 0, "5");
    apply_rules(&mut grid, &live, &empty);
    assert_eq!(bg(&grid, 0, 0), s(GREEN.0));
    live.clear();
    clear_styles(&mut grid);
    apply_rules(&mut grid, &live, &empty);
    assert_eq!(bg(&grid, 0, 0), None);

    let mut grid = make_grid(1, 1, 1);
    set_cell(&mut grid, 0, 0, "5");
    apply_rules(&mut grid, &[], &empty);
    assert_eq!(bg(&grid, 0, 0), None);
    apply_rules(&mut grid, &[], &empty);
    assert_eq!(bg(&grid, 0, 0), None);
    apply_rules(&mut grid, &[], &empty);
    assert_eq!(bg(&grid, 0, 0), None);
}
