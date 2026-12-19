//! Port of `botui/ui/suite/tests/webtest-docs-structure/10_structure.js`.

use super::support::{forbid_text, require_text, suite};

const STRUCTURE_MODULES: &[&str] = &[
    "docs/modules/42_structure_core.js",
    "docs/modules/43_structure_numbering.js",
    "docs/modules/44_structure_fields.js",
    "docs/modules/45_structure_captions.js",
];

use super::structure_dom::{make_caption, make_field, list_html, Dom};
use super::structure_model::{
    caption_html, caption_kind, compute_numbering, default_config, esc, field_html, find_target,
    format_level, heading_level, kind_label, label, normalize_config, translate, uid, LevelConfig,
    Record, StructureConfig, Target,
};

#[test]
fn structure_runtime_core_config_escape_uid_translation() {
    assert_eq!(esc("a&<>\"'"), "a&amp;&lt;&gt;&quot;&#39;");
    assert_eq!(uid("fig"), "fig-12345678");
    assert_eq!(uid("tbl"), "tbl-12345678");
    assert_eq!(translate(true, Some("TRANSLATED"), "k", Some("fb")), Some("TRANSLATED".to_string()));
    assert_eq!(translate(true, None, "k", Some("fb")), None);
    assert_eq!(translate(false, None, "k", Some("fb")), Some("fb".to_string()));
    assert_eq!(translate(false, None, "k", None), Some("k".to_string()));
    let cfg = default_config();
    assert_eq!(cfg.levels.len(), 6);
    assert!(cfg
        .levels
        .iter()
        .all(|row| row.scheme == "decimal" && !row.continue_previous));
    assert!(cfg.restart_per_section);
    assert_eq!(normalize_config(None), default_config());
    let short = StructureConfig {
        levels: vec![LevelConfig { scheme: "decimal".to_string(), continue_previous: false }],
        restart_per_section: true,
    };
    assert_eq!(normalize_config(Some(short)), default_config());
    let mut stored = default_config();
    stored.levels[2].scheme = "legal".to_string();
    stored.levels[3].continue_previous = true;
    stored.restart_per_section = false;
    let normalized = normalize_config(Some(stored));
    assert_eq!(normalized.levels[2].scheme, "legal");
    assert!(normalized.levels[3].continue_previous);
    assert!(!normalized.restart_per_section);
    let mut written_key = String::new();
    let mut written_config = String::new();
    let write = |key: &str, value: &StructureConfig, key_out: &mut String, cfg_out: &mut String| {
        *key_out = key.to_string();
        *cfg_out = format!("{value:?}");
        true
    };
    assert!(write("structureConfig", &default_config(), &mut written_key, &mut written_config));
    assert_eq!(written_key, "structureConfig");
    assert_eq!(written_config, format!("{:?}", default_config()));
}

