use super::support::{
    block_at, declaration, numeric_first, px_value, require_match, require_text, spacing_values,
    suite,
};

#[derive(Clone, Debug)]
struct LayoutField {
    name: &'static str,
    tag: &'static str,
    input_type: &'static str,
    height: f64,
}

#[derive(Clone, Debug)]
struct LayoutItem {
    id: &'static str,
    item_count: usize,
    fields: Vec<LayoutField>,
}

fn layout_items(input_height: f64, textarea_height: f64) -> Vec<LayoutItem> {
    let input = |name: &'static str| LayoutField {
        name,
        tag: "input",
        input_type: "text",
        height: input_height,
    };
    let mut rows = LayoutField {
        name: "rows",
        tag: "input",
        input_type: "number",
        height: input_height,
    };
    rows.input_type = "number";
    let cols = LayoutField {
        name: "cols",
        tag: "input",
        input_type: "number",
        height: input_height,
    };
    let file = LayoutField {
        name: "file",
        tag: "input",
        input_type: "file",
        height: input_height,
    };
    let fit = LayoutField {
        name: "fit",
        tag: "select",
        input_type: "select",
        height: input_height,
    };
    vec![
        LayoutItem {
            id: "text-body",
            item_count: 5,
            fields: vec![LayoutField {
                name: "text",
                tag: "textarea",
                input_type: "textarea",
                height: textarea_height,
            }],
        },
        LayoutItem {
            id: "table-grid",
            item_count: 1,
            fields: vec![rows, cols],
        },
        LayoutItem {
            id: "media-upload",
            item_count: 4,
            fields: vec![
                input("url"),
                input("drivePath"),
                file,
                input("alt"),
                fit,
            ],
        },
    ]
}

#[derive(Clone, Debug)]
struct Metrics {
    header_height: f64,
    footer_height: f64,
    footer_padding: f64,
    footer_padding_x: f64,
    footer_gap: f64,
    action_height: f64,
    cats_height: f64,
    side_padding: f64,
    field_gap: f64,
    options_gap: f64,
    card_height: f64,
    grid_gap: f64,
    min_card: f64,
    main_padding_y: f64,
    main_padding_x: f64,
    backdrop_pad: f64,
    label_block: f64,
}

#[derive(Clone, Debug)]
struct Rect {
    name: &'static str,
    height: f64,
    scroll_top: f64,
    visible: f64,
    control_visible: bool,
}

#[derive(Clone, Debug)]
struct Layout {
    dialog_width: f64,
    scrollport: f64,
    max_scroll: f64,
    footer_bottom: f64,
    action_top: f64,
    action_width: f64,
    action_right: f64,
    rects: Vec<Rect>,
}

fn first_spacing(block: &str, prop: &str) -> f64 {
    spacing_values(&declaration(block, prop))
        .first()
        .copied()
        .unwrap_or(0.0)
}

fn second_spacing(block: &str, prop: &str) -> f64 {
    match spacing_values(&declaration(block, prop)).as_slice() {
        [first, second, ..] => *second,
        [only] => *only,
        [] => 0.0,
    }
}

fn px_decl(block: &str, prop: &str, fallback: f64) -> f64 {
    let value = px_value(&declaration(block, prop)).unwrap_or(0.0);
    if value == 0.0 {
        fallback
    } else {
        value
    }
}

