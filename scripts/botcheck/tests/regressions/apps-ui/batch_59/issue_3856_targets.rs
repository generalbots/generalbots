use crate::apps_ui::batch_59::folder_root::css_model::{
    border_px, box_sides, collect_rules, computed_style, css_px, declarations_of, task_geometry,
    token_map, Elem,
};
use crate::apps_ui::batch_59::folder_root::support::{between, regex, require_text, strip_comments, suite};

#[test]
fn status_panel_css_defines_phone_targets_and_keeps_desktop_compact() {
    let panel_css = suite("project/project-status-panel.css");
    require_text(&panel_css, "@media (max-width: 768px) {", "phone media query");
    require_text(&panel_css, "min-width: 0;", "panel shrinkable width");
    require_text(&panel_css, "max-height: min(50vh, 420px);", "panel scroll cap");
    require_text(&panel_css, "overflow-y: auto;", "panel scroll owner");
    require_text(
        &panel_css,
        "grid-template-columns: minmax(0, 1fr);",
        "single shrinkable grid column",
    );
    let phone_task = between(
        &panel_css,
        ".project-status-panel .project-status-task {",
        ".project-status-panel .project-status-list { gap: 0; }",
    );
    require_text(&phone_task, "display: flex;", "task is flex target");
    require_text(&phone_task, "box-sizing: border-box;", "task border-box sizing");
    require_text(&phone_task, "max-width: 100%;", "task capped to panel");
    require_text(&phone_task, "min-height: 44px;", "task 44px height");
    require_text(&phone_task, "min-block-size: 44px;", "task 44px block size");
    require_text(&phone_task, "padding: var(--id-space-2);", "task real padding");
    require_text(&phone_task, "overflow-wrap: anywhere;", "task wrapping");
    require_text(&phone_task, "white-space: normal;", "task wrapping normal");
    let base_task = between(
        &panel_css,
        ".project-status-task {",
        ".project-status-task:hover",
    );
    require_text(&base_task, "padding: 0;", "desktop task stays compact");

    let tokens = token_map();
    assert_eq!(tokens.get("--id-space-2").map(String::as_str), Some("8px"));
    assert_eq!(tokens.get("--id-space-3").map(String::as_str), Some("12px"));
}

#[test]
fn phone_390_panel_stays_inside_frame_and_scrolls() {
    let source = strip_comments(&format!(
        "{}\n{}",
        suite("project/project-status-panel.css"),
        suite("project/project-mobile.css")
    ));
    let tokens = token_map();
    let panel = Elem::new("section", &["project-status-panel"]);
    let grid = Elem::new("div", &["project-status-grid"]);
    let task = Elem::new("button", &["project-status-task"]);
    let width = 390.0;
    let panel_style = computed_style(&panel, &[], &source, width, &tokens);

    assert_eq!(
        panel_style.get("min-width").map(String::as_str),
        Some("0"),
        "panel cannot grow past frame"
    );
    let margin = box_sides(panel_style.get("margin").map(String::as_str).unwrap_or("0"));
    let padding = box_sides(panel_style.get("padding").map(String::as_str).unwrap_or("0"));
    let outer_width = width - css_px(&margin.left) - css_px(&margin.right);
    let content_width = outer_width
        - css_px(&padding.left)
        - css_px(&padding.right)
        - border_px(&panel_style) * 2.0;
    assert!(
        outer_width > 0.0 && content_width >= 180.0,
        "panel content is {content_width}px"
    );
    let right = css_px(&margin.left) + outer_width;
    assert!(right <= width + 0.5, "panel right edge {right} exceeds {width}");

    let grid_style = computed_style(&grid, &[&panel], &source, width, &tokens);
    let columns = grid_style
        .get("grid-template-columns")
        .map(String::as_str)
        .unwrap_or("");
    assert!(
        regex(r"minmax\(0(px)?,\s*1fr\)").is_match(columns),
        "grid columns: {columns}"
    );
    assert_eq!(
        panel_style.get("overflow-y").map(String::as_str),
        Some("auto"),
        "panel has scroll owner"
    );
    assert!(
        panel_style
            .get("max-height")
            .map(|value| value.contains("50vh"))
            .unwrap_or(false),
        "panel max-height caps viewport"
    );

    let task_style = computed_style(&task, &[&panel], &source, width, &tokens);
    let (pad_block, block_size) = task_geometry(&task_style);
    let pads = box_sides(task_style.get("padding").map(String::as_str).unwrap_or("0"));
    assert!(block_size >= 44.0, "task is {block_size}px tall");
    assert!(pad_block >= 8.0, "task has {pad_block}px vertical padding");
    assert!(
        css_px(&pads.left) + css_px(&pads.right) >= 4.0,
        "task has inline padding"
    );
    assert_eq!(
        task_style.get("display").map(String::as_str),
        Some("flex"),
        "task flex target"
    );
    assert_eq!(
        task_style.get("overflow-wrap").map(String::as_str),
        Some("anywhere"),
        "task can wrap"
    );
    assert_eq!(
        task_style.get("max-width").map(String::as_str),
        Some("100%"),
        "task capped to panel"
    );
    let task_width = css_px(task_style.get("width").map(String::as_str).unwrap_or("0"));
    assert!(!(task_width > content_width), "task wider than panel content");

    let mut rules = Vec::new();
    collect_rules(&source, width, &mut rules);
    let action_selectors = [
        ".project-status-panel .project-blockers-chat",
        ".project-status-panel .project-complete-actions .btn-primary",
        ".project-status-panel .project-complete-actions .btn-secondary",
    ];
    let actions = rules
        .iter()
        .find(|rule| {
            rule.selectors
                .iter()
                .any(|selector| selector == ".project-status-panel .project-blockers-chat")
        })
        .unwrap_or_else(|| { assert!(false, "blocker Chat action has no phone rule"); unreachable!() });
    for selector in action_selectors {
        assert!(
            actions.selectors.iter().any(|item| item == selector),
            "action selector missing: {selector}"
        );
    }
    let declarations = declarations_of(actions);
    assert!(
        css_px(declarations.get("min-block-size").map(String::as_str).unwrap_or("0")) >= 44.0,
        "action block floor below 44px"
    );
    assert!(
        css_px(declarations.get("min-height").map(String::as_str).unwrap_or("0")) >= 44.0,
        "action height floor below 44px"
    );

    let desktop_style = computed_style(&task, &[&panel], &source, 1024.0, &tokens);
    assert!(
        !desktop_style.contains_key("min-height") && !desktop_style.contains_key("min-block-size"),
        "desktop gained a minimum height"
    );
    assert_eq!(
        css_px(desktop_style.get("padding").map(String::as_str).unwrap_or("0")),
        0.0,
        "desktop padding unchanged"
    );
}