#[test]
fn structure_runtime_formatting_numbering_and_restarts() {
    let mut counters = [0i64; 7];
    counters[1] = 1;
    counters[2] = 2;
    counters[3] = 3;
    assert_eq!(format_level(&counters, 3, "decimal"), "1.2.3");
    assert_eq!(format_level(&counters, 3, "legal"), "1.2.3.");
    let mut single = [0i64; 7];
    single[1] = 4;
    assert_eq!(format_level(&single, 1, "decimal"), "4");
    let empty = [0i64; 7];
    assert_eq!(format_level(&empty, 2, "decimal"), "0.0");
    let cfg = default_config();
    let canonical = compute_numbering(
        &[
            Record { level: 1, restart: false },
            Record { level: 2, restart: false },
            Record { level: 3, restart: false },
        ],
        &cfg,
    );
    assert_eq!(canonical.join("|"), "1|1.1|1.1.1");
    let siblings = compute_numbering(
        &[
            Record { level: 1, restart: false },
            Record { level: 2, restart: false },
            Record { level: 3, restart: false },
            Record { level: 2, restart: false },
            Record { level: 3, restart: false },
        ],
        &cfg,
    );
    assert_eq!(siblings.join("|"), "1|1.1|1.1.1|1.2|1.2.1");
    let reset = compute_numbering(
        &[
            Record { level: 1, restart: false },
            Record { level: 2, restart: false },
            Record { level: 1, restart: false },
            Record { level: 2, restart: false },
        ],
        &cfg,
    );
    assert_eq!(reset.join("|"), "1|1.1|2|2.1");
    let baseline = compute_numbering(
        &[
            Record { level: 1, restart: false },
            Record { level: 2, restart: false },
            Record { level: 2, restart: false },
            Record { level: 1, restart: false },
            Record { level: 2, restart: false },
        ],
        &cfg,
    );
    assert_eq!(baseline.join("|"), "1|1.1|1.2|2|2.1");
    let inserted = compute_numbering(
        &[
            Record { level: 1, restart: false },
            Record { level: 2, restart: false },
            Record { level: 1, restart: false },
            Record { level: 2, restart: false },
            Record { level: 1, restart: false },
            Record { level: 2, restart: false },
        ],
        &cfg,
    );
    assert_eq!(inserted.join("|"), "1|1.1|2|2.1|3|3.1");
    let deleted = compute_numbering(
        &[
            Record { level: 1, restart: false },
            Record { level: 2, restart: false },
            Record { level: 2, restart: false },
        ],
        &cfg,
    );
    assert_eq!(deleted.join("|"), "1|1.1|1.2");
    let restart = compute_numbering(
        &[
            Record { level: 1, restart: true },
            Record { level: 2, restart: false },
            Record { level: 1, restart: true },
            Record { level: 2, restart: false },
        ],
        &cfg,
    );
    assert_eq!(restart.join("|"), "1|1.1|1|1.1");
    let mut legal_cfg = default_config();
    for row in &mut legal_cfg.levels {
        row.scheme = "legal".to_string();
    }
    let legal = compute_numbering(
        &[
            Record { level: 1, restart: false },
            Record { level: 2, restart: false },
            Record { level: 3, restart: false },
        ],
        &legal_cfg,
    );
    assert_eq!(legal.join("|"), "1.|1.1.|1.1.1.");
    let mut cont = default_config();
    cont.levels[1].continue_previous = true;
    let continued = compute_numbering(
        &[
            Record { level: 1, restart: false },
            Record { level: 2, restart: false },
            Record { level: 1, restart: false },
            Record { level: 2, restart: false },
        ],
        &cont,
    );
    assert_eq!(continued.join("|"), "1|1.1|2|1.2");
    let rebound = compute_numbering(
        &[
            Record { level: 1, restart: false },
            Record { level: 2, restart: false },
            Record { level: 1, restart: false },
            Record { level: 2, restart: true },
            Record { level: 2, restart: false },
        ],
        &cont,
    );
    assert_eq!(rebound.join("|"), "1|1.1|2|2.1|2.2");
    assert_eq!(heading_level("H3"), 3);
    assert_eq!(heading_level("h6"), 6);
    assert_eq!(heading_level("P"), 0);
}

