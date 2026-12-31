//! #4850 — process diagrams validate deterministically, export as native node
//! shapes with glued connectors, and share one text layout protocol.

use super::test_support::part;
use super::export_to_pptx;
use crate::diagram::{DiagramError, Port, DIAGRAM_VERSION};
use crate::diagram_codec;
use crate::types::*;
use chrono::Utc;

fn node(id: &str, text: &str, x: f64, y: f64) -> DiagramNode {
    DiagramNode {
        id: id.to_string(),
        text: text.to_string(),
        title: None,
        x: Some(x),
        y: Some(y),
        w: 150.0,
        h: 68.0,
        color: String::new(),
        icon: String::new(),
        level: 0,
        parent_id: None,
    }
}

fn edge(id: &str, from: &str, to: &str, from_port: &str, to_port: &str) -> DiagramConnector {
    DiagramConnector {
        id: id.to_string(),
        from: from.to_string(),
        to: to.to_string(),
        from_port: Some(from_port.to_string()),
        to_port: Some(to_port.to_string()),
    }
}

fn process_diagram(rename_middle: bool, move_middle: bool) -> ProcessDiagram {
    let middle_y = if move_middle { 220.0 } else { 56.0 };
    let middle_text = if rename_middle { "Check" } else { "Review" };
    ProcessDiagram {
        version: DIAGRAM_VERSION,
        id: "diagram-1".to_string(),
        preset: "process".to_string(),
        flow_mode: true,
        grouped: false,
        slide_index: Some(0),
        origin: Some(DiagramOrigin { x: 0.0, y: 0.0 }),
        nodes: vec![
            node("n1", "Draft", 40.0, 56.0),
            node("n2", middle_text, 224.0, middle_y),
            node("n3", "Publish", 408.0, 56.0),
        ],
        connectors: vec![
            edge("c1", "n1", "n2", "e", "w"),
            edge("c2", "n2", "n3", "e", "w"),
        ],
    }
}

fn deck_with(diagram: Option<ProcessDiagram>) -> Presentation {
    Presentation {
        id: "deck-diagram".to_string(),
        name: "Diagram deck".to_string(),
        owner_id: "owner".to_string(),
        slides: vec![Slide {
            id: "s1".to_string(),
            layout: "blank".to_string(),
            elements: Vec::new(),
            background: SlideBackground::default(),
            hidden: false,
            notes: None,
            transition: None,
            transition_config: None,
            media: None,
            diagrams: diagram.into_iter().collect(),
            groups: Vec::new(),
            connectors: Vec::new(),
        }],
        theme: crate::utils::create_default_theme(),
        created_at: Utc::now(),
        updated_at: Utc::now(),
        source_bucket: None,
        source_path: None,
        slide_size: None,
        classification: None,
        sections: Vec::new(),
    }
}

#[test]
fn validator_rejects_invalid_graphs_with_typed_codes() {
    let mut duplicate_node = process_diagram(false, false);
    duplicate_node.nodes[1].id = "n1".to_string();
    assert_eq!(
        duplicate_node.layout_scene().expect_err("duplicate node").code(),
        "duplicate-node-id"
    );

    let mut duplicate_edge = process_diagram(false, false);
    duplicate_edge.connectors[1].id = "c1".to_string();
    assert_eq!(
        duplicate_edge.layout_scene().expect_err("duplicate edge").code(),
        "duplicate-edge-id"
    );

    let mut dangling = process_diagram(false, false);
    dangling.connectors[1].to = "missing".to_string();
    assert_eq!(
        dangling.layout_scene().expect_err("dangling edge").code(),
        "dangling-edge"
    );

    let mut self_loop = process_diagram(false, false);
    self_loop.connectors[1].to = "n2".to_string();
    assert_eq!(
        self_loop.layout_scene().expect_err("self loop").code(),
        "self-loop"
    );

    let mut bad_port = process_diagram(false, false);
    bad_port.connectors[0].from_port = Some("up".to_string());
    assert_eq!(
        bad_port.layout_scene().expect_err("invalid port").code(),
        "invalid-port"
    );

    let mut bad_version = process_diagram(false, false);
    bad_version.version = 99;
    assert_eq!(
        bad_version.layout_scene().expect_err("bad version").code(),
        "unsupported-diagram-version"
    );

    let mut bad_bounds = process_diagram(false, false);
    bad_bounds.nodes[0].w = f64::NAN;
    assert_eq!(
        bad_bounds.layout_scene().expect_err("bad bounds").code(),
        "invalid-bounds"
    );

    let diagram = process_diagram(false, false);
    assert_eq!(
        validate_slide_diagrams(&[diagram.clone(), diagram])
            .expect_err("duplicate diagrams")
            .code(),
        "duplicate-diagram-id"
    );
}

