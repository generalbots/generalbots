//! Rust botcheck regression for #4261 — native PPTX chart/diagram graphs.
//!
//! The pinned reference files (chart-picture-bg, bar-chart and SmartArt) share
//! one contract: an unrelated title edit patches the owning slide XML while
//! the embedded workbook, chart style/colours, diagram data/layout/style/
//! colours/drawing parts and their relationship owners stay byte-identical.
//! The negative control removes only the embedded workbook part or only the
//! diagram data relationship; the semantic comparator must reject both even
//! though the cached chart text and slide XML still render.

use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use support::{unique_temp_dir, zip_stored, ZipBuildEntry};

#[path = "../src/bin/bottest_support/mod.rs"]
mod support;

const BIN: &str = env!("CARGO_BIN_EXE_bottest-fidelity");

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn source(relative: &str) -> String {
    let root = repo_root();
    fs::read_to_string(root.join(relative))
        .unwrap_or_else(|error| panic!("cannot read {relative}: {error}"))
}

fn has(text: &str, needle: &str, label: &str) {
    assert!(text.contains(needle), "{label}: expected `{needle}`");
}

fn lacks(text: &str, needle: &str, label: &str) {
    assert!(!text.contains(needle), "{label}: unexpected `{needle}`");
}

fn run(args: &[&str]) -> Output {
    Command::new(BIN)
        .args(args)
        .output()
        .unwrap_or_else(|error| panic!("cannot run {BIN}: {error}"))
}

fn write_file(path: &Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap_or_else(|error| {
            panic!("mkdir {}: {error}", parent.display())
        });
    }
    fs::write(path, bytes).unwrap_or_else(|error| {
        panic!("write {}: {error}", path.display())
    });
}

fn read_json(path: &Path) -> Value {
    let text = fs::read_to_string(path)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()));
    serde_json::from_str(&text)
        .unwrap_or_else(|error| panic!("invalid JSON in {}: {error}", path.display()))
}

fn zip(entries: Vec<(String, Vec<u8>)>) -> Vec<u8> {
    let built: Vec<ZipBuildEntry> = entries
        .into_iter()
        .map(|(name, data)| ZipBuildEntry { name, data })
        .collect();
    zip_stored(&built, 0o644u32 << 16)
}

