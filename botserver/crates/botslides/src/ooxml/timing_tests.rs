//! Behavioral #4260 contracts for the slide timing/shape index scan.
//!
//! The fixtures are independently authored synthetic slide XML carrying nested
//! groups, duplicate labels, paragraph targets, build order, connectors,
//! triggers, node dependencies, transitions and unknown extension XML. The
//! assertions check what the scanner resolves, not that source strings exist.

use std::collections::BTreeSet;

use super::scan_timing;

fn set(values: &[u32]) -> BTreeSet<u32> {
    values.iter().copied().collect()
}

fn ids(values: Option<&BTreeSet<u32>>) -> Vec<u32> {
    values
        .map(|set| set.iter().copied().collect())
        .unwrap_or_default()
}

fn complex_slide_xml() -> String {
    concat!(
        "<p:sld xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\" ",
        "xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\">",
        "<p:cSld><p:spTree>",
        "<p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>",
        "<p:grpSpPr/>",
        "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Title\"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr>",
        "<p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"127000\" cy=\"127000\"/></a:xfrm></p:spPr>",
        "<p:txBody><a:bodyPr/><a:p><a:r><a:t>Title</a:t></a:r></a:p></p:txBody></p:sp>",
        "<p:grpSp><p:nvGrpSpPr><p:cNvPr id=\"10\" name=\"OuterGroup\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>",
        "<p:grpSpPr><a:xfrm><a:off x=\"111\" y=\"222\"/><a:ext cx=\"333\" cy=\"444\"/>",
        "<a:chOff x=\"10\" y=\"20\"/><a:chExt cx=\"30\" cy=\"40\"/></a:xfrm></p:grpSpPr>",
        "<p:grpSp><p:nvGrpSpPr><p:cNvPr id=\"11\" name=\"InnerGroup\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>",
        "<p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"10\" cy=\"10\"/>",
        "<a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"10\" cy=\"10\"/></a:xfrm></p:grpSpPr>",
        "<p:sp><p:nvSpPr><p:cNvPr id=\"12\" name=\"Label A\"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr>",
        "<p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"12700\" cy=\"12700\"/></a:xfrm></p:spPr>",
        "<p:txBody><a:bodyPr/><a:p><a:r><a:t>Same</a:t></a:r></a:p>",
        "<a:p><a:r><a:t>Second</a:t></a:r></a:p></p:txBody></p:sp>",
        "</p:grpSp>",
        "<p:sp><p:nvSpPr><p:cNvPr id=\"13\" name=\"Label B\"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr>",
        "<p:spPr><a:xfrm><a:off x=\"12700\" y=\"0\"/><a:ext cx=\"12700\" cy=\"12700\"/></a:xfrm></p:spPr>",
        "<p:txBody><a:bodyPr/><a:p><a:r><a:t>Same</a:t></a:r></a:p></p:txBody></p:sp>",
        "</p:grpSp>",
        "<p:cxnSp><p:nvCxnSpPr><p:cNvPr id=\"20\" name=\"Connector 1\"/><p:cNvCxnSpPr>",
        "<a:stCxn id=\"2\" idx=\"0\"/><a:endCxn id=\"12\" idx=\"0\"/>",
        "</p:cNvCxnSpPr><p:nvPr/></p:nvCxnSpPr>",
        "<p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"12700\" cy=\"12700\"/></a:xfrm></p:spPr></p:cxnSp>",
        "<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id=\"30\" name=\"Chart 1\"/>",
        "<p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr>",
        "<p:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"25400\" cy=\"25400\"/></p:xfrm>",
        "<a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/chart\"/></a:graphic></p:graphicFrame>",
        "</p:spTree></p:cSld>",
        "<p:transition spd=\"slow\" advTm=\"5000\" advClick=\"0\"><p:fade dir=\"out\"/></p:transition>",
        "<p:timing><p:tnLst><p:par><p:cTn id=\"1\" dur=\"indefinite\"><p:childTnLst>",
        "<p:par><p:cTn id=\"2\" dur=\"500\"><p:childTnLst>",
        "<p:animEffect transition=\"in\" filter=\"fade\"><p:cBhvr><p:cTn id=\"3\" dur=\"500\"/>",
        "<p:tgtEl><p:spTgt spid=\"12\"><p:txEl><p:pRg st=\"1\" end=\"1\"/></p:txEl></p:spTgt></p:tgtEl>",
        "</p:cBhvr></p:animEffect>",
        "<p:animEffect transition=\"out\" filter=\"wipe\"><p:cBhvr><p:cTn id=\"4\" dur=\"250\"/>",
        "<p:tgtEl><p:spTgt spid=\"13\"/></p:tgtEl></p:cBhvr></p:animEffect>",
        "</p:childTnLst></p:cTn></p:par>",
        "<p:cond evt=\"onClick\" delay=\"100\"><p:tn val=\"3\"/><p:tgtEl><p:spTgt spid=\"2\"/></p:tgtEl></p:cond>",
        "</p:childTnLst></p:cTn></p:par></p:tnLst>",
        "<p:bldLst><p:bldP spid=\"12\" grpId=\"0\" build=\"p\"/>",
        "<p:bldGraphic spid=\"30\" grpId=\"1\" build=\"whole\"/></p:bldLst>",
        "<p:extLst><p:ext uri=\"{TEST-4260}\"><x:custom xmlns:x=\"urn:test\">keep</x:custom></p:ext></p:extLst>",
        "</p:timing></p:sld>"
    )
    .to_string()
}

