//! Port of `botui/ui/suite/tests/issue_3790_filter_hidden_values_offline.js`.

use super::support::{read_suite, require_match, require_text};

include!("sheet_filter_model.rs");

#[test]
fn default_pageable_all_values_apply_explicitly() {
    let mut menu = FilterMenu::open(value_list(1..=TOTAL), None);
    assert_eq!(menu.count_selected, TOTAL);
    assert_eq!(menu.count_total, TOTAL);
    assert!(menu.count_text.starts_with("All 1,000 values selected"));
    let boxes = menu.visible_page();
    assert_eq!(boxes.len(), PAGE);
    assert_eq!(menu.page_label(), "Page 1 of 5");
    assert!(menu.previous_disabled());
    assert!(!menu.next_disabled());
    for _ in 0..4 {
        menu.next();
    }
    assert_eq!(menu.page_label(), "Page 5 of 5");
    let last = menu.visible_page();
    assert_eq!(last.len(), PAGE);
    assert_eq!(last[PAGE - 1], value_at(TOTAL));
    assert!(menu.next_disabled());
    menu.previous();
    assert_eq!(menu.page_label(), "Page 4 of 5");
    menu.requests.clear();
    menu.apply();
    let request = match menu.requests.last() {
        Some(value) => value,
        None => {
            assert!(false, "apply request recorded");
            return;
        }
    };
    let values = apply_sends_explicit_values(request);
    assert_eq!(values.len(), TOTAL);
    assert_eq!(values[0], value_at(1));
    assert_eq!(values[TOTAL - 1], value_at(TOTAL));
    assert!(!menu.open, "successful Apply closes the menu");
}

#[test]
fn clearing_visible_boxes_keeps_hidden_selection_explicit() {
    let mut menu = FilterMenu::open(value_list(1..=TOTAL), None);
    menu.clear_visible();
    assert_eq!(menu.count_selected, TOTAL - PAGE);
    assert!(menu.count_text.contains("800 of 1,000 selected"));
    assert!(!menu.apply_disabled);
    menu.requests.clear();
    menu.apply();
    let request = match menu.requests.last() {
        Some(value) => value,
        None => {
            assert!(false, "apply request recorded");
            return;
        }
    };
    let values = apply_sends_explicit_values(request);
    assert_eq!(values.len(), TOTAL - PAGE);
    assert_eq!(values[0], value_at(PAGE + 1));
    assert_eq!(values[TOTAL - PAGE - 1], value_at(TOTAL));
}

#[test]
fn reopening_search_reaches_hidden_values_and_exclusion_applies() {
    let initial: Vec<String> = value_list(PAGE + 1..=TOTAL);
    let mut menu = FilterMenu::open(value_list(1..=TOTAL), Some(&initial));
    assert_eq!(menu.count_selected, TOTAL - PAGE);
    menu.search(&value_at(PAGE + 1));
    assert!(menu.checked(&value_at(PAGE + 1)));
    menu.search(&value_at(900));
    let boxes = menu.visible_page();
    assert_eq!(boxes.len(), 1);
    assert_eq!(boxes[0], value_at(900));
    assert!(menu.checked(&value_at(900)));
    menu.set_checked(&value_at(900), false);
    assert_eq!(menu.count_selected, TOTAL - PAGE - 1);
    menu.requests.clear();
    menu.apply();
    let request = match menu.requests.last() {
        Some(value) => value,
        None => {
            assert!(false, "apply request recorded");
            return;
        }
    };
    let values = apply_sends_explicit_values(request);
    assert_eq!(values.len(), TOTAL - PAGE - 1);
    assert!(!values.iter().any(|value| value == &value_at(900)));
}

#[test]
fn select_none_is_unappliable_and_select_visible_is_page_scoped() {
    let mut menu = FilterMenu::open(value_list(1..=TOTAL), None);
    menu.select_none();
    assert_eq!(menu.count_selected, 0);
    assert!(menu.count_text.contains("0 of 1,000 selected"));
    assert!(menu.apply_disabled);
    assert!(menu.status.contains("at least one value"));
    menu.requests.clear();
    menu.apply();
    assert!(menu.requests.is_empty());

    menu.select_visible();
    assert_eq!(menu.count_selected, PAGE);
    let visible = menu.visible_page();
    assert!(visible.iter().all(|value| menu.checked(value)));

    menu.search(&value_at(TOTAL));
    menu.select_visible();
    assert_eq!(menu.count_selected, 1);
    menu.requests.clear();
    menu.apply();
    let request = match menu.requests.last() {
        Some(value) => value,
        None => {
            assert!(false, "apply request recorded");
            return;
        }
    };
    let values = apply_sends_explicit_values(request);
    assert_eq!(values, vec![value_at(TOTAL)]);
}