#[test]
fn layout_is_deterministic_and_preserves_moved_middle_geometry() {
    let diagram = process_diagram(true, true);
    let first = diagram.layout_scene().expect("valid fixture");
    let second = diagram.layout_scene().expect("repeat layout");
    assert_eq!(first, second, "same graph must reproduce identical geometry");
    assert_eq!(first.nodes[1].x, 224.0);
    assert_eq!(first.nodes[1].y, 220.0);
    assert_eq!(first.nodes[1].text, "Check");

    let edge_one = &first.edges[0];
    assert_eq!(edge_one.from_port, Port::East);
    assert_eq!(edge_one.to_port, Port::West);
    assert_eq!(edge_one.start, (190.0, 90.0));
    assert_eq!(edge_one.end, (224.0, 254.0));
    assert_eq!(
        edge_one.path,
        vec![(190.0, 90.0), (207.0, 90.0), (207.0, 254.0), (224.0, 254.0)]
    );
    let edge_two = &first.edges[1];
    assert_eq!(edge_two.start, (374.0, 254.0));
    assert_eq!(edge_two.end, (408.0, 90.0));
    assert_eq!(
        edge_two.path,
        vec![(374.0, 254.0), (391.0, 254.0), (391.0, 90.0), (408.0, 90.0)]
    );

    // Explicit user bounds and ports survive encoding unchanged.
    let nodes = diagram.to_node_inputs();
    let edges = diagram.to_edge_inputs();
    let encoded = diagram_codec::encode_diagram_request(&nodes, &edges);
    let planned = diagram_codec::layout_process_graph_text(&encoded);
    assert_eq!(planned, diagram_codec::encode_diagram_scene(&first));
    assert_eq!(
        diagram_codec::layout_process_graph_text(&encoded),
        planned,
        "text protocol must be deterministic"
    );
    assert_eq!(
        diagram_codec::layout_process_graph_text("bad\n"),
        "refused\tmalformed-encoding\n"
    );
}

#[test]
fn export_emits_ordinary_node_shapes_and_attached_connectors() {
    let deck = deck_with(Some(process_diagram(true, true)));
    let bytes = export_to_pptx(&deck).expect("valid diagram exports");
    let slide = part(&bytes, "ppt/slides/slide1.xml");
    assert_eq!(slide.matches("<p:sp>").count(), 3, "three editable node shapes");
    assert_eq!(slide.matches("<p:cxnSp>").count(), 2, "two connector shapes");
    assert!(slide.contains("<a:t>Draft</a:t>"));
    assert!(slide.contains("<a:t>Check</a:t>"));
    assert!(slide.contains("<a:t>Publish</a:t>"));

    // Emitted shape ids: nodes 2,3,4 followed by connectors 5,6.
    assert!(slide.contains("<a:stCxn id=\"2\" idx=\"3\"/>"));
    assert!(slide.contains("<a:endCxn id=\"3\" idx=\"1\"/>"));
    assert!(slide.contains("<a:stCxn id=\"3\" idx=\"3\"/>"));
    assert!(slide.contains("<a:endCxn id=\"4\" idx=\"1\"/>"));

    // Node frames follow the authored bounds (CSS px → EMU in 12 700s).
    assert!(slide.contains(
        "<a:off x=\"508000\" y=\"711200\"/><a:ext cx=\"1905000\" cy=\"863600\"/>"
    ));
    assert!(slide.contains(
        "<a:off x=\"2844800\" y=\"2794000\"/><a:ext cx=\"1905000\" cy=\"863600\"/>"
    ));
    // Edge endpoints equal the port points of the moved shape.
    assert!(slide.contains(
        "<a:xfrm><a:off x=\"2413000\" y=\"1143000\"/><a:ext cx=\"431800\" cy=\"2082800\"/></a:xfrm>"
    ));
    assert!(slide.contains(
        "<a:xfrm flipV=\"1\"><a:off x=\"4749800\" y=\"1143000\"/><a:ext cx=\"431800\" cy=\"2082800\"/></a:xfrm>"
    ));

    let timing = crate::ooxml::scan_timing(&slide);
    assert_eq!(timing.connectors.len(), 4, "two connectors, two endpoints each");
    let expected_targets: std::collections::BTreeSet<u32> =
        [2u32, 3, 4].into_iter().collect();
    assert_eq!(
        timing.connector_targets, expected_targets,
        "every endpoint resolves to an emitted node shape id"
    );
    assert_eq!(
        timing.shape_index.get(&5).map(|entry| entry.object_type.as_str()),
        Some("cxnSp")
    );
}

#[test]
fn export_refuses_invalid_diagram_instead_of_dropping_it() {
    let mut diagram = process_diagram(false, false);
    diagram.connectors[1].to = "gone".to_string();
    let deck = deck_with(Some(diagram));
    let message = match export_to_pptx(&deck) {
        Ok(_) => panic!("invalid diagram must not export"),
        Err(error) => error,
    };
    assert!(message.contains("dangling-edge"), "{message}");
}

#[test]
fn duplicate_edge_and_node_ids_share_the_same_validation_on_slide() {
    let mut diagram = process_diagram(false, false);
    diagram.nodes.push(node("n1", "Duplicate", 10.0, 10.0));
    let error = validate_slide_diagrams(&[diagram]).expect_err("duplicate node");
    assert!(matches!(error, DiagramError::DuplicateNodeId { .. }));
    assert_eq!(error.code(), "duplicate-node-id");
}