#[test]
fn scan_timing_indexes_ids_groups_ranges_builds_connectors_triggers_and_transitions() {
    let info = scan_timing(&complex_slide_xml());
    let index = &info.shape_index;
    assert_eq!(index.len(), 8, "every nonvisual id is indexed: {index:?}");
    assert_eq!(index.get(&12).map(|entry| entry.object_type.as_str()), Some("sp"));
    assert_eq!(index.get(&12).map(|entry| entry.parent_groups.clone()), Some(vec![10, 11]));
    assert_eq!(index.get(&13).map(|entry| entry.parent_groups.clone()), Some(vec![10]));
    assert_eq!(index.get(&10).map(|entry| entry.object_type.as_str()), Some("grpSp"));
    assert_eq!(index.get(&11).map(|entry| entry.object_type.as_str()), Some("grpSp"));
    assert_eq!(index.get(&20).map(|entry| entry.object_type.as_str()), Some("cxnSp"));
    assert_eq!(
        index.get(&30).map(|entry| entry.object_type.as_str()),
        Some("graphicFrame")
    );
    let label_a = index.get(&12).expect("label A index");
    assert_eq!(label_a.content_signature, "sp|Label A|Same\nSecond");
    assert_eq!(label_a.stacking_order, 4);
    assert_eq!(index.get(&13).map(|entry| entry.stacking_order), Some(5));

    assert_eq!(info.targets, set(&[2, 12, 13, 30]));
    assert_eq!(info.builds, set(&[12, 30]));
    assert_eq!(info.paragraph_ranges.get(&12), Some(&vec![(1u32, 1u32)]));
    assert!(info.paragraph_edit_forbidden(12));
    assert!(!info.paragraph_edit_forbidden(13));
    assert_eq!(
        info.effect_targets
            .iter()
            .map(|target| (target.shape_id, target.timing_node, target.paragraph_ranges.clone()))
            .collect::<Vec<_>>(),
        vec![
            (12, Some(3), vec![(1, 1)]),
            (13, Some(4), Vec::new()),
            (2, Some(1), Vec::new()),
        ]
    );

    assert_eq!(info.build_order.len(), 2);
    assert_eq!(info.build_order[0].shape_id, 12);
    assert_eq!(info.build_order[0].group_id, Some(0));
    assert_eq!(info.build_order[0].kind, "bldP");
    assert_eq!(info.build_order[0].build.as_deref(), Some("p"));
    assert_eq!(info.build_order[1].shape_id, 30);
    assert_eq!(info.build_order[1].group_id, Some(1));
    assert_eq!(info.build_order[1].kind, "bldGraphic");
    assert_eq!(info.build_order[1].build.as_deref(), Some("whole"));

    assert_eq!(info.connectors.len(), 2);
    assert!(info.connectors.iter().all(|link| link.connector_id == Some(20)));
    assert!(info
        .connectors
        .iter()
        .any(|link| link.endpoint == "stCxn" && link.target_id == 2));
    assert!(info
        .connectors
        .iter()
        .any(|link| link.endpoint == "endCxn" && link.target_id == 12));
    assert_eq!(info.connector_targets, set(&[2, 12]));

    assert_eq!(info.triggers.len(), 1);
    let trigger = &info.triggers[0];
    assert_eq!(trigger.timing_node, Some(1));
    assert_eq!(trigger.event.as_deref(), Some("onClick"));
    assert_eq!(trigger.delay.as_deref(), Some("100"));
    assert_eq!(trigger.shape_id, Some(2));
    assert_eq!(trigger.referenced_node, Some(3));
    assert_eq!(info.trigger_targets, set(&[2]));

    let nodes: BTreeSet<u32> = [1, 2, 3, 4].into_iter().collect();
    assert_eq!(info.timing_nodes, nodes);
    assert_eq!(ids(info.timing_node_targets.get(&1)), vec![2, 12, 13]);
    assert_eq!(ids(info.timing_node_targets.get(&2)), vec![12, 13]);
    assert_eq!(ids(info.timing_node_targets.get(&3)), vec![12]);
    assert_eq!(ids(info.timing_node_targets.get(&4)), vec![13]);
    assert_eq!(ids(info.timing_node_refs.get(&1)), vec![3]);

    assert_eq!(info.transitions.len(), 1);
    let transition = &info.transitions[0];
    assert_eq!(transition.duration_ms, Some(5000));
    assert_eq!(transition.speed.as_deref(), Some("slow"));
    assert_eq!(transition.advance_on_click, Some(false));
    assert_eq!(transition.effect.as_deref(), Some("fade"));
    assert_eq!(transition.direction.as_deref(), Some("out"));
    assert_eq!(transition.attributes.get("advTm").map(String::as_str), Some("5000"));

    assert_eq!(info.referenced_shape_ids(), set(&[2, 12, 13, 30]));
    assert_eq!(info.highest_shape_id(), Some(30));
    let animated = info.dependency_summary(12);
    assert!(animated.referenced);
    assert_eq!(animated.object_type, Some("sp"));
    assert_eq!(animated.parent_groups.to_vec(), vec![10, 11]);
    assert_eq!(animated.content_signature, Some("sp|Label A|Same\nSecond"));
    assert_eq!(animated.stacking_order, Some(4));
    assert_eq!(animated.build_order, Some(0));
    assert_eq!(animated.transition_count, 1);
    assert_eq!(animated.trigger_count, 1);
    assert_eq!(animated.timing_node_link_count, 1);
    let group = info.dependency_summary(10);
    assert!(group.referenced, "removing a parent group detaches its targets");
    assert_eq!(group.object_type, Some("grpSp"));
    assert!(!info.dependency_summary(1).referenced);
    assert_eq!(info.dependency_summary(30).build_order, Some(1));
}

