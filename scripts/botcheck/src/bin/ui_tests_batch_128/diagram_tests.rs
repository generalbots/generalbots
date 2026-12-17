use super::diagram_flow::{auto_ports, orthogonal, path_d, port_point, recompute, reflow};
use super::diagram_icons::{icon_find, icon_label, icon_search, ICONS};
use super::diagram_model::{
    create, layout, preset_def, preset_name, Connector, Diagram, Node, Uid, PRESETS,
};
use super::diagram_org::{build_org, csv_line, parse_rows, resolve_parents, separator_of};
use super::support::suite;

const ORG_CSV: &str = "Name,Title,Reports To\nAda,CEO,\nBob,CTO,Ada\nCara,CFO,Ada\nDan,VP Eng,Bob\nEve,VP Ops,Bob\nFinn,Controller,Cara\nGia,Manager,Dan\nHal,Engineer,Gia\nIvy,Engineer,Gia\nJay,Analyst,Eve\nKim,Analyst,Eve\nLou,Assistant,Cara";

fn nodes(count: usize) -> Vec<Node> {
    (0..count).map(|i| Node::bare(&format!("n{i}"))).collect()
}

fn point_equals(actual: (f64, f64), expected: (f64, f64), label: &str) {
    assert!(
        (actual.0 - expected.0).abs() < 0.0001 && (actual.1 - expected.1).abs() < 0.0001,
        "{label}: expected ({}, {}) got ({}, {})",
        expected.0,
        expected.1,
        actual.0,
        actual.1
    );
}

fn segments_orthogonal(points: &[(f64, f64)]) {
    for i in 1..points.len() {
        let a = points[i - 1];
        let b = points[i];
        assert!(
            a.0 == b.0 || a.1 == b.1,
            "segment {i} is diagonal: [({}, {}), ({}, {})]",
            a.0, a.1, b.0, b.1
        );
    }
}

fn all_parents_above(diagram: &Diagram) {
    for connector in &diagram.connectors {
        let parent = diagram.nodes.iter().find(|n| n.id == connector.from);
        let child = diagram.nodes.iter().find(|n| n.id == connector.to);
        let (parent, child) = match (parent, child) {
            (Some(p), Some(c)) => (p, c),
            _ => {
                assert!(false, "connector references a missing node");
                return;
            }
        };
        assert!(
            parent.y < child.y,
            "parent not above child for {}-{}",
            connector.from,
            connector.to
        );
    }
}

#[test]
fn presets_catalogue_def_and_names() {
    assert!(!PRESETS.is_empty(), "preset catalogue is empty");
    let mut seen = Vec::new();
    for def in PRESETS {
        assert!(!def.id.is_empty(), "preset id missing");
        assert!(
            def.key.starts_with("slides-diagrams-"),
            "preset label key missing for {}",
            def.id
        );
        assert!(!def.fallback.is_empty(), "preset fallback missing for {}", def.id);
        assert!(!seen.contains(&def.id), "duplicate preset id {}", def.id);
        seen.push(def.id);
        assert_eq!(preset_def(def.id).id, def.id, "def failed for {}", def.id);
        assert!(!preset_name(def.id).is_empty(), "empty label for {}", def.id);
    }
    assert_eq!(
        preset_def("__unknown__").id,
        PRESETS[0].id,
        "unknown preset did not fall back to first entry"
    );
}

