//! Shared fixture and report helpers for #4261 botcheck tests.

use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use super::support::{
    sha256_hex, zip_entries, zip_read_entry, zip_stored, ZipBuildEntry,
};

const BIN: &str = env!("CARGO_BIN_EXE_office-fidelity");

pub fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

pub fn source(relative: &str) -> String {
    let root = repo_root();
    fs::read_to_string(root.join(relative))
        .unwrap_or_else(|error| panic!("cannot read {relative}: {error}"))
}

pub fn has(text: &str, needle: &str, label: &str) {
    assert!(text.contains(needle), "{label}: expected `{needle}`");
}

pub fn lacks(text: &str, needle: &str, label: &str) {
    assert!(!text.contains(needle), "{label}: unexpected `{needle}`");
}

pub fn run(args: &[&str]) -> Output {
    Command::new(BIN)
        .args(args)
        .output()
        .unwrap_or_else(|error| panic!("cannot run {BIN}: {error}"))
}

pub fn write_file(path: &Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap_or_else(|error| {
            panic!("mkdir {}: {error}", parent.display())
        });
    }
    fs::write(path, bytes).unwrap_or_else(|error| {
        panic!("write {}: {error}", path.display())
    });
}

pub fn read_json(path: &Path) -> Value {
    let text = fs::read_to_string(path)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()));
    serde_json::from_str(&text)
        .unwrap_or_else(|error| panic!("invalid JSON in {}: {error}", path.display()))
}

pub fn expected_evidence() -> Value {
    read_json(
        &repo_root().join("scripts/botcheck/tests/fixtures/pptx_native_graph_evidence/expected_evidence.json"),
    )
}

pub fn zip(entries: Vec<(String, Vec<u8>)>) -> Vec<u8> {
    let built: Vec<ZipBuildEntry> = entries
        .into_iter()
        .map(|(name, data)| ZipBuildEntry { name, data })
        .collect();
    zip_stored(&built, 0o644u32 << 16)
}

pub fn part_sha256(package: &[u8], name: &str) -> String {
    let entries = zip_entries(package).expect("zip entries");
    let entry = entries
        .iter()
        .find(|entry| entry.name.as_str() == name)
        .unwrap_or_else(|| panic!("missing part {name}"));
    let bytes = zip_read_entry(package, entry).expect("read part");
    sha256_hex(&bytes)
}

/// Minimal package carrying a cached chart with an embedded workbook, chart
/// style/colours parts and a five-part drawing SmartArt diagram.
pub fn native_graph_pptx(mutate: impl FnOnce(&mut Vec<(String, Vec<u8>)>)) -> Vec<u8> {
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