#[test]
fn scan_timing_scopes_repeated_shape_ids_to_each_slide() {
    let first = concat!(
        "<p:sld xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\" ",
        "xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\">",
        "<p:cSld><p:spTree><p:sp><p:nvSpPr><p:cNvPr id=\"5\" name=\"First\"/>",
        "<p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/>",
        "<a:ext cx=\"12700\" cy=\"12700\"/></a:xfrm></p:spPr>",
        "<p:txBody><a:bodyPr/><a:p><a:r><a:t>First</a:t></a:r></a:p></p:txBody></p:sp>",
        "</p:spTree></p:cSld><p:timing><p:tnLst><p:par><p:cTn id=\"1\">",
        "<p:childTnLst><p:animEffect><p:cBhvr><p:cTn id=\"2\"/>",
        "<p:tgtEl><p:spTgt spid=\"5\"/></p:tgtEl></p:cBhvr></p:animEffect>",
        "</p:childTnLst></p:cTn></p:par></p:tnLst><p:bldLst>",
        "<p:bldP spid=\"5\" grpId=\"0\" build=\"p\"/></p:bldLst></p:timing></p:sld>"
    );
    let second = concat!(
        "<p:sld xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\" ",
        "xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\">",
        "<p:cSld><p:spTree><p:sp><p:nvSpPr><p:cNvPr id=\"5\" name=\"Second\"/>",
        "<p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/>",
        "<a:ext cx=\"12700\" cy=\"12700\"/></a:xfrm></p:spPr>",
        "<p:txBody><a:bodyPr/><a:p><a:r><a:t>Second</a:t></a:r></a:p></p:txBody></p:sp>",
        "</p:spTree></p:cSld><p:timing><p:tnLst><p:par><p:cTn id=\"1\">",
        "<p:childTnLst><p:animEffect><p:cBhvr><p:cTn id=\"2\"/>",
        "<p:tgtEl><p:spTgt spid=\"5\"/></p:tgtEl></p:cBhvr></p:animEffect>",
        "</p:childTnLst></p:cTn></p:par></p:tnLst></p:timing></p:sld>"
    );
    let one = scan_timing(first);
    let two = scan_timing(second);
    assert_eq!(
        one.shape_index.get(&5).map(|entry| entry.content_signature.as_str()),
        Some("sp|First|First")
    );
    assert_eq!(
        two.shape_index.get(&5).map(|entry| entry.content_signature.as_str()),
        Some("sp|Second|Second")
    );
    assert_eq!(one.builds, set(&[5]));
    assert!(two.builds.is_empty());
    assert_eq!(one.highest_shape_id(), Some(5));
    assert_eq!(two.highest_shape_id(), Some(5));
}