#[test]
fn failed_save_keeps_menu_and_retry_works() {
    let mut menu = FilterMenu::open(value_list(1..=TOTAL), None);
    menu.fail_next = true;
    menu.requests.clear();
    menu.apply();
    assert!(menu.open);
    assert_eq!(menu.count_selected, TOTAL);
    assert!(menu.status.contains("Could not save"));
    assert!(!menu.apply_disabled);
    menu.fail_next = false;
    menu.apply();
    assert!(!menu.open);
    assert_eq!(menu.requests.len(), 2);
}

#[test]
fn clear_removes_filter_and_pointer_inside_keeps_menu_open() {
    let existing = vec![value_at(1), value_at(2)];
    let mut menu = FilterMenu::open(value_list(1..=TOTAL), Some(&existing));
    assert_eq!(menu.count_selected, 2);
    menu.requests.clear();
    menu.clear();
    let request = match menu.requests.last() {
        Some(value) => value,
        None => {
            assert!(false, "clear request recorded");
            return;
        }
    };
    assert_eq!(request.url, "/api/sheet/filter/clear");
    assert_eq!(request.body.get("col").and_then(Value::as_u64), Some(0));
    assert!(!menu.open);
    let mut reopened = FilterMenu::open(value_list(1..=TOTAL), None);
    assert_eq!(reopened.count_selected, TOTAL);
    assert!(reopened.count_text.starts_with("All 1,000 values selected"));
    reopened.pointer_down(false);
    assert!(!reopened.open);
    let mut inside = FilterMenu::open(value_list(1..=TOTAL), None);
    inside.pointer_down(true);
    assert!(inside.open);
}

#[test]
fn shipped_filter_menu_contract_matches_the_model() {
    let filter = read_suite("sheet/js/modules-sheet-advanced/17_filter.js");
    require_text(&filter, "function distinctValues(col)", "distinct values");
    require_text(&filter, "method: \"POST\"", "filter POST");
    require_text(&filter, "/api/sheet/filter", "filter endpoint");
    require_text(&filter, "/api/sheet/filter/clear", "filter clear endpoint");
    require_text(&filter, "filter_type: payload.filter_type || \"text\"", "filter type passthrough");
    require_text(&filter, "values: payload.values || []", "explicit list values carried");
    require_text(&filter, "host.open({", "menu host open");
    require_text(&filter, "values: distinctValues(col)", "all values passed to menu");
    require_text(&filter, "persist: persistFilter", "persist callback");
    require_text(&filter, "clear: clearFilter", "clear callback");
    require_match(
        &filter,
        r#"if \(host && typeof host\.contains === "function" && !host\.contains\(e\.target\)\) closeMenu\(\)"#,
        "outside pointerdown closes the menu",
    );

    let menu = read_suite("sheet/js/modules-sheet-advanced/17a_filter_menu.js");
    require_text(&menu, "const PAGE_SIZE = 200;", "page size");
    require_text(&menu, "function selectionFor(values, current)", "explicit selection");
    require_text(&menu, "countEl.dataset.selected = String(chosen);", "selected count");
    require_text(&menu, "countEl.dataset.total = String(total);", "total count");
    require_text(&menu, "\"All {total} values selected\"", "all-values copy");
    require_text(&menu, "\"{selected} of {total} selected\"", "partial copy");
    require_text(&menu, "applyBtn.disabled = chosen === 0;", "zero selection disables apply");
    require_text(&menu, "\"Select at least one value to apply.\"", "empty hint");
    require_text(&menu, "ctx.persist(ctx.col, { filter_type: \"list\", values: chosen })", "explicit apply payload");
    require_text(&menu, "\"Could not save the filter. Your selection was kept.\"", "failure copy");
    require_text(&menu, "noneBtn.addEventListener(\"click\", function () {\n      selected.clear();", "select none");
    require_text(&menu, "selected.clear();\n      view.values.forEach(function (value) { selected.add(value); });", "select visible page only");
    require_text(&menu, "if (!chosen.length) return;", "empty apply guard");
    require_text(&menu, "ctx.clear(ctx.col)", "clear callback");
    require_match(&menu, r"selected\.has\(value\)", "checkbox state from selection");
    require_match(&menu, r"(?s)clearBtn.*?closeMenu\(\);", "clear closes menu");
}