fn geometry(item: &LayoutItem, metrics: &Metrics, width: f64, height: f64) -> Layout {
    let dialog_width = 560.0_f64.min(width - metrics.backdrop_pad * 2.0);
    let main_width = dialog_width - metrics.main_padding_x * 2.0;
    let columns = ((main_width + metrics.grid_gap) / (metrics.min_card + metrics.grid_gap))
        .floor()
        .max(1.0);
    let rows = ((item.item_count as f64) / columns).ceil().max(1.0);
    let main_height = metrics.main_padding_y * 2.0
        + rows * metrics.card_height
        + (rows - 1.0) * metrics.grid_gap;
    let fields_height: f64 = item
        .fields
        .iter()
        .map(|field| metrics.label_block + metrics.field_gap + field.height)
        .sum();
    let side_height = metrics.side_padding * 2.0
        + fields_height
        + (item.fields.len().saturating_sub(1) as f64) * metrics.options_gap;
    let body_content = metrics.cats_height + side_height + main_height + 2.0;
    let content_height = metrics.header_height + body_content + metrics.footer_height;
    let dialog_height = content_height.min(height - metrics.backdrop_pad * 2.0);
    let scrollport = dialog_height - metrics.header_height - metrics.footer_height;
    let max_scroll = (body_content - scrollport).max(0.0);
    let footer_bottom = (height - dialog_height) / 2.0 + dialog_height;
    let action_top = footer_bottom - metrics.footer_padding - metrics.action_height;
    let footer_inner = dialog_width - 2.0 - metrics.footer_padding_x * 2.0;
    let action_width = (footer_inner - metrics.footer_gap) / 2.0;
    let action_right = (width + dialog_width) / 2.0 - 1.0 - metrics.footer_padding_x;
    let mut rects = Vec::new();
    let mut cursor = metrics.cats_height + metrics.side_padding;
    for field in &item.fields {
        let field_height = metrics.label_block + metrics.field_gap + field.height;
        let scroll_top = max_scroll.min((cursor - 8.0).max(0.0));
        let visible = (cursor + field_height).min(scroll_top + scrollport) - cursor.max(scroll_top);
        let control_top = cursor + metrics.label_block + metrics.field_gap;
        let control_visible = control_top >= scroll_top - 0.01
            && control_top + field.height <= scroll_top + scrollport + 0.01;
        rects.push(Rect {
            name: field.name,
            height: field.height,
            scroll_top,
            visible,
            control_visible,
        });
        cursor += field_height + metrics.options_gap;
    }
    Layout {
        dialog_width,
        scrollport,
        max_scroll,
        footer_bottom,
        action_top,
        action_width,
        action_right,
        rects,
    }
}