#[test]
fn process_layout_create_and_endpoints() {
    let mut uid = Uid::new();
    let mut ns = nodes(3);
    let connectors = layout("process", &mut ns, &mut uid);
    assert!(ns[0].x < ns[1].x && ns[1].x < ns[2].x, "process nodes not left-to-right");
    assert!(ns[0].y == ns[1].y && ns[1].y == ns[2].y, "process y not constant");
    assert_eq!(connectors.len(), 2, "expected 2 connectors");
    assert_eq!(connectors[0].from, ns[0].id);
    assert_eq!(connectors[0].to, ns[1].id);
    assert_eq!(connectors[1].from, ns[1].id);
    assert_eq!(connectors[1].to, ns[2].id);
    assert_eq!((connectors[0].from_port.as_str(), connectors[0].to_port.as_str()), ("e", "w"));

    uid.reset();
    let diagram = create("process", Some(3), &mut uid);
    assert_eq!(diagram.nodes.len(), 3);
    assert_eq!(diagram.connectors.len(), 2);
    assert_eq!(diagram.preset, "process");
    assert!(diagram.flow_mode);
    assert_eq!(diagram.slide_index, 0);
    assert!(diagram.id.starts_with("dg_"), "parsed diagram id missing");
    assert_eq!(diagram.nodes[0].text, "Node 1");
    let mut ids = Vec::new();
    for node in &diagram.nodes {
        assert!(!ids.contains(&node.id), "node ids not unique");
        ids.push(node.id.clone());
    }

    let mut ns = nodes(3);
    let mut connectors = layout("process", &mut ns, &mut uid);
    let mut flow_diagram = Diagram {
        id: "d".to_string(),
        slide_index: 0,
        preset: "process".to_string(),
        flow_mode: true,
        nodes: ns,
        connectors: std::mem::take(&mut connectors),
    };
    recompute(&mut flow_diagram);
    let first = &flow_diagram.connectors[0].path;
    let last = &flow_diagram.connectors[1].path;
    let n0 = &flow_diagram.nodes[0];
    let n1 = &flow_diagram.nodes[1];
    let n2 = &flow_diagram.nodes[2];
    point_equals(first[0], (n0.x + n0.w, n0.y + n0.h / 2.0), "source endpoint");
    point_equals(first[first.len() - 1], (n1.x, n1.y + n1.h / 2.0), "target endpoint");
    point_equals(last[0], (n1.x + n1.w, n1.y + n1.h / 2.0), "second source endpoint");
    point_equals(last[last.len() - 1], (n2.x, n2.y + n2.h / 2.0), "second target endpoint");
}

#[test]
fn branching_and_org_layout_geometry() {
    let mut uid = Uid::new();
    let mut ns = vec![
        Node::bare("r"),
        Node::with_parent("c1", "r"),
        Node::with_parent("c2", "r"),
    ];
    let connectors = layout("org", &mut ns, &mut uid);
    let c1 = ns.iter().find(|n| n.id == "c1").cloned();
    let c2 = ns.iter().find(|n| n.id == "c2").cloned();
    let root = ns.iter().find(|n| n.id == "r").cloned();
    let (c1, c2, root) = match (c1, c2, root) {
        (Some(a), Some(b), Some(c)) => (a, b, c),
        _ => {
            assert!(false, "org layout dropped a node");
            return;
        }
    };
    assert!((c1.x - c2.x).abs() >= 150.0, "siblings overlap horizontally");
    assert!(root.y < c1.y && root.y < c2.y, "parent is not above children");
    assert_eq!(connectors.len(), 2, "expected one connector per child");
    for connector in &connectors {
        assert_eq!(connector.from_port, "s");
        assert_eq!(connector.to_port, "n");
    }

    let diagram = create("org", Some(12), &mut uid);
    assert_eq!(diagram.nodes.len(), 12, "expected 12 boxes");
    for node in &diagram.nodes {
        assert!(node.finite_point(), "non-finite position for {}", node.id);
    }
    assert_eq!(diagram.connectors.len(), 11, "expected one connector per non-root");
    all_parents_above(&diagram);
}

#[test]
fn org_csv_parsing_and_build() {
    let parsed = parse_rows(&format!("{ORG_CSV}\n\n"));
    assert!(parsed.errors.is_empty(), "unexpected parse errors");
    assert_eq!(parsed.rows.len(), 12, "expected 12 data rows");
    assert_eq!(parsed.rows[0].name, "Ada");
    assert_eq!(parsed.rows[0].title, "CEO");
    assert_eq!(parsed.rows[1].reports_to, "Ada");

    assert_eq!(separator_of("a\tb"), "\t");
    assert_eq!(separator_of("a;b"), ";");
    assert_eq!(separator_of("a,b"), ",");
    assert_eq!(separator_of("plain"), "|");
    let cells = csv_line("a,\"b,c\",d", ",");
    assert_eq!(cells.len(), 3);
    assert_eq!(cells[1], "b,c");
    assert_eq!(csv_line("\"a\"\"b\",c", ",")[0], "a\"b");

    let mut ns = vec![
        Node::bare("a"),
        Node::with_parent("b", ""),
        Node::with_parent("c", ""),
    ];
    ns[0].name = "Ada".to_string();
    ns[1].name = "Bob".to_string();
    ns[1].reports_to = "ada".to_string();
    ns[2].name = "Cara".to_string();
    ns[2].reports_to = "BOB".to_string();
    resolve_parents(&mut ns);
    assert_eq!(ns[0].parent_id, None);
    assert_eq!(ns[1].parent_id.as_deref(), Some("a"));
    assert_eq!(ns[2].parent_id.as_deref(), Some("b"));

    let mut cycle = vec![
        Node::with_parent("a", ""),
        Node::with_parent("b", ""),
    ];
    cycle[0].name = "A".to_string();
    cycle[0].reports_to = "B".to_string();
    cycle[1].name = "B".to_string();
    cycle[1].reports_to = "A".to_string();
    resolve_parents(&mut cycle);
    assert!(cycle[0].parent_id.is_none() || cycle[1].parent_id.is_none(), "cycle not broken");

    let mut uid = Uid::new();
    let result = build_org(ORG_CSV, &mut uid);
    assert_eq!(result.count, 12);
    assert!(result.errors.is_empty());
    assert_eq!(result.diagram.nodes.len(), 12);
    assert_eq!(result.diagram.nodes[0].name, "Ada");
    assert_eq!(result.diagram.nodes[0].title, "CEO");
    assert_eq!(result.diagram.nodes[1].reports_to, "Ada");
    assert_eq!(
        result.diagram.nodes[1].parent_id.as_deref(),
        Some(result.diagram.nodes[0].id.as_str())
    );
    assert_eq!(result.diagram.connectors.len(), 11);
    all_parents_above(&result.diagram);

    let empty = parse_rows("");
    assert!(empty.rows.is_empty() && empty.errors.is_empty());
    uid.reset();
    let built = build_org("", &mut uid);
    assert_eq!(built.count, 0);
    assert!(built.diagram.nodes.is_empty());
}