#[test]
fn duplicate_or_malformed_persisted_ids_fail_closed_in_the_shape_index() {
    let duplicate = concat!(
        "<p:sld xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\">",
        "<p:cSld><p:spTree><p:sp><p:nvSpPr><p:cNvPr id=\"5\" name=\"Shape\"/>",
        "</p:nvSpPr></p:sp><p:pic><p:nvPicPr><p:cNvPr id=\"5\" name=\"Picture\"/>",
        "</p:nvPicPr></p:pic></p:spTree></p:cSld></p:sld>"
    );
    let info = scan_timing(duplicate);
    assert!(info.shape_index.is_empty(), "ambiguous ids must not index a guess");
    assert!(
        info.shape_identity_issue
            .as_ref()
            .is_some_and(|issue| issue.describe().contains("duplicate p:cNvPr/@id 5")),
        "{:?}",
        info.shape_identity_issue
    );

    let malformed = concat!(
        "<p:sld xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\">",
        "<p:cSld><p:spTree><p:sp><p:nvSpPr><p:cNvPr id=\"bad\" name=\"Shape\"/>",
        "</p:nvSpPr></p:sp></p:spTree></p:cSld></p:sld>"
    );
    let info = scan_timing(malformed);
    assert!(info.shape_index.is_empty(), "malformed ids must not index positionally");
    assert!(
        info.shape_identity_issue
            .as_ref()
            .is_some_and(|issue| issue.describe().contains("malformed p:cNvPr/@id")),
        "{:?}",
        info.shape_identity_issue
    );
}