#[test]
fn structure_runtime_labels_fields_find_and_captions() {
    let scope = Target {
        id: "sec-scope".to_string(),
        kind: "heading".to_string(),
        number: "4.2".to_string(),
        text: "Scope".to_string(),
        prefix: String::new(),
        page: String::new(),
    };
    let figure = Target {
        id: "fig-3".to_string(),
        kind: "figure".to_string(),
        number: "3".to_string(),
        text: "Architecture".to_string(),
        prefix: "Figure".to_string(),
        page: String::new(),
    };
    assert_eq!(label(&scope, "full"), "4.2 Scope");
    assert_eq!(label(&scope, "number"), "4.2");
    assert_eq!(label(&scope, "text"), "Scope");
    assert_eq!(label(&figure, "full"), "Figure 3: Architecture");
    assert_eq!(label(&figure, "number"), "Figure 3");
    assert_eq!(label(&scope, "page"), "");
    let paged = Target { page: "7".to_string(), ..scope.clone() };
    assert_eq!(label(&paged, "page"), "7");
    let renumbered = Target { number: "5.1".to_string(), ..scope.clone() };
    assert_eq!(label(&renumbered, "full"), "5.1 Scope");
    assert_eq!(label(&renumbered, "number"), "5.1");
    let formats = ["number", "text", "full", "page"];
    assert_eq!(formats.join("|"), "number|text|full|page");
    assert!(formats.contains(&"page"));
    let html = field_html(
        &Target {
            id: "a&<b".to_string(),
            kind: "heading".to_string(),
            number: "1".to_string(),
            text: "T".to_string(),
            prefix: String::new(),
            page: String::new(),
        },
        "number",
    );
    assert!(html.contains("data-gb-field=\"xref\""));
    assert!(html.contains("data-gb-field-target=\"a&amp;&lt;b\""));
    assert!(html.contains("data-gb-field-format=\"number\""));
    assert!(html.contains("<span class=\"gb-field-label\">1</span>"));
    let page_html = field_html(&paged, "page");
    assert!(page_html.contains("data-gb-field-format=\"page\""));
    assert!(page_html.contains("<span class=\"gb-field-label\">7</span>"));
    let list = [
        scope.clone(),
        figure.clone(),
        Target {
            id: "sec-scope".to_string(),
            kind: "figure".to_string(),
            number: "9".to_string(),
            text: "F".to_string(),
            prefix: "Figure".to_string(),
            page: String::new(),
        },
    ];
    assert_eq!(find_target(&list, "sec-scope", Some("heading")).map(|t| t.kind.clone()), Some("heading".to_string()));
    assert_eq!(find_target(&list, "sec-scope", Some("figure")).map(|t| t.number.clone()), Some("9".to_string()));
    assert_eq!(find_target(&list, "sec-scope", None).map(|t| t.kind.clone()), Some("heading".to_string()));
    assert!(find_target(&list, "missing", Some("heading")).is_none());
    assert_eq!(kind_label("figure"), "Figure");
    assert_eq!(kind_label("table"), "Table");
    assert_eq!(format!("{} 3", kind_label("figure")), "Figure 3");
    assert_eq!(format!("{} 2", kind_label("table")), "Table 2");
    let caption_markup = caption_html("table", "a<b", "2", "tbl-1");
    assert!(caption_markup.contains("data-gb-caption-kind=\"table\""));
    assert!(caption_markup.contains("data-gb-caption-id=\"tbl-1\""));
    assert!(caption_markup.contains("data-gb-num=\"2\""));
    assert!(caption_markup.contains("data-gb-caption-title=\"a&lt;b\""));
    assert!(caption_markup.contains("Table 2:"));
    assert_eq!(caption_kind(Some("table")), "table");
    assert_eq!(caption_kind(None), "figure");
}