/// Minimal package carrying a cached chart with an embedded workbook, chart
/// style/colours parts and a five-part drawing SmartArt diagram.
fn native_graph_pptx(mutate: impl FnOnce(&mut Vec<(String, Vec<u8>)>)) -> Vec<u8> {
    let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
    let mut add = |name: &str, body: &str| {
        entries.push((name.to_string(), body.as_bytes().to_vec()));
    };

    add(
        "[Content_Types].xml",
        concat!(
            "<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">",
            "<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>",
            "<Default Extension=\"xml\" ContentType=\"application/xml\"/>",
            "<Override PartName=\"/ppt/presentation.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml\"/>",
            "<Override PartName=\"/ppt/slides/slide1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slide+xml\"/>",
            "</Types>"
        ),
    );
    add(
        "_rels/.rels",
        concat!(
            "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">",
            "<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"ppt/presentation.xml\"/>",
            "</Relationships>"
        ),
    );
    add(
        "ppt/presentation.xml",
        concat!(
            "<p:presentation xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\" ",
            "xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">",
            "<p:sldIdLst><p:sldId id=\"256\" r:id=\"rId1\"/></p:sldIdLst></p:presentation>"
        ),
    );
    add(
        "ppt/_rels/presentation.xml.rels",
        concat!(
            "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">",
            "<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide\" Target=\"slides/slide1.xml\"/>",
            "</Relationships>"
        ),
    );
    add(
        "ppt/slides/slide1.xml",
        concat!(
            "<p:sld xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\" ",
            "xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" ",
            "xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" ",
            "xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\" ",
            "xmlns:dgm=\"http://schemas.openxmlformats.org/drawingml/2006/diagram\">",
            "<p:cSld><p:spTree>",
            "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Title 1\"/><p:cNvSpPr txBox=\"1\"/><p:nvPr/></p:nvSpPr>",
            "<p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"5080000\" cy=\"635000\"/></a:xfrm>",
            "<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom><a:noFill/></p:spPr>",
            "<p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>Board review 03</a:t></a:r></a:p></p:txBody></p:sp>",
            "<p:graphicFrame><p:xfrm><a:off x=\"635000\" y=\"1270000\"/><a:ext cx=\"3810000\" cy=\"2286000\"/></p:xfrm>",
            "<a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/chart\">",
            "<c:chart r:id=\"rIdChart\"/></a:graphicData></a:graphic></p:graphicFrame>",
            "<p:graphicFrame><p:xfrm><a:off x=\"4572000\" y=\"1270000\"/><a:ext cx=\"3810000\" cy=\"2286000\"/></p:xfrm>",
            "<a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/diagram\">",
            "<dgm:relIds r:dm=\"rIdData\" r:lo=\"rIdLayout\" r:qs=\"rIdQuick\" r:cs=\"rIdColors\"/>",
            "</a:graphicData></a:graphic></p:graphicFrame>",
            "</p:spTree></p:cSld></p:sld>"
        ),
    );
    add(
        "ppt/slides/_rels/slide1.xml.rels",
        concat!(
            "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">",
            "<Relationship Id=\"rIdChart\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart\" Target=\"../charts/chart1.xml\"/>",
            "<Relationship Id=\"rIdData\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/diagramData\" Target=\"../diagrams/data1.xml\"/>",
            "<Relationship Id=\"rIdLayout\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/diagramLayout\" Target=\"../diagrams/layout1.xml\"/>",
            "<Relationship Id=\"rIdQuick\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/diagramQuickStyle\" Target=\"../diagrams/quickStyle1.xml\"/>",
            "<Relationship Id=\"rIdColors\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/diagramColors\" Target=\"../diagrams/colors1.xml\"/>",
            "<Relationship Id=\"rIdDrawing\" Type=\"http://schemas.microsoft.com/office/2007/relationships/diagramDrawing\" Target=\"../diagrams/drawing1.xml\"/>",
            "</Relationships>"
        ),
    );
    add(
        "ppt/charts/chart1.xml",
        concat!(
            "<c:chartSpace xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\" ",
            "xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" ",
            "xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">",
            "<c:chart><c:title><c:tx><c:rich><a:bodyPr/><a:lstStyle/>",
            "<a:p xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\">",
            "<a:r><a:t>Cached chart</a:t></a:r></a:p></c:rich></c:tx></c:title>",
            "<c:plotArea><c:barChart><c:barDir val=\"col\"/><c:grouping val=\"clustered\"/>",
            "<c:ser><c:idx val=\"0\"/><c:order val=\"0\"/><c:tx><c:v>Revenue</c:v></c:tx>",
            "<c:cat><c:strRef><c:strCache><c:ptCount val=\"1\"/><c:pt idx=\"0\"><c:v>Q1</c:v></c:pt></c:strCache></c:strRef></c:cat>",
            "<c:val><c:numRef><c:numCache><c:formatCode>General</c:formatCode><c:ptCount val=\"1\"/>",
            "<c:pt idx=\"0\"><c:v>42</c:v></c:pt></c:numCache></c:numRef></c:val></c:ser>",
            "</c:barChart></c:plotArea><c:externalData r:id=\"rIdWorkbook\"><c:autoUpdate val=\"0\"/></c:externalData></c:chart>",
            "</c:chartSpace>"
        ),
    );
    add(
        "ppt/charts/_rels/chart1.xml.rels",
        concat!(
            "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">",
            "<Relationship Id=\"rIdStyle\" Type=\"http://schemas.microsoft.com/office/2011/relationships/chartStyle\" Target=\"style1.xml\"/>",
            "<Relationship Id=\"rIdChartColors\" Type=\"http://schemas.microsoft.com/office/2011/relationships/chartColorStyle\" Target=\"colors1.xml\"/>",
            "<Relationship Id=\"rIdWorkbook\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/package\" Target=\"../embeddings/Microsoft_Excel_Worksheet1.xlsx\"/>",
            "</Relationships>"
        ),
    );
    add(
        "ppt/charts/style1.xml",
        "<c:styleSheet xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\" name=\"style\"/>",
    );
    add(
        "ppt/charts/colors1.xml",
        "<c:colorStyle xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\" name=\"colors\"/>",
    );
    add(
        "ppt/diagrams/data1.xml",
        "<dgm:dataModel xmlns:dgm=\"http://schemas.openxmlformats.org/drawingml/2006/diagram\"><dgm:ptLst/></dgm:dataModel>",
    );
    add(
        "ppt/diagrams/layout1.xml",
        "<dgm:layoutDef xmlns:dgm=\"http://schemas.openxmlformats.org/drawingml/2006/diagram\" uniqueId=\"layout\"/>",
    );
    add(
        "ppt/diagrams/quickStyle1.xml",
        "<dgm:styleDef xmlns:dgm=\"http://schemas.openxmlformats.org/drawingml/2006/diagram\" uniqueId=\"quick\"/>",
    );
    add(
        "ppt/diagrams/colors1.xml",
        "<dgm:colorsDef xmlns:dgm=\"http://schemas.openxmlformats.org/drawingml/2006/diagram\" uniqueId=\"colors\"/>",
    );
    add(
        "ppt/diagrams/drawing1.xml",
        "<dsp:drawing xmlns:dsp=\"http://schemas.microsoft.com/office/drawing/2008/diagram\"/>",
    );
    entries.push((
        "ppt/embeddings/Microsoft_Excel_Worksheet1.xlsx".to_string(),
        b"inert synthetic workbook bytes".to_vec(),
    ));
    mutate(&mut entries);
    zip(entries)
}

#[test]
fn preserve_path_snapshots_and_verifies_native_graphs() {
    let preserve = source("botserver/crates/botslides/src/pptx/preserve.rs");
    has(
        &preserve,
        "GraphicGraphs::capture(original, &protected_parts)",
        "preserve snapshots surviving slide graphs before patching",
    );
    has(
        &preserve,
        "graphs.verify(&bytes)",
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
        "(model.charts > source.charts, \"chart\")",
        "a chart added by the editor is refused rather than regenerated over a source graph",
    );
}

#[test]
fn removed_workbook_and_diagram_data_relationship_fail_semantic_comparison() {
    let tmp = unique_temp_dir(Path::new("/tmp/opencode"), "office-4261-")
        .expect("temp dir");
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
    let roundtrip_text = String::from_utf8_lossy(&no_diagram_data);
    assert!(
        roundtrip_text.contains("ppt/diagrams/data1.xml")
            && roundtrip_text.contains("Board review 03"),
        "the negative control keeps the diagram part and unchanged slide title"
    );
}
