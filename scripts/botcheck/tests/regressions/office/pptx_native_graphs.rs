//! Rust botcheck regression for #4261 — native PPTX chart/diagram graphs.
//!
//! The pinned reference files (chart-picture-bg, bar-chart and SmartArt) share
//! one contract: an unrelated title edit patches the owning slide XML while
//! the embedded workbook, chart style/colours, diagram data/layout/style/
//! colours/drawing parts and their relationship owners stay byte-identical.
//! The negative control removes only the embedded workbook part or only the
//! diagram data relationship; the semantic comparator must reject both even
//! though the cached chart text and slide XML still render.

#[path = "../office/pptx_native_graphs_support/mod.rs"]
mod pptx_native_graphs_support;
#[path = "../../../src/bin/office_support/mod.rs"]
mod support;

use pptx_native_graphs_support::{
    expected_evidence, has, lacks, native_graph_pptx, part_sha256, read_json, run, source,
    write_file,
};
use serde_json::Value;
use std::fs;
use std::path::Path;
use support::unique_temp_dir;

#[test]
fn preserve_path_snapshots_and_verifies_native_graphs() {
    let preserve = [source("botserver/crates/botslides/src/pptx/preserve.rs"), source("botserver/crates/botslides/src/pptx/preserve_helpers.rs")].join("\n");
    has(
        &preserve,
        "GraphicGraphs::capture(original, &protected_parts)",
        "preserve snapshots surviving slide graphs before patching",
    );
    has(
        &preserve,
        "graphs.verify_with_chart_updates(&bytes, &chart_updates)",
        "preserve verifies graph parts and frame XML after patching",
    );
    has(
        &preserve,
        "PptxPatchWarning::NativeGraphIncomplete",
        "incomplete native graph is a typed refusal",
    );
    has(
        &preserve,
        "PptxPatchWarning::NativeGraphChanged",
        "a changed graph part or frame is a typed refusal",
    );
    lacks(
        &preserve,
        "export_to_pptx",
        "the preserve path never rebuilds a graph from cached model data",
    );
    lacks(
        &preserve,
        "chart_frame_xml",
        "the preserve path never emits a generated chart frame",
    );
    let graph = source("botserver/crates/botslides/src/pptx/graph.rs");
    has(
        &graph,
        "validate_chart_external_data",
        "chart external workbook relationship is resolved and validated",
    );
    let graph_parts = source("botserver/crates/botslides/src/pptx/graph_parts.rs");
    has(
        &graph_parts,
        "externalData",
        "chart externalData reference is followed",
    );
    has(&graph, "relIds", "SmartArt diagram relation set is read");
    has(
        &graph,
        "graph part {name} changed",
        "graph parts are compared byte for byte after the patch",
    );
    has(
        &graph,
        "native graphic frame XML changed",
        "the owning graphic frame XML must stay byte-identical",
    );
    let package = source("botserver/crates/botcore/src/office_zip/write.rs");
    has(
        &package,
        "raw_copy_file(entry)",
        "untouched chart/diagram/workbook entries are raw-copied",
    );
    let planning = source("botserver/crates/botslides/src/pptx/planning.rs");
    has(
        &planning,
        "(model.charts > source.charts && unmodelled_chart_added, \"chart\")",
        "a chart the editor cannot model is refused while a structured added chart is planned",
    );
    let chart_insert = source("botserver/crates/botslides/src/pptx/chart_insert.rs");
    has(
        &chart_insert,
        "chart_part_xml_with_workbook",
        "an inserted column chart reuses the native chart writer with an embedded workbook",
    );
    has(
        &chart_insert,
        "verify_workbook_values",
        "the inserted chart workbook is reparsed against the cached cells before publication",
    );
    let column_chart = source("botserver/crates/botslides/src/pptx/column_chart.rs");
    has(
        &column_chart,
        "pub fn build_column_chart",
        "the shared Rust column chart builder is compiled for native and WASM",
    );
    let graph_tests = source("botserver/crates/botslides/src/pptx/graph_tests.rs");
    has(
        &graph_tests,
        "preserve_path_keeps_chart_workbook_smartart_and_shared_media_byte_identical",
        "preserve_pptx is exercised on a chart, workbook, SmartArt and shared-media fixture",
    );
    has(
        &graph_tests,
        "preserve_path_refuses_a_missing_embedded_workbook",
        "the preserve path refuses a chart whose embedded workbook is missing",
    );
    has(
        &graph_tests,
        "preserve_path_refuses_a_missing_diagram_data_relationship",
        "the preserve path refuses a diagram whose data relationship is missing",
    );
    has(
        &graph_tests,
        "verify_rejects_changed_graph_part_frame_and_owner_edge",
        "the graph verifier rejects changed parts, frames and owner edges",
    );
    has(&graph, "#[test]", "graph.rs carries inline unit tests");
    let package_module = source("scripts/botcheck/src/bin/office_fidelity/package.rs");
    has(
        &package_module,
        "object_digests",
        "semantic comparison emits per-object before/after SHA-256 digests",
    );
    has(
        &package_module,
        "relationship_diff",
        "semantic comparison emits owner -> relationship -> target diffs",
    );
    let certify = source("scripts/botcheck/src/bin/office_fidelity/certify.rs");
    has(
        &certify,
        "owner_relationship_target_diff",
        "certification reports attach the owner -> relationship -> target diff",
    );
}