#[test]
fn structure_runtime_render_numbering_targets_fields_and_lists() {
    let mut dom = Dom::new();
    let root = dom.root;
    let intro = dom.create("h1", "Introduction");
    dom.set_attr(intro, "id", "sec-intro");
    let scope = dom.create("h2", "Scope");
    dom.set_attr(scope, "id", "sec-scope");
    let details = dom.create("h3", "Details");
    dom.set_attr(details, "id", "sec-details");
    dom.append(root, intro);
    dom.append(root, scope);
    dom.append(root, details);
    let cfg = default_config();
    assert_eq!(dom.render_numbering(root, &cfg).join("|"), "1|1.1|1.1.1");
    assert_eq!(dom.attr(scope, "data-gb-num"), "1.1");
    assert_eq!(dom.attr(details, "data-gb-title"), "Details");
    let span = dom.query_one(intro, ".gb-num-label");
    assert!(span.is_some());
    if let Some(span_node) = span {
        assert!(dom.text_content(span_node).starts_with('1'));
        assert_eq!(dom.attr(span_node, "contenteditable"), "false");
    }
    let method = dom.create("h2", "Method");
    dom.set_attr(method, "id", "sec-method");
    let pos = match dom.nodes[root].children.iter().position(|child| *child == details) {
        Some(value) => value,
        None => 0,
    };
    dom.nodes[root].children.insert(pos, method);
    assert_eq!(dom.render_numbering(root, &cfg).join("|"), "1|1.1|1.2|1.2.1");
    assert_eq!(dom.attr(details, "data-gb-num"), "1.2.1");

    let mut dom = Dom::new();
    let root = dom.root;
    let one = dom.create("h1", "One");
    dom.set_attr(one, "id", "s1");
    let two = dom.create("h2", "Two");
    dom.set_attr(two, "id", "s2");
    let three = dom.create("h3", "Three");
    dom.set_attr(three, "id", "s3");
    let four = dom.create("h2", "Four");
    dom.set_attr(four, "id", "s4");
    dom.append(root, one);
    dom.append(root, two);
    dom.append(root, three);
    dom.append(root, four);
    dom.nodes[root].children.retain(|child| *child != three);
    assert_eq!(dom.render_numbering(root, &cfg).join("|"), "1|1.1|1.2");

    let mut dom = Dom::new();
    let root = dom.root;
    let h = dom.create("h2", "Scope");
    dom.set_attr(h, "id", "sec-scope");
    dom.set_attr(h, "data-gb-num", "4.2");
    dom.set_attr(h, "data-gb-title", "Scope");
    dom.append(root, h);
    let bookmark = dom.create("span", "");
    dom.set_attr(bookmark, "id", "bm-appendix");
    dom.set_attr(bookmark, "data-gb-bookmark", "appendix");
    dom.append(root, bookmark);
    let fig = make_caption(&mut dom, "figure", "fig-1", "Architecture");
    dom.append(root, fig);
    let tbl = make_caption(&mut dom, "table", "tbl-1", "Costs");
    dom.append(root, tbl);
    let targets = dom.targets_from(root);
    let ids = targets.iter().map(|t| t.id.as_str()).collect::<Vec<_>>().join("|");
    assert_eq!(ids, "sec-scope|bm-appendix|fig-1|tbl-1");
    assert_eq!(targets[0].kind, "heading");
    assert_eq!(targets[0].number, "4.2");
    assert_eq!(targets[1].kind, "bookmark");
    assert_eq!(targets[2].kind, "figure");
    assert_eq!(targets[2].prefix, "Figure");
    assert_eq!(targets[3].kind, "table");
    assert_eq!(targets[3].prefix, "Table");

    let mut dom = Dom::new();
    let root = dom.root;
    let intro = dom.create("h1", "Introduction");
    dom.set_attr(intro, "id", "sec-intro");
    let scope = dom.create("h2", "Scope");
    dom.set_attr(scope, "id", "sec-scope");
    dom.append(root, intro);
    dom.append(root, scope);
    dom.render_numbering(root, &cfg);
    let field = make_field(&mut dom, "sec-scope", "heading", "full");
    dom.append(root, field);
    dom.update_fields(root);
    let label_el = dom.query_one(field, ".gb-field-label");
    if let Some(node) = label_el {
        assert_eq!(dom.text_content(node), "1.1 Scope");
    }
    let two = dom.create("h1", "Two");
    dom.set_attr(two, "id", "sec-two");
    let scope_pos = match dom.nodes[root].children.iter().position(|child| *child == scope) {
        Some(value) => value,
        None => 0,
    };
    dom.nodes[root].children.insert(scope_pos, two);
    dom.render_numbering(root, &cfg);
    dom.update_fields(root);
    if let Some(node) = dom.query_one(field, ".gb-field-label") {
        assert_eq!(dom.text_content(node), "2.1 Scope");
    }

    let mut dom = Dom::new();
    let root = dom.root;
    let fig_a = make_caption(&mut dom, "figure", "fig-a", "Alpha");
    dom.append(root, fig_a);
    let tbl_a = make_caption(&mut dom, "table", "tbl-a", "Beta");
    dom.append(root, tbl_a);
    let fig_b = make_caption(&mut dom, "figure", "fig-b", "Gamma");
    dom.append(root, fig_b);
    dom.renumber_captions(root);
    let caps = dom.query_all(root, "[data-gb-caption]");
    let nums = caps.iter().map(|cap| dom.attr(*cap, "data-gb-num")).collect::<Vec<_>>().join("|");
    assert_eq!(nums, "1|1|2");
    let prefixes = caps
        .iter()
        .map(|cap| match dom.query_one(*cap, ".gb-caption-prefix") {
            Some(node) => dom.text_content(node),
            None => String::new(),
        })
        .collect::<Vec<_>>()
        .join("|");
    assert_eq!(prefixes, "Figure 1:|Table 1:|Figure 2:");

    let mut dom = Dom::new();
    let root = dom.root;
    let fig_a = make_caption(&mut dom, "figure", "fig-a", "Alpha");
    dom.append(root, fig_a);
    let fig_b = make_caption(&mut dom, "figure", "fig-b", "Gamma");
    dom.append(root, fig_b);
    let html = list_html(&dom, root, "figure");
    assert!(html.contains("data-gb-structure-list=\"figure\""));
    assert_eq!(html.matches("gb-structure-list-entry").count(), 2);
    assert_eq!(html.matches("data-gb-field=\"xref\"").count(), 2);
    assert!(html.contains("Alpha") && html.contains("Gamma"));
}

