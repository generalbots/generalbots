//! Port of `botui/ui/suite/tests/issue_3798_sheet_find_mobile_geometry_offline.js`.

use super::css::{css_block, media_matches, parse_css_rules, Rule};
use super::dom::Dom;
use super::support::{read_suite, require_match, require_text};

const ROOT_FONT_PX: f64 = 16.0;

struct Fixture {
    dom: Dom,
    previous: usize,
    next: usize,
    replace_one: usize,
    replace_all: usize,
}

fn build_fixture(compact: bool) -> Fixture {
    let mut dom = Dom::new();
    let root = dom.add("body", "", &[], None, &[]);
    let modal = dom.add("div", "find-replace-modal", &["ss-modal"], Some(root), &[]);
    let content = dom.add("div", "", &["ss-modal-content"], Some(modal), &[]);
    dom.add("div", "", &["ss-modal-header"], Some(content), &[]);
    let body = dom.add("div", "", &["ss-modal-body"], Some(content), &[]);
    let form_classes = if compact {
        vec!["ss-form", "sheet-find", "sheet-find--compact"]
    } else {
        vec!["ss-form", "sheet-find"]
    };
    let form = dom.add("form", "find-replace-form", &form_classes, Some(body), &[]);
    dom.add("input", "sheet-find-query", &[], Some(form), &[]);
    let previous = dom.add("button", "sheet-find-previous", &[], Some(form), &[]);
    let next = dom.add("button", "sheet-find-next", &[], Some(form), &[]);
    dom.add("input", "sheet-find-replacement", &[], Some(form), &[]);
    let replace_one = dom.add("button", "sheet-find-replace-one", &[], Some(form), &[]);
    let replace_all = dom.add("button", "sheet-find-replace-all", &[], Some(form), &[]);
    Fixture {
        dom,
        previous,
        next,
        replace_one,
        replace_all,
    }
}

fn css_px(value: &str) -> f64 {
    let text = value.trim();
    if text == "0" {
        return 0.0;
    }
    if let Some(rest) = text.strip_suffix("rem") {
        return rest
            .parse::<f64>()
            .map(|value| value * ROOT_FONT_PX)
            .unwrap_or(f64::NAN);
    }
    if let Some(rest) = text.strip_suffix("px") {
        return rest.parse::<f64>().unwrap_or(f64::NAN);
    }
    f64::NAN
}

fn resolved_block_floor(fixture: &Fixture, rules: &[Rule], node: usize, width: f64) -> f64 {
    let mut floor = 0.0_f64;
    for rule in rules {
        if !media_matches(&rule.media, width, 1000.0, false) {
            continue;
        }
        if rule.selector.contains(':') || !fixture.dom.matches(node, &rule.selector) {
            continue;
        }
        for declaration in &rule.declarations {
            if declaration.prop == "min-block-size" || declaration.prop == "min-height" {
                let value = css_px(&declaration.value);
                if value.is_finite() && value > floor {
                    floor = value;
                }
            }
        }
    }
    floor
}

struct FitState {
    compact: bool,
    max_height: String,
    overflow: String,
    body_overflow_y: String,
    body_min_height: String,
    body_flex: String,
}

fn fit_modal(height: f64) -> FitState {
    let compact = height > 0.0 && height < 360.0;
    FitState {
        compact,
        max_height: if compact { "100%" } else { "" }.to_string(),
        overflow: if compact { "hidden" } else { "" }.to_string(),
        body_overflow_y: if compact { "auto" } else { "" }.to_string(),
        body_min_height: if compact { "0" } else { "" }.to_string(),
        body_flex: if compact { "1 1 auto" } else { "" }.to_string(),
    }
}

#[derive(Clone, Copy, Debug)]
struct Rect {
    left: f64,
    top: f64,
    width: f64,
    height: f64,
}

impl Rect {
    fn right(self) -> f64 {
        self.left + self.width
    }

    fn bottom(self) -> f64 {
        self.top + self.height
    }

    fn contains(self, x: f64, y: f64) -> bool {
        x >= self.left && x <= self.right() && y >= self.top && y <= self.bottom()
    }
}

fn inside(inner: Rect, outer: Rect) -> bool {
    inner.left >= outer.left
        && inner.right() <= outer.right()
        && inner.top >= outer.top
        && inner.bottom() <= outer.bottom()
}

