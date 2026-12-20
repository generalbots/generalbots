//! Regression coverage for #4263 and #4247. Redirecting a slide to the same-named layout on the other
//! master must fail at threshold 1 even though the slide XML, text and object
//! counts are identical. The only mutation is the slide → layout relationship.

#[path = "../../../src/bin/office_support/mod.rs"]
mod support;

use serde_json::Value;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use support::{unique_temp_dir, zip_stored, ZipBuildEntry};

const BIN: &str = env!("CARGO_BIN_EXE_office-fidelity");
const P_NS: &str = "http://schemas.openxmlformats.org/presentationml/2006/main";
const A_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const R_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PKG_REL_NS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const CT_NS: &str = "http://schemas.openxmlformats.org/package/2006/content-types";

fn rels(items: &[(&str, &str, &str)]) -> Vec<u8> {
    let mut body = String::new();
    for (id, kind, target) in items {
        body.push_str(&format!(
            "<Relationship Id=\"{id}\" Type=\"{R_NS}/{kind}\" Target=\"{target}\"/>"
        ));
    }
    format!("<Relationships xmlns=\"{PKG_REL_NS}\">{body}</Relationships>").into_bytes()
}

fn layout(name: &str) -> Vec<u8> {
    format!(
        "<p:sldLayout xmlns:p=\"{P_NS}\" xmlns:a=\"{A_NS}\" showMasterSp=\"1\">\
         <p:cSld name=\"{name}\"><p:spTree/></p:cSld></p:sldLayout>"
    )
    .into_bytes()
}

fn master(name: &str) -> Vec<u8> {
    format!(
        "<p:sldMaster xmlns:p=\"{P_NS}\" xmlns:a=\"{A_NS}\">\
         <p:cSld name=\"{name}\"><p:spTree/></p:cSld></p:sldMaster>"
    )
    .into_bytes()
}

fn theme(name: &str) -> Vec<u8> {
    format!("<a:theme xmlns:a=\"{A_NS}\" name=\"{name}\"><a:themeElements/></a:theme>").into_bytes()
}

/// Two masters with same-named layouts. `redirect` changes only slide1's
/// layout target from master A's layout1 to master B's layout4.
fn mixed_template(redirect: bool) -> Vec<u8> {
    let office = "officeDocument";
    let slide = "slide";
    let master_rel = "slideMaster";
    let layout_rel = "slideLayout";
    let theme_rel = "theme";
    let presentation = format!(
        "<p:presentation xmlns:p=\"{P_NS}\" xmlns:r=\"{R_NS}\"><p:sldMasterIdLst>\
         <p:sldMasterId id=\"2147483648\" r:id=\"rId1\"/>\
         <p:sldMasterId id=\"2147483649\" r:id=\"rId2\"/></p:sldMasterIdLst>\
         <p:sldIdLst><p:sldId id=\"256\" r:id=\"rId3\"/></p:sldIdLst></p:presentation>"
    );
    let slide_xml = format!(
        "<p:sld xmlns:p=\"{P_NS}\" xmlns:a=\"{A_NS}\" xmlns:r=\"{R_NS}\"><p:cSld><p:spTree>\
         <p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Title 1\"/><p:cNvSpPr/>\
         <p:nvPr><p:ph type=\"title\"/></p:nvPr></p:nvSpPr>\
         <p:spPr><a:xfrm><a:off x=\"635000\" y=\"381000\"/><a:ext cx=\"10160000\" cy=\"1270000\"/></a:xfrm></p:spPr>\
         <p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>Same title</a:t></a:r></a:p></p:txBody></p:sp>\
         </p:spTree></p:cSld></p:sld>"
    );
    let target = if redirect {
        "../slideLayouts/slideLayout4.xml"
    } else {
        "../slideLayouts/slideLayout1.xml"
    };
    let entries = vec![
        ("[Content_Types].xml".to_string(), format!("<Types xmlns=\"{CT_NS}\"/>").into_bytes()),
        (
            "_rels/.rels".to_string(),
            rels(&[("rId1", office, "ppt/presentation.xml")]),
        ),
        ("ppt/presentation.xml".to_string(), presentation.into_bytes()),
        (
            "ppt/_rels/presentation.xml.rels".to_string(),
            rels(&[
                ("rId1", master_rel, "slideMasters/slideMaster1.xml"),
                ("rId2", master_rel, "slideMasters/slideMaster2.xml"),
                ("rId3", slide, "slides/slide1.xml"),
            ]),
        ),
        ("ppt/slides/slide1.xml".to_string(), slide_xml.into_bytes()),
        (
            "ppt/slides/_rels/slide1.xml.rels".to_string(),
            rels(&[("rId1", layout_rel, target)]),
        ),
        ("ppt/slideLayouts/slideLayout1.xml".to_string(), layout("Title Only")),
        ("ppt/slideLayouts/slideLayout4.xml".to_string(), layout("Title Only")),
        (
            "ppt/slideLayouts/_rels/slideLayout1.xml.rels".to_string(),
            rels(&[("rId1", master_rel, "../slideMasters/slideMaster1.xml")]),
        ),
        (
            "ppt/slideLayouts/_rels/slideLayout4.xml.rels".to_string(),
            rels(&[("rId1", master_rel, "../slideMasters/slideMaster2.xml")]),
        ),
        ("ppt/slideMasters/slideMaster1.xml".to_string(), master("A Master")),
        ("ppt/slideMasters/slideMaster2.xml".to_string(), master("B Master")),
        (
            "ppt/slideMasters/_rels/slideMaster1.xml.rels".to_string(),
            rels(&[
                ("rId1", layout_rel, "../slideLayouts/slideLayout1.xml"),
                ("rId2", theme_rel, "../theme/theme1.xml"),
            ]),
        ),
        (
            "ppt/slideMasters/_rels/slideMaster2.xml.rels".to_string(),
            rels(&[
                ("rId1", layout_rel, "../slideLayouts/slideLayout4.xml"),
                ("rId2", theme_rel, "../theme/theme2.xml"),
            ]),
        ),
        ("ppt/theme/theme1.xml".to_string(), theme("Aurora")),
        ("ppt/theme/theme2.xml".to_string(), theme("Ember")),
    ];
    let built: Vec<ZipBuildEntry> = entries
        .into_iter()
        .map(|(name, data)| ZipBuildEntry { name, data })
        .collect();
    zip_stored(&built, 0o644u32 << 16)
}