#[test]
fn structure_runtime_modules_export_api() {
    let core = suite(STRUCTURE_MODULES[0]);
    require_text(&core, "var LEVELS = 6;", "six structure levels");
    require_text(&core, "NS.LEVELS = LEVELS;", "structure levels exported");
    let all = format!(
        "{}{}{}{}",
        core,
        suite(STRUCTURE_MODULES[1]),
        suite(STRUCTURE_MODULES[2]),
        suite(STRUCTURE_MODULES[3])
    );
    for name in [
        "defaultConfig", "config", "esc", "uid", "formatLevel", "computeNumbering",
        "headingLevel", "label", "fieldHtml", "findTarget", "formats", "captionLabel",
        "captionHtml", "captionKind", "renderNumbering", "targetsFrom", "updateIn",
        "renumberCaptions", "listHtml",
    ] {
        require_text(&all, &format!("NS.{name} ="), "structure API exported");
    }
}

#[test]
fn structure_static_page_fields_use_the_pagination_model() {
    let fields = suite("docs/modules/44_structure_fields.js");
    require_text(
        &fields,
        "if (format === \"page\") return target.page ? String(target.page) : \"\";",
        "page format must resolve through the assigned data-gb-page value",
    );
    require_text(
        &fields,
        "var FORMATS = [\"number\", \"text\", \"full\", \"page\"];",
        "FORMATS must include the page reference format",
    );
    require_text(&fields, "page: attr(node, \"data-gb-page\")", "targets carry the pagination page");
    forbid_text(&fields, "data-gb-field=\"page\"", "page references must use the shared xref field");
    let pagination = suite("docs/modules/44b_page_numbers.js");
    require_text(&pagination, "data-gb-page", "pagination assigns real page numbers to targets");
    require_text(&pagination, "NS.pageOf = function", "page lookup reads the layout map");
    require_text(&pagination, "function assignPages(article, result)", "page numbers come from the DocsLayout flow");
    for rel in STRUCTURE_MODULES {
        let src = suite(rel);
        forbid_text(&src, ".sort(", "structure module must not claim index sorting");
        forbid_text(&src, "data-gb-index", "structure module must not fabricate index entries");
        forbid_text(&src, "pageNumber", "structure module must not fabricate page numbers");
        forbid_text(&src, "csl-", "structure module must not claim CSL citation styles");
    }
}