fn hit_test(controls: &[(&'static str, Rect)], x: f64, y: f64) -> Option<&'static str> {
    let mut best: Option<(&'static str, f64)> = None;
    for &(name, rect) in controls {
        if rect.contains(x, y) {
            let area = rect.width * rect.height;
            if best.map(|(_, current)| area < current).unwrap_or(true) {
                best = Some((name, area));
            }
        }
    }
    best.map(|(name, _)| name)
}

fn button_names() -> [(&'static str, &'static str); 4] {
    [
        ("sheet-find-previous", "Previous"),
        ("sheet-find-next", "Next"),
        ("sheet-find-replace-one", "Replace"),
        ("sheet-find-replace-all", "Replace all"),
    ]
}

fn button_node(fixture: &Fixture, id: &str) -> usize {
    match id {
        "sheet-find-previous" => fixture.previous,
        "sheet-find-next" => fixture.next,
        "sheet-find-replace-one" => fixture.replace_one,
        _ => fixture.replace_all,
    }
}

#[test]
fn compact_css_contract_and_button_floors() {
    let css = read_suite("sheet/css/05_modal_find_replace.css");
    let compact = css_block(&css, ".sheet-find--compact {");
    require_match(
        compact,
        r"display:\s*grid\s*!important",
        "compact grid overrides flex",
    );
    require_match(
        compact,
        r"grid-template-columns:\s*minmax\(0,\s*1fr\)\s+auto\s+auto",
        "shrinkable field plus two action columns",
    );
    require_match(
        compact,
        r#"grid-template-areas:\s*"query nav nav"\s*"replacement actions actions""#,
        "two-row compact placement",
    );
    require_match(compact, r"padding:[^;]*!important", "padding override");
    require_match(compact, r"gap:\s*6px\s*!important", "gap override");
    require_match(
        css_block(&css, ".sheet-find--compact .sheet-find__head"),
        r"display:\s*none",
        "duplicate panel head hidden",
    );
    require_match(
        css_block(&css, ".sheet-find button"),
        r"min-block-size:\s*2\.75rem",
        "Find button keeps the 44px floor",
    );
    require_match(
        css_block(&css, ".sheet-find--compact .sheet-find__field input"),
        r"min-block-size:\s*2\.75rem",
        "compact inputs keep the 44px target",
    );
    require_match(
        css_block(&css, ".sheet-find--compact .sheet-find__status"),
        r"position:\s*absolute",
        "status stays a live region without a row",
    );

    let rules = parse_css_rules(&css);
    let fixture = build_fixture(true);
    for (id, name) in button_names() {
        let node = button_node(&fixture, id);
        assert_eq!(fixture.dom.nodes[node].tag, "button", "{name} is a button");
        let floor = resolved_block_floor(&fixture, &rules, node, 342.0);
        assert!(
            floor >= 44.0,
            "342x204: {name} resolves to >=44px (got {floor}px)"
        );
    }
    let normal = build_fixture(false);
    for (id, name) in button_names() {
        let node = button_node(&normal, id);
        let floor = resolved_block_floor(&normal, &rules, node, 1264.0);
        assert!(
            floor >= 44.0,
            "1280x800: {name} resolves to >=44px (got {floor}px)"
        );
    }
}

#[test]
fn compact_fit_geometry_keeps_controls_inside_body_and_hit_testable() {
    let compact = fit_modal(204.0);
    assert!(compact.compact);
    assert_eq!(compact.max_height, "100%");
    assert_eq!(compact.overflow, "hidden");
    assert_eq!(compact.body_overflow_y, "auto");
    assert_eq!(compact.body_flex, "1 1 auto");
    assert_eq!(compact.body_min_height, "0");

    let phone = fit_modal(648.0);
    assert!(!phone.compact);
    assert!(phone.max_height.is_empty());
    assert!(phone.overflow.is_empty());
    assert!(phone.body_overflow_y.is_empty());
    let desktop = fit_modal(696.0);
    assert!(!desktop.compact);
    assert!(desktop.max_height.is_empty());
    assert!(desktop.body_overflow_y.is_empty());

    let width = 342.0_f64;
    let height = 204.0_f64;
    let header_height = 52.0_f64;
    let body_top = header_height;
    let body_height = height - header_height;
    let form_height = 8.0 + 44.0 + 6.0 + 44.0 + 8.0;
    assert!(body_height > 0.0);
    assert!(form_height <= body_height);
    let inner_left = 8.0_f64;
    let inner_width = width - 16.0;
    let nav_width: f64 = 82.0 + 4.0 + 64.0;
    let actions_width: f64 = 76.0 + 4.0 + 90.0;
    let trailing = nav_width.max(actions_width);
    let field_width = inner_width - trailing;
    let row1 = body_top + 8.0;
    let row2 = row1 + 44.0 + 6.0;
    let nav_left = inner_left + field_width;
    let actions_left = nav_left;

    let modal = Rect {
        left: 0.0,
        top: 0.0,
        width,
        height,
    };
    let body_rect = Rect {
        left: 0.0,
        top: body_top,
        width,
        height: body_height,
    };
    let controls: [(&'static str, Rect); 6] = [
        (
            "query",
            Rect {
                left: inner_left,
                top: row1,
                width: field_width,
                height: 44.0,
            },
        ),
        (
            "Previous",
            Rect {
                left: nav_left,
                top: row1,
                width: 82.0,
                height: 44.0,
            },
        ),
        (
            "Next",
            Rect {
                left: nav_left + 82.0 + 4.0,
                top: row1,
                width: 64.0,
                height: 44.0,
            },
        ),
        (
            "replacement",
            Rect {
                left: inner_left,
                top: row2,
                width: field_width,
                height: 44.0,
            },
        ),
        (
            "Replace",
            Rect {
                left: actions_left,
                top: row2,
                width: 76.0,
                height: 44.0,
            },
        ),
        (
            "Replace all",
            Rect {
                left: actions_left + 76.0 + 4.0,
                top: row2,
                width: 90.0,
                height: 44.0,
            },
        ),
    ];
    for &(name, rect) in &controls {
        assert!(rect.width > 0.0 && rect.height > 0.0, "{name} is rendered");
        assert!(inside(rect, modal), "{name} stays inside the modal");
        assert!(
            rect.bottom() <= body_rect.top + body_height,
            "{name} is inside the popup body scrollport"
        );
        let centre_x = rect.left + rect.width / 2.0;
        let centre_y = rect.top + rect.height / 2.0;
        let hit = hit_test(&controls, centre_x, centre_y);
        assert_eq!(hit, Some(name), "{name} is hit-testable");
    }
}

#[test]
fn panel_script_marks_compact_form_scope_and_resets_on_resize() {
    let panel = read_suite("sheet/js/modules-sheet-advanced/20c_find_replace_panel.js");
    require_text(&panel, "var compact = height > 0 && height < 360;", "short-window threshold");
    require_text(
        &panel,
        "form.classList.toggle(\"sheet-find--compact\", compact);",
        "compact class",
    );
    require_text(
        &panel,
        "form.classList.add(\"sheet-find\");",
        "enhanced form carries the button scope class",
    );
    require_text(
        &panel,
        "content.style.maxHeight = compact ? \"100%\" : \"\";",
        "bounded content height",
    );
    require_text(
        &panel,
        "content.style.overflow = compact ? \"hidden\" : \"\";",
        "content overflow hidden",
    );
    require_text(
        &panel,
        "body.style.flex = compact ? \"1 1 auto\" : \"\";",
        "body fills the bounded modal",
    );
    require_text(
        &panel,
        "body.style.minHeight = compact ? \"0\" : \"\";",
        "body can shrink",
    );
    require_text(
        &panel,
        "body.style.overflowY = compact ? \"auto\" : \"\";",
        "body is the scroll owner",
    );
    require_match(
        &panel,
        r#"window\.addEventListener\("resize", function \(\) \{\s*if \(state\.form\) fitModal\(state\.form\);"#,
        "resize refits modal",
    );
    require_text(
        &panel,
        "button(\"sheet-find-previous\", \"pagination-previous\", \"Previous\"",
        "Previous button",
    );
    require_text(
        &panel,
        "button(\"sheet-find-next\", \"pagination-next\", \"Next\"",
        "Next button",
    );
    require_text(
        &panel,
        "button(\"sheet-find-replace-one\", \"docs-replace\", \"Replace\"",
        "Replace button",
    );
    require_text(
        &panel,
        "button(\"sheet-find-replace-all\", \"docs-find-replace-all\", \"Replace all\"",
        "Replace all button",
    );
    require_text(
        &panel,
        "prev.addEventListener(\"click\", function () { C.go(-1); });",
        "Previous action",
    );
    require_text(
        &panel,
        "next.addEventListener(\"click\", function () { C.go(1); });",
        "Next action",
    );
    require_text(&panel, "one.addEventListener(\"click\", C.replace);", "Replace action");
    require_text(&panel, "all.addEventListener(\"click\", C.replaceAll);", "Replace all action");

    let core = read_suite("sheet/js/modules-sheet-advanced/20a_find_replace_core.js");
    require_text(&core, "function replaceAll()", "replace all core action");
    require_text(&core, "replace: replaceCurrent,", "replace exported under panel name");
}
