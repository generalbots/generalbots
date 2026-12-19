use std::collections::{HashMap, HashSet};

use regex::Regex;

use super::mini_dom::{Dom, NodeId};
use super::read_repo;

include!("sheet_sort_ui_types.rs");
include!("sheet_sort_ui_model.rs");

#[test]
fn sheet_sort_ui_handle_menu_keyboard_reload_and_partial() -> Result<(), String> {
    let source = read_repo("botui/ui/suite/sheet/js/modules-sheet-advanced/11_sort.js")?;
    assert!(source.contains("function partialSelection(scope, col)"));
    assert!(source.contains("document.addEventListener(\"click\", onHeaderClick, true);"));
    assert!(source.contains("document.addEventListener(\"keydown\", onHeaderKey, true);"));
    assert!(source.contains("if (e.key !== \"Enter\" && e.key !== \" \" && e.key !== \"Spacebar\") return;"));

    let mut env = SheetSortUi::new();
    let host = env.install_grid();
    env.run_timers();
    let selector = ".ss-sort-head[data-col=\"1\"]";
    let head = env.dom.query(env.dom.body, selector).ok_or("sort handle missing")?;
    assert_eq!(env.dom.get_attr(head, "role"), Some("button"));
    assert_eq!(env.dom.get_attr(head, "tabindex"), Some("0"));
    let aria = env.dom.get_attr(head, "aria-label").ok_or("aria-label missing")?;
    assert!(!aria.is_empty());
    assert_eq!(aria, "Sort column B");

    let css = read_repo("botui/ui/suite/sheet/css/04_context_menus.css")?;
    let width_re = Regex::new(r"\.ss-sort-head\s*\{[^}]*width:44px").map_err(|e| e.to_string())?;
    assert!(width_re.is_match(&css));
    assert!(css.contains("@media (pointer:coarse)"));
    assert!(css.contains("min-inline-size:44px"));
    assert!(css.contains("min-block-size:44px"));
    assert!(css.contains(".ss-sort-head:focus-visible"));
    assert!(css.contains("box-shadow:var(--id-focus)"));

    env.click(head);
    let menu = env.dom.query(env.dom.body, ".ss-sort-menu").ok_or("menu did not open")?;
    assert_eq!(env.dom.get_attr(menu, "role"), Some("menu"));
    let menu_text = env.dom.text_content(menu);
    assert!(menu_text.contains("Sort range: A2:C4"));
    let first_button = env.dom.query(menu, "button").ok_or("menu has no button")?;
    assert_eq!(env.dom.active_element, Some(first_button));
    env.close_menu();
    assert!(env.dom.query(env.dom.body, ".ss-sort-menu").is_none());

    let head = env.dom.query(env.dom.body, ".ss-sort-head").ok_or("head missing")?;
    let prevented = env.dispatch_keydown(head, "Enter");
    assert!(env.dom.query(env.dom.body, ".ss-sort-menu").is_some() && prevented);
    env.close_menu();

    let head = env.dom.query(env.dom.body, ".ss-sort-head").ok_or("head missing")?;
    let prevented = env.dispatch_keydown(head, " ");
    assert!(env.dom.query(env.dom.body, ".ss-sort-menu").is_some() && prevented);
    env.close_menu();

    env.dom.remove(host);
    env.install_grid();
    env.refresh_handles();
    let reloaded = env
        .dom
        .query(env.dom.body, ".ss-sort-head")
        .ok_or("reloaded head missing")?;
    assert_ne!(reloaded, head);
    env.click(reloaded);
    assert!(env.dom.query(env.dom.body, ".ss-sort-menu").is_some());
    env.close_menu();

    env.set_range(1, 1, 3, 1);
    let partial_head = env
        .dom
        .query(env.dom.body, ".ss-sort-head[data-col=\"1\"]")
        .ok_or("partial head missing")?;
    env.click(partial_head);
    let menu = env.dom.query(env.dom.body, ".ss-sort-menu").ok_or("partial menu missing")?;
    let text = env.dom.text_content(menu);
    assert!(text.contains("Sort range: A2:C4"));
    assert!(env.dom.query(menu, ".ss-sort-partial").is_some());
    assert!(text.contains("Only the selected rows will move"));
    env.close_menu();
    Ok(())
}