fn write_file(path: &Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .unwrap_or_else(|error| panic!("mkdir {}: {error}", parent.display()));
    }
    fs::write(path, bytes).unwrap_or_else(|error| panic!("write {}: {error}", path.display()));
}

#[test]
fn same_named_layout_redirect_fails_threshold_one_with_identical_slide_text() {
    let original_bytes = mixed_template(false);
    let redirected_bytes = mixed_template(true);
    let tmp = unique_temp_dir(Path::new("/tmp/opencode"), "issue-4263-redirect-")
        .expect("temp dir");
    let original_dir = tmp.join("original");
    let roundtrip_dir = tmp.join("roundtrip");
    write_file(&original_dir.join("mixed.pptx"), &original_bytes);
    write_file(&roundtrip_dir.join("mixed.pptx"), &redirected_bytes);
    let report_path = tmp.join("report.json");
    let output = Command::new(BIN)
        .args([
            "--original",
            original_dir.to_str().unwrap_or_default(),
            "--roundtrip",
            roundtrip_dir.to_str().unwrap_or_default(),
            "--threshold",
            "1",
            "--json",
            report_path.to_str().unwrap_or_default(),
        ])
        .output()
        .unwrap_or_else(|error| panic!("cannot run {BIN}: {error}"));
    assert!(
        !output.status.success(),
        "a same-named layout redirect across masters must fail threshold 1: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let text = fs::read_to_string(&report_path).expect("report json");
    let report: Value = serde_json::from_str(&text).expect("valid report json");
    assert_eq!(report["summary"]["passed"], Value::Bool(false));
    assert_eq!(report["summary"]["semantic_failures"].as_u64(), Some(1));
    let files = report["files"].as_array().expect("files");
    assert_eq!(files.len(), 1);
    let file = &files[0];
    assert_eq!(file["semantic_ok"], Value::Bool(false));
    assert_eq!(file["passed"], Value::Bool(false));
    // `status` names the file-discovery result; semantic failure is reported
    // by the explicit fields below and at the report summary.
    assert_eq!(file["status"], "matched");
    assert!(file["score"].as_f64().unwrap_or(1.0) < 1.0);
    let deltas = file["deltas"].as_array().expect("deltas");
    let relationship_delta = deltas
        .iter()
        .find(|delta| delta["category"] == "relationship")
        .unwrap_or_else(|| panic!("relationship delta missing: {deltas:?}"));
    let message = relationship_delta["message"].as_str().unwrap_or("");
    assert!(message.contains("ppt/slides/slide1.xml"), "{message}");
    assert!(message.contains("slideLayout1.xml"), "{message}");
    assert!(message.contains("slideLayout4.xml"), "{message}");
    assert!(
        !deltas.iter().any(|delta| matches!(
            delta["category"].as_str(),
            Some("part_missing" | "part_extra" | "opaque_part" | "xml_part" | "picture" | "story" | "header" | "formula")
        )),
        "text/XML/object counts are identical; only relationships differ: {deltas:?}"
    );
    let edges = file["relationship_edges"].as_array().expect("relationship edges");
    assert!(
        edges.iter().any(|edge| {
            edge["owner"] == "ppt/slides/slide1.xml"
                && (edge["before_target"].as_str().unwrap_or("").contains("slideLayout1.xml")
                    || edge["after_target"].as_str().unwrap_or("").contains("slideLayout4.xml"))
        }),
        "relationship edges should expose the layout targets: {edges:?}"
    );
    let diffs = file["relationship_diff"]
        .as_array()
        .expect("relationship target diff");
    assert!(
        diffs.iter().any(|edge| {
            edge["owner"] == "ppt/slides/slide1.xml"
                && edge["type"].as_str().unwrap_or("").ends_with("/slideLayout")
                && edge["before_target"]
                    .as_str()
                    .unwrap_or("")
                    .ends_with("slideLayout1.xml")
                && edge["after_target"]
                    .as_str()
                    .unwrap_or("")
                    .ends_with("slideLayout4.xml")
        }),
        "relationship diff should record layout1 -> layout4: {diffs:?}"
    );
}