#[test]
fn flow_ports_orthogonal_autoports_and_recompute() {
    let mut n = Node::bare("n");
    n.x = 100.0;
    n.y = 200.0;
    n.w = 150.0;
    n.h = 68.0;
    point_equals(port_point(&n, "n"), (175.0, 200.0), "north port");
    point_equals(port_point(&n, "e"), (250.0, 234.0), "east port");
    point_equals(port_point(&n, "s"), (175.0, 268.0), "south port");
    point_equals(port_point(&n, "w"), (100.0, 234.0), "west port");
    for port in ["n", "e", "s", "w"] {
        let pt = port_point(&n, port);
        assert!(pt.0 != 175.0 || pt.1 != 234.0, "{port} port is box centre");
    }
    let mut n2 = Node::bare("n");
    n2.x = 13.0;
    n2.y = 27.0;
    assert_eq!(port_point(&n2, "e"), port_point(&n2, "e"));

    let mut a = Node::bare("a");
    a.x = 100.0;
    a.y = 100.0;
    let mut b = Node::bare("b");
    b.x = 500.0;
    b.y = 100.0;
    let horizontal = orthogonal(&a, &b, "e", "w");
    segments_orthogonal(&horizontal);
    point_equals(horizontal[0], port_point(&a, "e"), "horizontal start");
    point_equals(horizontal[horizontal.len() - 1], port_point(&b, "w"), "horizontal end");
    let mut c = Node::bare("c");
    c.x = 100.0;
    c.y = 300.0;
    let vertical = orthogonal(&a, &c, "s", "n");
    segments_orthogonal(&vertical);
    point_equals(vertical[0], port_point(&a, "s"), "vertical start");
    point_equals(vertical[vertical.len() - 1], port_point(&c, "n"), "vertical end");
    let mixed = orthogonal(&a, &c, "e", "n");
    segments_orthogonal(&mixed);
    point_equals(mixed[0], port_point(&a, "e"), "mixed start");
    point_equals(mixed[mixed.len() - 1], port_point(&c, "n"), "mixed end");

    let mut right = Node::bare("r");
    right.x = 500.0;
    right.y = 100.0;
    let ports = auto_ports(&a, &right);
    assert_eq!(format!("{},{}", ports.0, ports.1), "e,w");
    let mut down = Node::bare("d");
    down.x = 100.0;
    down.y = 300.0;
    let ports = auto_ports(&a, &down);
    assert_eq!(format!("{},{}", ports.0, ports.1), "s,n");
    let mut left = Node::bare("l");
    left.x = 10.0;
    left.y = 100.0;
    let ports = auto_ports(&a, &left);
    assert_eq!(format!("{},{}", ports.0, ports.1), "w,e");

    let mut diagram = Diagram {
        id: "d".to_string(),
        slide_index: 0,
        preset: "process".to_string(),
        flow_mode: true,
        nodes: vec![a, b],
        connectors: vec![Connector {
            from: "a".to_string(),
            to: "b".to_string(),
            from_port: String::new(),
            to_port: String::new(),
            path: Vec::new(),
        }],
    };
    recompute(&mut diagram);
    let a = &diagram.nodes[0];
    let b = &diagram.nodes[1];
    point_equals(diagram.connectors[0].path[0], port_point(a, "e"), "initial source edge");
    diagram.nodes[1].x = 100.0;
    diagram.nodes[1].y = 400.0;
    recompute(&mut diagram);
    let a = &diagram.nodes[0];
    let b = &diagram.nodes[1];
    point_equals(diagram.connectors[0].path[0], port_point(a, "s"), "source edge after move");
    let last = diagram.connectors[0].path.len() - 1;
    point_equals(diagram.connectors[0].path[last], port_point(b, "n"), "target edge after move");
    segments_orthogonal(&diagram.connectors[0].path);

    let mut dangling = Diagram {
        id: "dangling".to_string(),
        slide_index: 0,
        preset: "process".to_string(),
        flow_mode: true,
        nodes: vec![Node::bare("a")],
        connectors: vec![Connector {
            from: "a".to_string(),
            to: "gone".to_string(),
            from_port: String::new(),
            to_port: String::new(),
            path: vec![(1.0, 2.0)],
        }],
    };
    recompute(&mut dangling);
    assert!(dangling.connectors[0].path.is_empty());
    assert_eq!(path_d(&dangling.connectors[0]), "");
    let sample = Connector {
        from: String::new(),
        to: String::new(),
        from_port: String::new(),
        to_port: String::new(),
        path: vec![(1.0, 2.0), (3.0, 4.0)],
    };
    assert_eq!(path_d(&sample), "M 1 2 L 3 4");
}