#[test]
fn removed_workbook_and_diagram_data_relationship_fail_semantic_comparison() {
    let tmp = unique_temp_dir(Path::new("/tmp/opencode"), "office-4261-").expect("temp dir");
    let baseline = native_graph_pptx(|_| {});

    let clean_orig = tmp.join("clean-orig");
    let clean_rt = tmp.join("clean-rt");
    write_file(&clean_orig.join("graphs.pptx"), &baseline);
    write_file(&clean_rt.join("graphs.pptx"), &baseline);
    let clean_json = tmp.join("clean.json");
    let output = run(&[
        "compare",
        "--original",
        clean_orig.to_str().unwrap_or(""),
        "--roundtrip",
        clean_rt.to_str().unwrap_or(""),
        "--threshold",
        "1",
        "--json",
        clean_json.to_str().unwrap_or(""),
    ]);
    assert!(
        output.status.success(),
        "unchanged native graph package must pass: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let clean = read_json(&clean_json);
    assert_eq!(clean["summary"]["passed"], Value::Bool(true));
    let clean_files = clean["files"].as_array().expect("clean files");
    assert_eq!(clean_files[0]["semantic_ok"], Value::Bool(true));
    assert_eq!(
        clean_files[0]["relationship_diff"]
            .as_array()
            .expect("relationship_diff array")
            .len(),
        0
    );

    // Negative 1: remove only the embedded workbook part. Cached chart text is
    // still present, but the chart relationship is now dangling.
    let no_workbook = native_graph_pptx(|entries| {
        entries.retain(|(name, _)| {
            name.as_str() != "ppt/embeddings/Microsoft_Excel_Worksheet1.xlsx"
        });
    });
    let wb_orig = tmp.join("wb-orig");
    let wb_rt = tmp.join("wb-rt");
    write_file(&wb_orig.join("graphs.pptx"), &baseline);
    write_file(&wb_rt.join("graphs.pptx"), &no_workbook);
    let wb_json = tmp.join("wb.json");
    let output = run(&[
        "compare",
        "--original",
        wb_orig.to_str().unwrap_or(""),
        "--roundtrip",
        wb_rt.to_str().unwrap_or(""),
        "--threshold",
        "1",
        "--json",
        wb_json.to_str().unwrap_or(""),
    ]);
    assert!(
        !output.status.success(),
        "missing embedded workbook must fail comparison"
    );
    let wb_report = fs::read_to_string(&wb_json).unwrap_or_default();
    assert!(
        wb_report.contains("Microsoft_Excel_Worksheet1.xlsx")
            && wb_report.contains("dangling-relationship"),
        "workbook removal must name the dangling chart relationship: {wb_report}"
    );
    let wb_json_value = read_json(&wb_json);
    assert_eq!(wb_json_value["summary"]["passed"], Value::Bool(false));
    assert!(
        String::from_utf8_lossy(&no_workbook).contains("Cached chart")
            && String::from_utf8_lossy(&baseline).contains("Cached chart"),
        "the negative control keeps the cached chart text"
    );

    // Negative 2: remove only rIdData from the slide relationship part, leaving
    // data1.xml on disk and `dgm:relIds r:dm="rIdData"` in the slide XML.
    let no_diagram_data = native_graph_pptx(|entries| {
        for (name, bytes) in entries.iter_mut() {
            if name.as_str() == "ppt/slides/_rels/slide1.xml.rels" {
                let xml = String::from_utf8_lossy(bytes).into_owned();
                let line = "<Relationship Id=\"rIdData\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/diagramData\" Target=\"../diagrams/data1.xml\"/>";
                *bytes = xml.replace(line, "").into_bytes();
            }
        }
    });
    let diagram_orig = tmp.join("diagram-orig");
    let diagram_rt = tmp.join("diagram-rt");
    write_file(&diagram_orig.join("graphs.pptx"), &baseline);
    write_file(&diagram_rt.join("graphs.pptx"), &no_diagram_data);
    let diagram_json = tmp.join("diagram.json");
    let output = run(&[
        "compare",
        "--original",
        diagram_orig.to_str().unwrap_or(""),
        "--roundtrip",
        diagram_rt.to_str().unwrap_or(""),
        "--threshold",
        "1",
        "--json",
        diagram_json.to_str().unwrap_or(""),
    ]);
    assert!(
        !output.status.success(),
        "missing diagram data relationship must fail comparison"
    );
    let diagram_report = fs::read_to_string(&diagram_json).unwrap_or_default();
    assert!(
        diagram_report.contains("relationship graph changed")
            && diagram_report.contains("ppt/slides/slide1.xml")
            && diagram_report.contains("diagramData")
            && diagram_report.contains("ppt/diagrams/data1.xml"),
        "diagram data relationship removal must be named: {diagram_report}"
    );
    let diagram_json_value = read_json(&diagram_json);
    assert_eq!(diagram_json_value["summary"]["passed"], Value::Bool(false));
    let diagram_file = &diagram_json_value["files"][0];
    let relationship_diff = diagram_file["relationship_diff"]
        .as_array()
        .expect("relationship_diff array");
    let expected_artifact = expected_evidence();
    assert_eq!(
        diagram_file["relationship_diff"],
        expected_artifact["negative_control_diagram_data_relationship_removed"]
            ["relationship_diff"],
        "the diagram negative control must attach the committed owner -> relationship -> target diff"
    );
    let removed_edge = relationship_diff
        .iter()
        .find(|edge| {
            edge["owner"] == Value::String("ppt/slides/slide1.xml".to_string())
                && edge["relationship_id"] == Value::String("rIdData".to_string())
        })
        .unwrap_or_else(|| {
            panic!("rIdData owner -> relationship -> target diff missing: {relationship_diff:?}")
        });
    assert_eq!(removed_edge["changed"], Value::Bool(true));
    assert_eq!(
        removed_edge["before_target"],
        Value::String("ppt/diagrams/data1.xml".to_string())
    );
    assert_eq!(removed_edge["after_target"], Value::Null);
    let diagram_objects = diagram_file["object_digests"]
        .as_array()
        .expect("object_digests array");
    let data_digest = diagram_objects
        .iter()
        .find(|digest| digest["path"] == Value::String("ppt/diagrams/data1.xml".to_string()))
        .expect("diagram data digest");
    assert_eq!(
        data_digest["identical"],
        Value::Bool(true),
        "the diagram part is still present and unchanged; only its owner edge vanished"
    );
    let chart_digest = diagram_objects
        .iter()
        .find(|digest| digest["path"] == Value::String("ppt/charts/chart1.xml".to_string()))
        .expect("chart digest");
    assert_eq!(chart_digest["identical"], Value::Bool(true));
    let roundtrip_text = String::from_utf8_lossy(&no_diagram_data);
    assert!(
        roundtrip_text.contains("ppt/diagrams/data1.xml")
            && roundtrip_text.contains("Board review 03"),
        "the negative control keeps the diagram part and unchanged slide title"
    );
}

#[test]
fn secondary_title_edit_emits_owner_relationship_target_diff_and_object_digests() {
    let tmp = unique_temp_dir(Path::new("/tmp/opencode"), "office-4261-evidence-")
        .expect("temp dir");
    let baseline = native_graph_pptx(|_| {});
    let edited = native_graph_pptx(|entries| {
        for (name, bytes) in entries.iter_mut() {
            if name.as_str() == "ppt/slides/slide1.xml" {
                let xml = String::from_utf8_lossy(bytes).into_owned();
                *bytes = xml
                    .replace("Board review 03", "Board review 04")
                    .into_bytes();
            }
        }
    });
    let original_dir = tmp.join("original");
    let roundtrip_dir = tmp.join("roundtrip");
    write_file(&original_dir.join("graphs.pptx"), &baseline);
    write_file(&roundtrip_dir.join("graphs.pptx"), &edited);
    let report_path = tmp.join("evidence.json");
    let output = run(&[
        "compare",
        "--original",
        original_dir.to_str().unwrap_or(""),
        "--roundtrip",
        roundtrip_dir.to_str().unwrap_or(""),
        "--threshold",
        "1",
        "--json",
        report_path.to_str().unwrap_or(""),
    ]);
    assert!(
        !output.status.success(),
        "the title edit is an XML delta for the direct comparator and must not silently pass"
    );
    let report = read_json(&report_path);
    let file = &report["files"][0];
    let expected_artifact = expected_evidence();
    assert_eq!(file["semantic_ok"], Value::Bool(false));
    assert_eq!(
        file["relationship_edges"],
        expected_artifact["relationship_edges"],
        "owner -> relationship -> target edges must match the committed artifact"
    );
    assert_eq!(file["relationship_diff"], expected_artifact["relationship_diff"]);
    assert_eq!(
        file["object_digests"],
        expected_artifact["object_digests"],
        "object digests must match the committed artifact"
    );
    assert_eq!(
        expected_artifact["native_evidence"]["status"],
        Value::String("not-run".to_string()),
        "native PowerPoint evidence is still explicitly not run offline"
    );
    let deltas = file["deltas"].as_array().expect("deltas array");
    assert_eq!(deltas.len(), 1, "only the slide XML changes: {deltas:?}");
    assert_eq!(deltas[0]["category"], Value::String("xml_part".to_string()));
    assert_eq!(
        deltas[0]["path"],
        Value::String("ppt/slides/slide1.xml".to_string())
    );
    assert_eq!(
        file["relationship_diff"]
            .as_array()
            .expect("relationship_diff array")
            .len(),
        0,
        "an unrelated title edit must not change any owner -> relationship -> target edge"
    );
    let edges = file["relationship_edges"]
        .as_array()
        .expect("relationship_edges array");
    let workbook_edge = edges
        .iter()
        .find(|edge| {
            edge["owner"] == Value::String("ppt/charts/chart1.xml".to_string())
                && edge["relationship_id"] == Value::String("rIdWorkbook".to_string())
        })
        .expect("chart workbook edge");
    assert_eq!(
        workbook_edge["before_target"],
        Value::String("ppt/embeddings/Microsoft_Excel_Worksheet1.xlsx".to_string())
    );
    assert_eq!(
        workbook_edge["after_target"],
        Value::String("ppt/embeddings/Microsoft_Excel_Worksheet1.xlsx".to_string())
    );
    assert_eq!(workbook_edge["changed"], Value::Bool(false));
    let diagram_edge = edges
        .iter()
        .find(|edge| {
            edge["owner"] == Value::String("ppt/slides/slide1.xml".to_string())
                && edge["relationship_id"] == Value::String("rIdData".to_string())
        })
        .expect("diagram data edge");
    assert_eq!(
        diagram_edge["before_target"],
        Value::String("ppt/diagrams/data1.xml".to_string())
    );
    assert_eq!(diagram_edge["changed"], Value::Bool(false));

    let digests = file["object_digests"].as_array().expect("object_digests array");
    let slide_digest = digests
        .iter()
        .find(|digest| digest["path"] == Value::String("ppt/slides/slide1.xml".to_string()))
        .expect("slide digest");
    assert_eq!(slide_digest["identical"], Value::Bool(false));
    assert_eq!(
        slide_digest["before_sha256"],
        Value::String(part_sha256(&baseline, "ppt/slides/slide1.xml"))
    );
    assert_eq!(
        slide_digest["after_sha256"],
        Value::String(part_sha256(&edited, "ppt/slides/slide1.xml"))
    );
    for part in [
        "ppt/charts/chart1.xml",
        "ppt/charts/style1.xml",
        "ppt/charts/colors1.xml",
        "ppt/embeddings/Microsoft_Excel_Worksheet1.xlsx",
        "ppt/diagrams/data1.xml",
        "ppt/diagrams/layout1.xml",
        "ppt/diagrams/quickStyle1.xml",
        "ppt/diagrams/colors1.xml",
        "ppt/diagrams/drawing1.xml",
    ] {
        let digest = digests
            .iter()
            .find(|digest| digest["path"] == Value::String(part.to_string()))
            .unwrap_or_else(|| panic!("digest for {part} missing"));
        assert_eq!(digest["identical"], Value::Bool(true), "{part} changed");
        assert_eq!(
            digest["before_sha256"],
            Value::String(part_sha256(&baseline, part)),
            "{part} before digest"
        );
        assert_eq!(
            digest["after_sha256"],
            Value::String(part_sha256(&edited, part)),
            "{part} after digest"
        );
        assert_eq!(digest["before_bytes"], digest["after_bytes"], "{part} size");
    }
}
