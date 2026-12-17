use super::layout_geometry::*;
use super::layout_pages::*;
use super::layout_rules::*;
use super::support::{focus_move, require_text, substitute, suite};
use std::collections::BTreeMap;

fn esc(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn line_with_para(id: &str, para_id: &str) -> Line {
    Line {
        id: id.to_string(),
        para_id: Some(para_id.to_string()),
        ..Line::default()
    }
}

#[test]
fn layout_modules_export_pure_api_and_paper_sizes() {
    let modules = [
        "docs/modules/75_layout_state.js",
        "docs/modules/76_layout_geometry.js",
        "docs/modules/77_layout_rules.js",
        "docs/modules/78_layout_paginate.js",
        "docs/modules/79_layout_headers.js",
    ];
    let mut all = String::new();
    for rel in modules {
        let source = suite(rel);
        require_text(&source, "window.DocsLayout", &format!("{rel} namespace"));
        all.push_str(&source);
        all.push('\n');
    }
    for name in [
        "substitute", "esc", "focusMove", "defaultSetup", "defaultSections",
        "resolveGeometry", "lineMetrics", "buildSections", "linesFromBlocks",
        "paragraphRuns", "keepRuns", "sumHeights", "capacity", "used", "fits",
        "breakDecision", "applyWidowOrphan", "normalizeBoxes", "footnoteOf",
        "pageSignature", "projectInput", "paginate", "repaginate",
        "pageVariant", "variantValue", "resolveFields", "resolvePageChrome",
    ] {
        require_text(&all, &format!("NS.{name}"), &format!("{name} exported"));
    }
    let geometry = suite("docs/modules/76_layout_geometry.js");
    require_text(
        &geometry,
        "a4: { width: 794, height: 1123 }, letter: { width: 816, height: 1056 }",
        "paper table sizes",
    );
}

#[test]
fn layout_tr_substitute_and_escape_are_deterministic() {
    assert_eq!(substitute("{$n}/{$n}", &[("n", "7")]), "7/7");
    assert_eq!(
        substitute("{ $title } - { $author }", &[("title", "T"), ("author", "A")]),
        "T - A"
    );
    assert_eq!(substitute("Section { $n }", &[("n", "2")]), "Section 2");
    assert_eq!(
        esc("<a href=\"x\">&'"),
        "&lt;a href=&quot;x&quot;&gt;&amp;&#39;"
    );
    let source = suite("docs/modules/75_layout_state.js");
    require_text(&source, "function substitute(text, params)", "substitute helper");
    require_text(&source, "function tr(key, fallback, params)", "tr helper");
    require_text(&source, "function esc(value)", "esc helper");
}

#[test]
fn layout_focus_move_trap_contract() {
    let keys = ["a", "b", "c"];
    assert_eq!(focus_move(&keys, Some("b"), "Tab", false).key, "c");
    assert_eq!(focus_move(&keys, Some("a"), "Tab", true).key, "c");
    assert_eq!(focus_move(&keys, Some("missing"), "Tab", false).index, 0);
    assert_eq!(focus_move(&keys, Some("a"), "Escape", false).action, "close");
    assert_eq!(focus_move(&[], None, "Tab", false).action, "none");
}

#[test]
fn layout_geometry_is_deterministic_for_fixed_section_config() {
    let setup = default_setup();
    let a = resolve_geometry(Some(&setup), None, Some(1.0));
    let b = resolve_geometry(Some(&setup), None, Some(1.0));
    assert_eq!(a, b);
    assert_eq!(a.paper, "a4");
    assert_eq!((a.width, a.height), (794.0, 1123.0));
    assert_eq!((a.content_width, a.column_width), (602.0, 602.0));
    assert_eq!(a.cols.len(), 1);
    assert_eq!((a.body_top, a.body_bottom, a.body_height), (128.0, 987.0, 859.0));
}

#[test]
fn layout_orientation_columns_gutter_and_mirrored_margins() {
    let setup = default_setup();
    let land = resolve_geometry(
        Some(&setup),
        Some(&GeometryOverrides { orientation: Some("landscape".to_string()), ..GeometryOverrides::default() }),
        Some(1.0),
    );
    assert_eq!((land.width, land.height, land.orientation.as_str()), (1123.0, 794.0, "landscape"));
    let two = resolve_geometry(
        Some(&setup),
        Some(&GeometryOverrides { columns: Some(2), ..GeometryOverrides::default() }),
        Some(1.0),
    );
    assert_eq!(two.cols.len(), 2);
    assert_eq!((two.column_width, two.column_gap), (285.0, 32.0));
    assert_eq!((two.cols[0].left, two.cols[1].left), (96.0, 413.0));
    assert_eq!(capacity(Some(&two)), 1718.0);
    let gutter = resolve_geometry(
        Some(&setup),
        Some(&GeometryOverrides { gutter: Some(20.0), ..GeometryOverrides::default() }),
        Some(1.0),
    );
    assert_eq!((gutter.margin_left, gutter.margin_right, gutter.gutter), (116.0, 96.0, 20.0));
    let mirror = GeometryOverrides {
        margin_left: Some(72.0),
        margin_right: Some(120.0),
        mirror_margins: Some(true),
        gutter: Some(20.0),
        ..GeometryOverrides::default()
    };
    let odd = resolve_geometry(Some(&setup), Some(&mirror), Some(1.0));
    let even = resolve_geometry(Some(&setup), Some(&mirror), Some(2.0));
    assert!(odd.margin_left != even.margin_left && odd.margin_right != even.margin_right);
    assert_eq!((odd.margin_left, odd.margin_right), (92.0, 120.0));
    assert_eq!((even.margin_left, even.margin_right), (120.0, 92.0));
    let clamped = resolve_geometry(
        Some(&setup),
        Some(&GeometryOverrides { columns: Some(9), column_gap: Some(-5.0), ..GeometryOverrides::default() }),
        Some(1.0),
    );
    assert_eq!(clamped.cols.len(), 3);
    assert_eq!(clamped.column_gap, 0.0);
}

#[test]
fn layout_line_metrics_uses_kind_factors() {
    let geo = resolve_geometry(None, None, Some(1.0));
    let mut heading = Line::default();
    heading.kind = "heading1".to_string();
    let mut paragraph = Line::default();
    paragraph.kind = "paragraph".to_string();
    let mut footnote = Line::default();
    footnote.kind = "footnote".to_string();
    let mut floating = Line::default();
    floating.kind = "image".to_string();
    floating.image_anchor = Some("float".to_string());
    let mut fixed = Line::default();
    fixed.kind = "paragraph".to_string();
    fixed.explicit_height = Some(99.0);
    assert!(line_metrics(&heading, &geo).height > line_metrics(&paragraph, &geo).height);
    assert!(line_metrics(&footnote, &geo).height < line_metrics(&paragraph, &geo).height);
    assert_eq!(line_metrics(&floating, &geo).height, 0.0);
    assert_eq!(line_metrics(&fixed, &geo).height, 99.0);
}

#[test]
fn layout_build_sections_sorts_and_injects_zero() {
    let built = build_sections(Some(&[
        section_basic("later", 5),
        section_basic("first", 0),
    ]));
    assert_eq!(built[0].id, "first");
    assert_eq!(built[1].id, "later");
    let injected = build_sections(Some(&[section_basic("late", 3)]));
    assert_eq!(injected.len(), 2);
    assert_eq!(injected[0].start_line, 0);
    assert_eq!(build_sections(Some(&[])).len(), 1);
}

#[test]
fn layout_lines_from_blocks_maps_typed_blocks() {
    let heading = line_from_block("h", "heading", None, "Head");
    assert_eq!(heading.kind, "heading1");
    assert!(heading.keep_with_next);
    let image = line_from_block("img", "image", Some("float"), "");
    assert_eq!(image.image_anchor.as_deref(), Some("float"));
    assert!(line_from_block("pb", "page-break", None, "").force_break);
    assert!(line_from_block("sb", "section-break", None, "").force_section);
    require_text(&suite("docs/modules/76_layout_geometry.js"), "else if (block.type === \"page-break\")", "page break mapped");
}

#[test]
fn layout_paragraph_and_keep_runs_group_consecutive_lines() {
    let lines = vec![
        line_with_para("a", "p1"),
        line_with_para("b", "p1"),
        line_with_para("c", "p2"),
    ];
    assert_eq!(paragraph_runs(&lines).len(), 2);
    assert_eq!(paragraph_runs(&lines)[0].ids.join(""), "ab");
    let keep = vec![
        Line { id: "x".to_string(), keep_group: Some("g".to_string()), ..Line::default() },
        Line { id: "y".to_string(), keep_group: Some("g".to_string()), ..Line::default() },
    ];
    assert_eq!(keep_runs(&keep)[0].end, 1);
}

#[test]
fn layout_used_and_fits_agree_with_capacity() {
    let geo = resolve_geometry(None, None, Some(1.0));
    let page = page_of(geo.clone(), vec![entry("", None, 400.0), entry("", None, 200.0)]);
    assert_eq!(used(Some(&page)), 600.0);
    assert_eq!(capacity(Some(&geo)), 859.0);
    assert!(fits(Some(&page), 259.0));
    assert!(!fits(Some(&page), 260.0));
}

#[test]
fn layout_break_decision_reports_overflow_and_keep_rules() {
    let geo = resolve_geometry(None, None, Some(1.0));
    let empty = page_of(geo.clone(), Vec::new());
    let near = page_of(geo.clone(), vec![entry("", None, 840.0)]);
    let no_groups = BTreeMap::new();
    let settings = KeepSettings::default();
    let over = entry("", None, 900.0);
    let decision = break_decision(&over, None, &empty, &no_groups, &settings);
    assert_eq!(decision.rule.as_deref(), Some("page-overflow"));

    let mut keep = entry("", None, 27.0);
    keep.keep_with_next = true;
    let next = entry("", None, 27.0);
    let decision = break_decision(&keep, Some(&next), &near, &no_groups, &settings);
    assert_eq!(decision.rule.as_deref(), Some("keep-with-next"));

    let mut row = entry("", None, 27.0);
    row.table_row = true;
    let decision = break_decision(&row, None, &near, &no_groups, &settings);
    assert_eq!(decision.rule.as_deref(), Some("table-row-split"));

    let mut group = entry("", None, 27.0);
    group.keep_group = Some("g".to_string());
    let mut groups = BTreeMap::new();
    groups.insert("g".to_string(), 100.0);
    let decision = break_decision(&group, None, &near, &groups, &settings);
    assert_eq!(decision.rule.as_deref(), Some("keep-lines-together"));

    let normal = entry("", None, 27.0);
    assert!(!break_decision(&normal, None, &empty, &no_groups, &settings).should_break);
}

#[test]
fn layout_apply_widow_orphan_moves_split_paragraph() {
    let geo = resolve_geometry(None, None, Some(1.0));
    let mut a = page_of(geo.clone(), vec![
        entry("a1", Some("pa"), 27.0),
        entry("a2", Some("pa"), 27.0),
    ]);
    a.index = 0;
    let mut b = page_of(geo.clone(), vec![entry("b1", Some("pa"), 27.0)]);
    b.index = 1;
    let mut pages = vec![a, b];
    let settings = KeepSettings { widows: Some(2), orphans: Some(2), table_split: false };
    let firings = apply_widow_orphan(&mut pages, Some(&settings));
    assert_eq!(pages[0].lines.len(), 1);
    assert_eq!(pages[0].lines[0].id, "a1");
    assert_eq!(pages[1].lines.len(), 2);
    assert_eq!(pages[1].lines[0].id, "a2");
    assert!(firings.iter().any(|firing| firing.rule == "widow-control"));
    let empty = page_of(geo, Vec::new());
    let mut safe_pages = vec![empty, pages[1].clone()];
    assert_eq!(apply_widow_orphan(&mut safe_pages, None).len(), 0);
}

#[test]
fn layout_normalize_boxes_assigns_columns_and_handles_floats() {
    let geo = resolve_geometry(
        None,
        Some(&GeometryOverrides { columns: Some(2), ..GeometryOverrides::default() }),
        Some(1.0),
    );
    let mut e1 = entry("x1", None, 27.0);
    e1.line_index = 0;
    let mut e2 = entry("x2", None, 27.0);
    e2.line_index = 1;
    let mut page = page_of(geo.clone(), vec![e1, e2]);
    let boxes = normalize_boxes(&mut page);
    assert_eq!(boxes.len(), 2);
    assert_eq!(boxes[0].column, 0);
    assert_eq!(boxes[1].y, 155.0);
    assert_eq!(page.line_count, 2);
    let mut floating = entry("fl", None, 50.0);
    floating.metrics.kind = "image".to_string();
    floating.metrics.anchor = "float".to_string();
    let mut float_page = page_of(geo, vec![floating]);
    normalize_boxes(&mut float_page);
    assert_eq!(float_page.boxes[0].anchor, "float");
    assert_eq!(float_page.line_count, 0);
    let note_line = Line {
        footnote: Some(Footnote { id: "f".to_string(), text: "n".to_string() }),
        ..Line::default()
    };
    assert_eq!(footnote_of(Some(&note_line)).map(|note| note.id), Some("f".to_string()));
    assert!(footnote_of(Some(&Line::default())).is_none());
    assert!(footnote_of(None).is_none());
}