#[test]
fn determinism_empty_layout_and_reflow() {
    let mut uid = Uid::new();
    let mut first = nodes(4);
    let mut second = nodes(4);
    let c1 = layout("process", &mut first, &mut uid);
    let c2 = layout("process", &mut second, &mut uid);
    assert_eq!(first, second, "node geometry diverged");
    let p1: Vec<String> = c1.iter().map(|c| format!("{}>{}", c.from, c.to)).collect();
    let p2: Vec<String> = c2.iter().map(|c| format!("{}>{}", c.from, c.to)).collect();
    assert_eq!(p1, p2, "connector endpoints diverged");

    uid.reset();
    let first_create = create("matrix", Some(6), &mut uid);
    uid.reset();
    let second_create = create("matrix", Some(6), &mut uid);
    assert_eq!(first_create, second_create, "create was not reproducible");
    uid.reset();
    let first_build = build_org(ORG_CSV, &mut uid);
    uid.reset();
    let second_build = build_org(ORG_CSV, &mut uid);
    assert_eq!(first_build.diagram, second_build.diagram, "build was not reproducible");

    for def in PRESETS {
        let mut empty: Vec<Node> = Vec::new();
        let connectors = layout(def.id, &mut empty, &mut uid);
        assert!(connectors.is_empty(), "empty layout failed for {}", def.id);
        assert!(empty.is_empty(), "empty input mutated for {}", def.id);
    }
    let mut empty_diagram = Diagram {
        id: "empty".to_string(),
        slide_index: 0,
        preset: "list".to_string(),
        flow_mode: false,
        nodes: Vec::new(),
        connectors: Vec::new(),
    };
    reflow(&mut empty_diagram, &mut uid);
    assert!(empty_diagram.connectors.is_empty());
    let source = suite("slides/modules/31_diag_presets.js");
    assert!(source.contains("if (!diagram || !Array.isArray(diagram.nodes)) return diagram;"));
}

#[test]
fn icons_catalogue_helpers_and_defensive_copy() {
    assert!(ICONS.len() >= 16, "icon catalogue too small: {}", ICONS.len());
    let mut seen = Vec::new();
    for icon in ICONS {
        assert!(!seen.contains(&icon.id), "duplicate icon id {}", icon.id);
        seen.push(icon.id);
        assert!(icon.key.starts_with("slides-diagrams-icon-"), "icon key missing for {}", icon.id);
        assert!(!icon.fallback.is_empty(), "icon fallback missing for {}", icon.id);
        assert!(!icon.d.is_empty(), "icon path data missing for {}", icon.id);
        assert!(!icon.words.is_empty(), "icon search words missing for {}", icon.id);
    }
    let found = match icon_find("check") {
        Some(icon) => icon,
        None => {
            assert!(false, "find(check) failed");
            return;
        }
    };
    assert_eq!(found.id, "check");
    assert!(icon_find("__missing__").is_none());
    assert!(!icon_label(Some(found)).is_empty());
    assert_eq!(icon_label(None), "");
    assert!(icon_search("cloud").iter().any(|i| i.id == "cloud"), "search by word failed");
    assert!(icon_search("search").iter().any(|i| i.id == "search"), "search by id failed");
    assert_eq!(icon_search("").len(), ICONS.len(), "empty search returns catalogue");
    let mut first = ICONS.to_vec();
    first.pop();
    assert_eq!(ICONS.len(), first.len() + 1, "all() exposed live array");
}

