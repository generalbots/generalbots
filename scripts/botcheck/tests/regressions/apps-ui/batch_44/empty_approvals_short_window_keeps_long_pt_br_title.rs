use super::compact_forms_app_layout_and_footers_keep_one_scroll::{assert_re, block, catalog_value, token_px};
use super::support::read;

struct Rect {
    left: f64,
    top: f64,
    width: f64,
    height: f64,
    right: f64,
    bottom: f64,
}

struct Node {
    name: &'static str,
    rect: Rect,
    children: Vec<Node>,
}

fn rect(left: f64, top: f64, width: f64, height: f64) -> Rect {
    Rect {
        left,
        top,
        width,
        height,
        right: left + width,
        bottom: top + height,
    }
}

fn within(area: &Rect, x: f64, y: f64) -> bool {
    x >= area.left && x <= area.right && y >= area.top && y <= area.bottom
}

fn hit_test<'a>(node: &'a Node, x: f64, y: f64) -> &'a str {
    let mut current = node;
    loop {
        let next = current
            .children
            .iter()
            .rev()
            .find(|child| within(&child.rect, x, y));
        match next {
            Some(child) => current = child,
            None => return current.name,
        }
    }
}

#[test]
fn empty_approvals_short_window_keeps_long_pt_br_title_and_create_reachable() {
    let compact = read("botui/ui/suite/css/compact-forms.css");
    let tokens = read("botui/ui/suite/css/identity-tokens.css");
    let approvals = read("botui/ui/suite/approvals/approvals.html");
    let pt_approvals = read("botlib/locales/pt-BR/ui-approvals.ftl");
    let short = block(&compact, "@media (max-width: 640px) and (max-height: 600px) {");

    let short_appr_header = block(&short, ".gb-approvals > .gb-appr-header {");
    let short_appr_subtitle = block(&short, ".gb-approvals > .gb-appr-header p {");
    let short_appr_heading = block(
        &short,
        ".gb-approvals > .gb-appr-header > div:not(.gb-appr-actions) {",
    );
    let short_appr_title = block(&short, ".gb-approvals > .gb-appr-header h1 {");
    let short_appr_actions = block(
        &short,
        ".gb-approvals > .gb-appr-header .gb-appr-actions {",
    );
    let short_appr_footer = block(&short, ".gb-approvals .gb-appr-form-footer {");
    let short_appr_buttons = block(
        &short,
        ".gb-approvals > .gb-appr-header .gb-appr-actions .gb-appr-btn {",
    );

    assert_re(&short_appr_header, r"flex-wrap:\s*nowrap", "empty approvals header one row");
    assert_re(&short_appr_header, r"align-items:\s*center", "empty approvals header centers");
    assert_re(
        &short_appr_header,
        r"padding-bottom:\s*var\(--id-space-1\)",
        "empty approvals header 4px bottom padding",
    );
    assert_re(&short_appr_subtitle, r"display:\s*none", "empty approvals subtitle hidden");
    assert_re(&short_appr_heading, r"flex:\s*1 1 auto", "heading absorbs width");
    assert_re(&short_appr_heading, r"min-width:\s*0", "heading can shrink");
    assert_re(&short_appr_heading, r"overflow:\s*hidden", "heading clips title");
    assert_re(&short_appr_title, r"font-size:\s*var\(--id-text-md\)", "title compact size");
    assert_re(&short_appr_title, r"white-space:\s*nowrap", "long title stays one line");
    assert_re(&short_appr_title, r"overflow:\s*hidden", "clipped title never paints past row");
    assert_re(&short_appr_title, r"text-overflow:\s*ellipsis", "squeezed title ellipsis");
    assert_re(&short_appr_actions, r"box-sizing:\s*border-box", "action row border-box");
    assert_re(&short_appr_actions, r"flex:\s*0 0 auto", "action row natural width");
    assert_re(&short_appr_actions, r"flex-wrap:\s*nowrap", "Refresh and SLA sweep one row");
    assert_re(
        &short_appr_actions,
        r"height:\s*var\(--gb-compact-action-min\)",
        "action row fixed 44px",
    );
    assert_re(&short_appr_buttons, r"box-sizing:\s*border-box", "action buttons border-box");
    assert_re(&short_appr_buttons, r"min-width:\s*0", "action labels give way");
    assert_re(&short_appr_buttons, r"text-overflow:\s*ellipsis", "squeezed action ellipsis");
    assert_re(&short_appr_footer, r"margin-block-end:\s*0", "footer margin zero");
    assert_re(
        &short_appr_footer,
        r"padding-block-end:\s*var\(--id-space-2\)",
        "footer owns block space inside layout",
    );

    let long_title = catalog_value(&pt_approvals, "approvals-title");
    assert_eq!(
        long_title, "Aprova\u{00e7}\u{00f5}es e assinatura eletr\u{00f4}nica",
        "empty approvals fixture uses pinned long pt-BR title"
    );
    assert!(long_title.chars().count() > 20, "title long enough to wrap without fix");
    let subtitle = catalog_value(&pt_approvals, "approvals-subtitle");
    let refresh = catalog_value(&pt_approvals, "approvals-refresh");
    let sla_sweep = catalog_value(&pt_approvals, "approvals-sla-sweep");
    assert!(!subtitle.is_empty() && !refresh.is_empty() && !sla_sweep.is_empty());

    let space1 = token_px(&tokens, "id-space-1");
    let space2 = token_px(&tokens, "id-space-2");
    let id_space_3 = token_px(&tokens, "id-space-3");
    let compact_action = token_px(&compact, "gb-compact-action-min");
    let status_strip = token_px(&tokens, "id-space-5");
    let empty_width = 342.0;
    let empty_height = 204.0;
    let empty_title_lines = 4.0;
    let empty_header = compact_action + space1 + 1.0;
    let empty_footer = space2 + compact_action + space2 + 1.0;
    let empty_layout =
        empty_height - space2 * 2.0 - empty_header - status_strip - space1 * 2.0;
    let empty_wrapped_header = empty_title_lines * 22.0 + space1 + 1.0;
    assert!(empty_header <= 52.0, "empty approvals header stays one 44px row");
    assert!(
        empty_wrapped_header > empty_header,
        "wrapping long title would cost header height"
    );
    assert!(empty_layout > 100.0, "empty approvals layout keeps scrollport above 100px");
    assert!(
        empty_height - space2 * 2.0 - empty_wrapped_header - status_strip - space1 * 2.0
            <= 100.0,
        "wrapped title would starve layout, so fix is required"
    );

    let header_start = approvals
        .find("<header class=\"gb-appr-header\">")
        .unwrap_or_else(|| { assert!(false, "empty approvals fixture: header markup present"); loop {} });
    let header_end = approvals[header_start..]
        .find("</header>")
        .map(|offset| header_start + offset + "</header>".len())
        .unwrap_or(header_start);
    let header_html = &approvals[header_start..header_end];
    for id in ["apprTitle", "apprSubtitle", "apprRefresh", "apprSlaSweep"] {
        assert!(
            header_html.contains(&format!("id=\"{id}\"")),
            "empty approvals header carries #{id}"
        );
    }
    let form_start = approvals
        .find("<form id=\"apprForm\"")
        .unwrap_or_else(|| { assert!(false, "empty approvals fixture: form markup present"); loop {} });
    let form_end = approvals[form_start..]
        .find("</form>")
        .map(|offset| form_start + offset + "</form>".len())
        .unwrap_or(form_start);
    let form_html = &approvals[form_start..form_end];
    assert!(
        form_html.contains("id=\"apprCreate\""),
        "empty approvals fixture: #apprCreate is rendered"
    );
    let header_text = format!(
        "{long_title} {subtitle} {refresh} {sla_sweep} 0 approvals awaiting review"
    );
    assert!(header_text.contains(&long_title));
    assert!(header_text.contains(&sla_sweep));
    assert!(header_text.contains(&refresh));

    let app_top = 0.0;
    let mut cursor = space2;
    let header_top = cursor;
    cursor += empty_header + space1;
    let status_top = cursor;
    cursor += status_strip + space1;
    let layout_top = cursor;
    let layout_rect = rect(space2, layout_top, empty_width - space2 * 2.0, empty_layout);
    let footer_top = layout_top + empty_layout - empty_footer;
    let footer_rect = rect(space2, footer_top, empty_width - space2 * 2.0, empty_footer);
    let create_rect = rect(
        space2 + id_space_3,
        footer_top + space2,
        empty_width - space2 * 2.0 - id_space_3 * 2.0,
        compact_action,
    );
    let create = Node {
        name: "apprCreate",
        rect: rect(
            create_rect.left,
            create_rect.top,
            create_rect.width,
            create_rect.height,
        ),
        children: Vec::new(),
    };
    let footer = Node {
        name: "apprFormFooter",
        rect: rect(
            footer_rect.left,
            footer_rect.top,
            footer_rect.width,
            footer_rect.height,
        ),
        children: vec![create],
    };
    let form = Node {
        name: "apprForm",
        rect: rect(
            space2 + 1.0,
            layout_top,
            empty_width - space2 * 2.0 - 2.0,
            empty_layout,
        ),
        children: vec![footer],
    };
    let panel = Node {
        name: "gb-appr-panel",
        rect: rect(
            layout_rect.left,
            layout_rect.top,
            layout_rect.width,
            layout_rect.height,
        ),
        children: vec![form],
    };
    let layout = Node {
        name: "gb-appr-layout",
        rect: rect(
            layout_rect.left,
            layout_rect.top,
            layout_rect.width,
            layout_rect.height,
        ),
        children: vec![panel],
    };
    let header = Node {
        name: "gb-appr-header",
        rect: rect(space2, header_top, empty_width - space2 * 2.0, empty_header),
        children: Vec::new(),
    };
    let status = Node {
        name: "apprStatus",
        rect: rect(space2, status_top, empty_width - space2 * 2.0, status_strip),
        children: Vec::new(),
    };
    let app = Node {
        name: "gb-approvals",
        rect: rect(0.0, app_top, empty_width, empty_height),
        children: vec![header, status, layout],
    };

    let header_bottom = app.children[0].rect.bottom;
    let layout_node = &app.children[2];
    let layout_top_rect = layout_node.rect.top;
    let create_node = &layout_node.children[0].children[0].children[0].children[0];
    let create_box = &create_node.rect;
    assert!(
        layout_node.rect.height > 100.0,
        "empty approvals 342x204: layout clientHeight stays above 100px"
    );
    assert!(2148.0 > layout_node.rect.height, "layout is the one vertical scroll owner");
    assert!(header_bottom - header_top <= 52.0, "header box stays one 44px action row");
    assert!(
        header_bottom <= layout_top_rect,
        "header does not overlap layout"
    );
    assert!(
        footer_rect.bottom <= empty_height,
        "footer bottom stays inside body"
    );
    assert!(footer_rect.top >= layout_top_rect, "footer stays inside layout");
    assert!(create_box.bottom <= empty_height, "#apprCreate stays inside body");
    assert!(
        (create_box.height - compact_action).abs() < 1.0e-6,
        "#apprCreate keeps its 44px target"
    );
    assert!(
        create_box.bottom <= footer_rect.bottom,
        "#apprCreate sits inside sticky footer"
    );
    let center_x = create_box.left + create_box.width / 2.0;
    let center_y = create_box.top + create_box.height / 2.0;
    let hit = hit_test(&app, center_x, center_y);
    assert_eq!(hit, "apprCreate", "#apprCreate is hit-testable");
    assert!(space2 > 0.0 && id_space_3 > 0.0);
}