#[test]
fn css_rules_match_the_one_scroll_owner_contract() {
    let css = suite("slides/slides-insert.css");
    let phone = block_at(&css, "@media (max-width: 720px)").unwrap_or_else(|| { assert!(false, "720px block"); unreachable!() });
    let dialog = block_at(&css, ".sl-insert-dialog {").unwrap_or_else(|| { assert!(false, "base dialog"); unreachable!() });
    let options = block_at(&css, ".sl-insert-options {").unwrap_or_else(|| { assert!(false, "base options"); unreachable!() });
    let cats = block_at(&css, ".sl-insert-cats {").unwrap_or_else(|| { assert!(false, "base cats"); unreachable!() });
    let side = block_at(&css, ".sl-insert-side {").unwrap_or_else(|| { assert!(false, "base side"); unreachable!() });
    let input = block_at(&css, ".sl-insert-input {").unwrap_or_else(|| { assert!(false, "base input"); unreachable!() });
    let grid = block_at(&css, ".sl-insert-grid {").unwrap_or_else(|| { assert!(false, "base grid"); unreachable!() });
    let card = block_at(&css, ".sl-insert-card {").unwrap_or_else(|| { assert!(false, "base card"); unreachable!() });

    let mobile_backdrop = block_at(&phone, ".sl-insert-backdrop {").unwrap_or_else(|| { assert!(false, "mobile backdrop"); unreachable!() });
    let mobile_dialog = block_at(&phone, ".sl-insert-dialog {").unwrap_or_else(|| { assert!(false, "mobile dialog"); unreachable!() });
    let mobile_hint = block_at(&phone, ".sl-insert-hint, .sl-insert-preview {").unwrap_or_else(|| { assert!(false, "mobile hint"); unreachable!() });
    let mobile_header = block_at(&phone, ".sl-insert-header {").unwrap_or_else(|| { assert!(false, "mobile header"); unreachable!() });
    let mobile_search = block_at(&phone, ".sl-insert-search, .sl-insert-close {").unwrap_or_else(|| { assert!(false, "mobile search"); unreachable!() });
    let mobile_body = block_at(&phone, ".sl-insert-body {").unwrap_or_else(|| { assert!(false, "mobile body"); unreachable!() });
    let mobile_cats = block_at(&phone, ".sl-insert-cats {").unwrap_or_else(|| { assert!(false, "mobile cats"); unreachable!() });
    let mobile_cat = block_at(&phone, ".sl-insert-cat {").unwrap_or_else(|| { assert!(false, "mobile cat"); unreachable!() });
    let mobile_side = block_at(&phone, ".sl-insert-side {").unwrap_or_else(|| { assert!(false, "mobile side"); unreachable!() });
    let mobile_hidden_side =
        block_at(&phone, ".sl-insert-dialog:not(.sl-insert-has-fields) .sl-insert-side {")
            .unwrap_or_else(|| { assert!(false, "mobile hidden side"); unreachable!() });
    let mobile_main = block_at(&phone, ".sl-insert-main {").unwrap_or_else(|| { assert!(false, "mobile main"); unreachable!() });
    let mobile_grid = block_at(&phone, ".sl-insert-grid {").unwrap_or_else(|| { assert!(false, "mobile grid"); unreachable!() });
    let mobile_field = block_at(&phone, ".sl-insert-field {").unwrap_or_else(|| { assert!(false, "mobile field"); unreachable!() });
    let mobile_label = block_at(&phone, ".sl-insert-field-label {").unwrap_or_else(|| { assert!(false, "mobile label"); unreachable!() });
    let mobile_input =
        block_at(&phone, ".sl-insert-input, .sl-insert-resolve {").unwrap_or_else(|| { assert!(false, "mobile input"); unreachable!() });
    let mobile_textarea =
        block_at(&phone, "textarea.sl-insert-input {").unwrap_or_else(|| { assert!(false, "mobile textarea"); unreachable!() });
    let mobile_footer = block_at(&phone, ".sl-insert-footer {").unwrap_or_else(|| { assert!(false, "mobile footer"); unreachable!() });
    let mobile_status = block_at(&phone, ".sl-insert-status {").unwrap_or_else(|| { assert!(false, "mobile status"); unreachable!() });
    let mobile_actions =
        block_at(&phone, ".sl-insert-cancel, .sl-insert-insert {").unwrap_or_else(|| { assert!(false, "mobile actions"); unreachable!() });

    require_match(&mobile_backdrop, r"padding\s*:\s*8px", "phone gutter");
    require_match(&mobile_dialog, r"width\s*:\s*min\(560px,\s*100%\)", "dialog width capped");
    require_match(&mobile_dialog, r"max-height\s*:\s*calc\(100dvh\s*-\s*16px\)", "dynamic viewport");
    require_match(&mobile_footer, r"env\(safe-area-inset-bottom", "safe area footer");
    require_match(&side, r"display\s*:\s*flex", "desktop side pane visible");

    require_match(&mobile_body, r"overflow-y\s*:\s*auto", "body owns vertical scroll");
    require_match(&mobile_body, r"overflow-x\s*:\s*hidden", "body never scrolls sideways");
    require_match(&mobile_body, r"display\s*:\s*flex", "body stacks panes");
    require_match(&mobile_body, r"flex-direction\s*:\s*column", "body is column");
    require_match(&mobile_body, r"flex\s*:\s*1\s+1\s+auto", "body fills dialog");
    require_match(&mobile_body, r"min-height\s*:\s*0", "body can shrink");
    require_match(&mobile_body, r"overscroll-behavior\s*:\s*contain", "scroll is chained");
    require_match(&dialog, r"overflow\s*:\s*hidden", "dialog shell not second scroller");
    assert!(!super::support::matches(&mobile_dialog, r"overflow-y\s*:\s*(auto|scroll)"), "dialog shell no vertical scroll");
    assert!(!super::support::matches(&mobile_main, r"overflow-y\s*:\s*(auto|scroll)"), "grid not nested scroller");
    assert!(!super::support::matches(&mobile_side, r"overflow-y\s*:\s*(auto|scroll)"), "side not nested scroller");
    require_match(&mobile_main, r"overflow\s*:\s*visible", "grid grows in body scroll");
    require_match(&mobile_side, r"overflow\s*:\s*visible", "side grows in body scroll");
    require_match(&mobile_cats, r"overflow-y\s*:\s*hidden", "cats scroll horizontally only");

    require_match(&mobile_side, r"display\s*:\s*flex", "side displayed on phones");
    assert!(!super::support::matches(&mobile_side, r"display\s*:\s*none"), "side not display none");
    require_match(&mobile_side, r"inline-size\s*:\s*100%", "side spans width");
    require_match(&mobile_side, r"min-inline-size\s*:\s*0", "side may shrink");
    assert_eq!(numeric_first(&declaration(&mobile_side, "order")), Some(2.0));
    assert_eq!(numeric_first(&declaration(&mobile_main, "order")), Some(3.0));
    assert_eq!(numeric_first(&declaration(&mobile_cats, "order")), Some(1.0));
    require_match(&mobile_cats, r"flex-direction\s*:\s*row", "cats become horizontal");
    require_match(&cats, r"display\s*:\s*flex", "base cats flex");
    require_match(&mobile_hint, r"display\s*:\s*none", "hint yields space");
    require_match(&mobile_hidden_side, r"display\s*:\s*none", "empty pane collapses");
    require_text(&phone, ":not(.sl-insert-has-fields)", "pane reappears with fields");

    for block in [
        mobile_input.as_str(),
        mobile_textarea.as_str(),
        mobile_search.as_str(),
        mobile_cat.as_str(),
        mobile_actions.as_str(),
    ] {
        assert!(
            px_value(&declaration(block, "min-height")).unwrap_or(0.0) >= 44.0,
            "44px target"
        );
    }
    require_match(&phone, r"\.sl-insert-close\s*\{\s*width:\s*44px;\s*height:\s*44px;", "close 44x44");
    require_match(&mobile_label, r"white-space\s*:\s*normal", "labels wrap");
    require_match(&mobile_label, r"overflow-wrap\s*:\s*anywhere", "long labels break");
    require_match(&mobile_field, r"min-width\s*:\s*0", "fields may shrink");
    require_match(&input, r"width\s*:\s*100%", "inputs fill field");
    assert!(!super::support::matches(&mobile_label, r"display\s*:\s*none"), "labels not hidden");
    assert!(!super::support::matches(&mobile_input, r"display\s*:\s*none"), "inputs not hidden");

    require_match(&mobile_footer, r"position\s*:\s*sticky", "footer sticky");
    require_match(&mobile_footer, r"bottom\s*:\s*0", "footer bottom");
    require_match(&mobile_footer, r"z-index\s*:\s*2", "footer z-index");
    require_match(&mobile_footer, r"flex\s*:\s*0\s+0\s+auto", "footer natural height");
    require_match(&mobile_footer, r"background\s*:\s*var\(--id-paper\)", "opaque footer");
    require_match(&mobile_footer, r"flex-wrap\s*:\s*wrap", "footer wraps");
    require_match(&mobile_status, r"flex\s*:\s*1\s+1\s+100%", "status own row");
    require_match(&mobile_actions, r"flex\s*:\s*1\s+1\s+0", "actions share row");

    let header_padding = first_spacing(&mobile_header, "padding");
    let header_control = px_decl(&mobile_search, "min-height", 0.0).max(0.0);
    let footer_padding = first_spacing(&mobile_footer, "padding");
    let footer_padding_x = second_spacing(&mobile_footer, "padding");
    let footer_gap = first_spacing(&mobile_footer, "gap");
    let action_height = px_decl(&mobile_footer, "min-height", 0.0).max(px_decl(&mobile_input, "min-height", 44.0));
    let footer_height = footer_padding * 2.0 + 16.0 + footer_gap + action_height;
    let cats_padding = first_spacing(&mobile_cats, "padding");
    let cats_height = cats_padding * 2.0 + px_decl(&mobile_cat, "min-height", 0.0) + 1.0;
    let side_padding = first_spacing(&mobile_side, "padding");
    let field_gap = first_spacing(&mobile_field, "gap");
    let options_gap = first_spacing(&options, "gap");
    let input_height = px_decl(&mobile_input, "min-height", 44.0);
    let textarea_height = px_decl(&mobile_textarea, "min-height", 88.0);
    let card_height = px_decl(&card, "min-height", 92.0);
    let mobile_gap = first_spacing(&mobile_grid, "gap");
    let grid_gap = if mobile_gap != 0.0 {
        mobile_gap
    } else {
        let base_gap = first_spacing(&grid, "gap");
        if base_gap != 0.0 {
            base_gap
        } else {
            8.0
        }
    };
    let main_padding = spacing_values(&declaration(&mobile_main, "padding"));
    let backdrop_pad = first_spacing(&mobile_backdrop, "padding");
    let metrics = Metrics {
        header_height: header_padding * 2.0 + header_control,
        footer_height,
        footer_padding,
        footer_padding_x,
        footer_gap,
        action_height,
        cats_height,
        side_padding,
        field_gap,
        options_gap,
        card_height,
        grid_gap,
        min_card: numeric_first(&declaration(&mobile_grid, "grid-template-columns")).unwrap_or(104.0),
        main_padding_y: main_padding.first().copied().unwrap_or(0.0),
        main_padding_x: main_padding.get(1).copied().unwrap_or(0.0),
        backdrop_pad,
        label_block: 32.0,
    };
    assert!(metrics.grid_gap >= 0.0);

    let items = layout_items(input_height, textarea_height);
    assert_eq!(items[0].fields[0].tag, "textarea");
    assert_eq!(items[0].fields[0].name, "text");
    assert_eq!(items[1].fields[0].name, "rows");
    assert_eq!(items[1].fields[0].input_type, "number");
    assert_eq!(items[1].fields[1].name, "cols");
    assert_eq!(items[1].fields[1].input_type, "number");
    assert!(items[2]
        .fields
        .iter()
        .any(|field| field.name == "file" && field.input_type == "file"));
    assert!(items[2].fields.iter().any(|field| field.name == "alt"));
    let viewports = [
        (360.0, 640.0, true),
        (390.0, 844.0, true),
        (320.0, 568.0, false),
        (360.0, 568.0, false),
        (720.0, 360.0, false),
    ];
    for item in &items {
        for (width, height, _required) in viewports {
            let layout = geometry(item, &metrics, width, height);
            let label = format!("{} {width}x{height}", item.id);
            assert!(layout.scrollport >= 88.0, "{label}: usable scrollport {}", layout.scrollport);
            assert!(layout.dialog_width <= width, "{label}: dialog fits width");
            for rect in &layout.rects {
                assert!(rect.visible > 0.0, "{label}: field {} positive visible", rect.name);
                assert!(rect.control_visible, "{label}: field {} fully visible at scroll {}", rect.name, rect.scroll_top);
                assert!(rect.height >= 44.0, "{label}: field {} keeps target", rect.name);
            }
            assert!(layout.action_top >= 0.0 && layout.action_top + metrics.action_height <= height, "{label}: action inside viewport");
            assert!(layout.action_width >= 44.0, "{label}: action wide enough");
            assert!(layout.action_right <= width && layout.action_right - layout.action_width >= 0.0, "{label}: action on screen");
            assert!(layout.footer_bottom <= height - metrics.backdrop_pad + 0.01, "{label}: footer inside viewport");
            if width == 360.0 && height == 640.0 && (item.id == "text-body" || item.id == "media-upload") {
                assert!(layout.max_scroll > 0.0, "{label}: one body scroll reaches fields");
            }
        }
    }
}

#[test]
fn runtime_structure_keeps_footer_outside_scrolling_body() {
    let dialog = suite("slides/modules/11_insert_dialog.js");
    require_text(&dialog, "body.appendChild(this.cats);", "cats live in scrolling body");
    require_text(&dialog, "body.appendChild(main);", "grid lives in scrolling body");
    require_text(&dialog, "body.appendChild(side);", "options live in scrolling body");
    require_text(&dialog, "dialog.appendChild(header);", "header attached to dialog");
    require_text(&dialog, "dialog.appendChild(body);", "body attached to dialog");
    require_text(&dialog, "dialog.appendChild(footer);", "footer attached to dialog outside body");
    require_text(&dialog, "this.options = this.el(\"div\", \"sl-insert-options\");", "options host exists");
    require_text(&dialog, "this.insertBtn.disabled = true;", "Insert starts disabled");
    let _ = layout_items(44.0, 88.0);
}
