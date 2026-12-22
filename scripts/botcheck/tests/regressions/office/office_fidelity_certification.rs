//! Rust botcheck #4246/#4247 checks: manifests, semantic rejection controls,
//! harmless packaging tolerance and explicit missing/unreadable failures.

#[path = "../../../src/bin/office_support/mod.rs"]
mod support;

use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use support::{crc32, unique_temp_dir, zip_entries, zip_read_entry, zip_stored, ZipBuildEntry};

const BIN: &str = env!("CARGO_BIN_EXE_office-fidelity");
const W_NS: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const R_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PKG_REL_NS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const CT_NS: &str = "http://schemas.openxmlformats.org/package/2006/content-types";
const S_NS: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const P_NS: &str = "http://schemas.openxmlformats.org/presentationml/2006/main";
const A_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn run(args: &[&str]) -> Output {
    Command::new(BIN)
        .args(args)
        .output()
        .unwrap_or_else(|e| panic!("cannot run {BIN}: {e}"))
}

fn stdout_json(output: &Output) -> Value {
    let text = String::from_utf8_lossy(&output.stdout);
    serde_json::from_str(&text)
        .unwrap_or_else(|e| panic!("binary did not emit JSON: {e}\nstdout={}\nstderr={}", text, String::from_utf8_lossy(&output.stderr)))
}

fn read_json(path: &Path) -> Value {
    let text = fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    serde_json::from_str(&text)
        .unwrap_or_else(|e| panic!("invalid JSON in {}: {e}", path.display()))
}

fn zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let built: Vec<ZipBuildEntry> = entries
        .iter()
        .map(|(name, data)| ZipBuildEntry {
            name: (*name).to_string(),
            data: data.to_vec(),
        })
        .collect();
    zip_stored(&built, 0o644u32 << 16)
}

/// Deterministic stored ZIP writer that keeps the caller's entry order so the
/// harmless-packaging check also proves ZIP ordering and compression changes
/// are ignored by the semantic comparator.
fn zip_ordered(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    let mut central: Vec<u8> = Vec::new();
    for (name, data) in entries {
        let name_bytes = name.as_bytes();
        let offset = out.len() as u32;
        let crc = crc32(data);
        let size = data.len() as u32;
        out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&33u16.to_le_bytes());
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(data);
        central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&33u16.to_le_bytes());
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&(0o644u32 << 16).to_le_bytes());
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(name_bytes);
    }
    let cd_offset = out.len() as u32;
    let cd_size = central.len() as u32;
    let count = entries.len() as u16;
    out.extend_from_slice(&central);
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

fn reverse_repack(bytes: &[u8]) -> Vec<u8> {
    let infos = zip_entries(bytes).expect("zip entries");
    let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
    for info in infos {
        let data = zip_read_entry(bytes, &info).expect("entry bytes");
        entries.push((info.name, data));
    }
    entries.reverse();
    let borrowed: Vec<(&str, &[u8])> = entries
        .iter()
        .map(|(name, data)| (name.as_str(), data.as_slice()))
        .collect();
    zip_ordered(&borrowed)
}

fn content_types() -> Vec<u8> {
    format!("<Types xmlns=\"{}\"/>", CT_NS).into_bytes()
}

fn rels(rels: &[(&str, &str, &str)]) -> Vec<u8> {
    let mut body = String::new();
    for (id, rel_type, target) in rels {
        body.push_str(&format!(
            "<Relationship Id=\"{}\" Type=\"{}\" Target=\"{}\"/>",
            id, rel_type, target
        ));
    }
    format!("<Relationships xmlns=\"{}\">{}</Relationships>", PKG_REL_NS, body).into_bytes()
}

fn docx(header_text: &str, body_text: &str) -> Vec<u8> {
    let office = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument";
    let header = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/header";
    let document = format!(
        "<w:document xmlns:w=\"{w}\" xmlns:r=\"{r}\"><w:body><w:p><w:r><w:t>{body}</w:t></w:r></w:p><w:sectPr><w:headerReference w:type=\"default\" r:id=\"rId1\"/></w:sectPr></w:body></w:document>",
        w = W_NS,
        r = R_NS,
        body = body_text
    );
    let header_xml = format!(
        "<w:hdr xmlns:w=\"{w}\"><w:p><w:r><w:t>{text}</w:t></w:r></w:p></w:hdr>",
        w = W_NS,
        text = header_text
    );
    let entries: Vec<(&str, Vec<u8>)> = vec![
        ("[Content_Types].xml", content_types()),
        ("_rels/.rels", rels(&[("rId1", office, "word/document.xml")])),
        ("word/document.xml", document.into_bytes()),
        ("word/_rels/document.xml.rels", rels(&[("rId1", header, "header1.xml")])),
        ("word/header1.xml", header_xml.into_bytes()),
    ];
    let borrowed: Vec<(&str, &[u8])> = entries
        .iter()
        .map(|(n, d)| (*n, d.as_slice()))
        .collect();
    zip(&borrowed)
}

fn docx_harmless_namespace_and_relid() -> Vec<u8> {
    let office = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument";
    let header = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/header";
    let document = format!(
        "<w0:document xmlns:w0=\"{w}\" xmlns:r=\"{r}\"><w0:body><w0:p><w0:r><w0:t>Body stays intact</w0:t></w0:r></w0:p><w0:sectPr><w0:headerReference w0:type=\"default\" r:id=\"rId99\"/></w0:sectPr></w0:body></w0:document>",
        w = W_NS,
        r = R_NS
    );
    let header_xml = format!(
        "<w0:hdr xmlns:w0=\"{w}\"><w0:p><w0:r><w0:t>FIN-204 Fee review</w0:t></w0:r></w0:p></w0:hdr>",
        w = W_NS
    );
    let entries: Vec<(&str, Vec<u8>)> = vec![
        ("[Content_Types].xml", content_types()),
        ("_rels/.rels", rels(&[("rId1", office, "word/document.xml")])),
        ("word/document.xml", document.into_bytes()),
        ("word/_rels/document.xml.rels", rels(&[("rId99", header, "header1.xml")])),
        ("word/header1.xml", header_xml.into_bytes()),
    ];
    let borrowed: Vec<(&str, &[u8])> = entries
        .iter()
        .map(|(n, d)| (*n, d.as_slice()))
        .collect();
    zip(&borrowed)
}

fn xlsx(f7: &str, g7: &str, cached: &str) -> Vec<u8> {
    let office = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument";
    let worksheet = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet";
    let workbook = format!(
        "<workbook xmlns=\"{s}\" xmlns:r=\"{r}\"><sheets><sheet name=\"Sheet1\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>",
        s = S_NS,
        r = R_NS
    );
    let sheet = format!(
        "<worksheet xmlns=\"{s}\"><sheetData><row r=\"7\"><c r=\"D7\"><v>24</v></c><c r=\"E7\"><v>24</v></c><c r=\"F7\"><f>{f}</f><v>{v}</v></c><c r=\"G7\"><f>{g}</f><v>{v}</v></c></row></sheetData></worksheet>",
        s = S_NS,
        f = f7,
        g = g7,
        v = cached
    );
    let entries: Vec<(&str, Vec<u8>)> = vec![
        ("[Content_Types].xml", content_types()),
        ("_rels/.rels", rels(&[("rId1", office, "xl/workbook.xml")])),
        ("xl/workbook.xml", workbook.into_bytes()),
        ("xl/_rels/workbook.xml.rels", rels(&[("rId1", worksheet, "worksheets/sheet1.xml")])),
        ("xl/worksheets/sheet1.xml", sheet.into_bytes()),
    ];
    let borrowed: Vec<(&str, &[u8])> = entries
        .iter()
        .map(|(n, d)| (*n, d.as_slice()))
        .collect();
    zip(&borrowed)
}

fn xlsx_shared(master_present: bool) -> Vec<u8> {
    let office = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument";
    let worksheet = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet";
    let workbook = format!(
        "<workbook xmlns=\"{s}\" xmlns:r=\"{r}\"><sheets><sheet name=\"Sheet1\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>",
        s = S_NS,
        r = R_NS
    );
    let master = if master_present {
        r#"<c r="D5"><f t="shared" si="0" ref="D5:E5">SUM(D2:D4)</f><v>15</v></c>"#
    } else {
        r#"<c r="D5"><v>15</v></c>"#
    };
    let sheet = format!(
        "<worksheet xmlns=\"{s}\"><sheetData><row r=\"2\"><c r=\"D2\"><v>2</v></c></row><row r=\"3\"><c r=\"D3\"><v>5</v></c></row><row r=\"4\"><c r=\"D4\"><v>8</v></c></row><row r=\"5\">{m}<c r=\"E5\"><f t=\"shared\" si=\"0\"/><v>18</v></c></row></sheetData></worksheet>",
        s = S_NS,
        m = master
    );
    let entries: Vec<(&str, Vec<u8>)> = vec![
        ("[Content_Types].xml", content_types()),
        ("_rels/.rels", rels(&[("rId1", office, "xl/workbook.xml")])),
        ("xl/workbook.xml", workbook.into_bytes()),
        ("xl/_rels/workbook.xml.rels", rels(&[("rId1", worksheet, "worksheets/sheet1.xml")])),
        ("xl/worksheets/sheet1.xml", sheet.into_bytes()),
    ];
    let borrowed: Vec<(&str, &[u8])> = entries
        .iter()
        .map(|(n, d)| (*n, d.as_slice()))
        .collect();
    zip(&borrowed)
}

fn pptx(swapped: bool) -> Vec<u8> {
    let office = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument";
    let slide = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide";
    let layout = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout";
    let image = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image";
    let presentation = format!(
        "<p:presentation xmlns:p=\"{p}\" xmlns:r=\"{r}\"><p:sldIdLst><p:sldId id=\"256\" r:id=\"rId1\"/></p:sldIdLst></p:presentation>",
        p = P_NS,
        r = R_NS
    );
    let slide_xml = format!(
        concat!(
            "<p:sld xmlns:p=\"{p}\" xmlns:a=\"{a}\" xmlns:r=\"{r}\"><p:cSld><p:spTree>",
            "<p:pic><p:nvPicPr><p:cNvPr id=\"6\" name=\"Picture 5\"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed=\"rId2\"/></p:blipFill><p:spPr/></p:pic>",
            "<p:pic><p:nvPicPr><p:cNvPr id=\"10\" name=\"Picture 9\"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed=\"rId3\"/></p:blipFill><p:spPr/></p:pic>",
            "</p:spTree></p:cSld></p:sld>"
        ),
        p = P_NS,
        a = A_NS,
        r = R_NS
    );
    let (target_a, target_b) = if swapped {
        ("../media/image2.jpg", "../media/image5.jpg")
    } else {
        ("../media/image5.jpg", "../media/image2.jpg")
    };
    let entries: Vec<(&str, Vec<u8>)> = vec![
        ("[Content_Types].xml", content_types()),
        ("_rels/.rels", rels(&[("rId1", office, "ppt/presentation.xml")])),
        ("ppt/presentation.xml", presentation.into_bytes()),
        ("ppt/_rels/presentation.xml.rels", rels(&[("rId1", slide, "slides/slide6.xml")])),
        ("ppt/slides/slide6.xml", slide_xml.into_bytes()),
        (
            "ppt/slides/_rels/slide6.xml.rels",
            rels(&[
                ("rId1", layout, "../slideLayouts/slideLayout7.xml"),
                ("rId2", image, target_a),
                ("rId3", image, target_b),
            ]),
        ),
        (
            "ppt/slideLayouts/slideLayout7.xml",
            format!("<p:sldLayout xmlns:p=\"{}\"/>", P_NS).into_bytes(),
        ),
        ("ppt/media/image5.jpg", b"image-five-bytes-synthetic".to_vec()),
        ("ppt/media/image2.jpg", b"image-two-bytes-synthetic".to_vec()),
    ];
    let borrowed: Vec<(&str, &[u8])> = entries
        .iter()
        .map(|(n, d)| (*n, d.as_slice()))
        .collect();
    zip(&borrowed)
}

fn write_file(path: &Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap_or_else(|e| panic!("mkdir {}: {e}", parent.display()));
    }
    fs::write(path, bytes).unwrap_or_else(|e| panic!("write {}: {e}", path.display()));
}

#[test]
fn manifest_pins_complex_reference_fixtures_and_planned_cases() {
    let root = repo_root();
    let manifest_path = root.join("botsampledocs/manifest.json");
    let tmp = unique_temp_dir(Path::new("/tmp/opencode"), "office-manifest-").expect("temp dir");
    let out_json = tmp.join("verify.json");
    let output = run(&[
        "verify-manifest",
        "--manifest",
        manifest_path.to_str().unwrap(),
        "--root",
        root.to_str().unwrap(),
        "--json",
        out_json.to_str().unwrap(),
    ]);
    assert!(
        output.status.success(),
        "verify-manifest failed: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let report = read_json(&out_json);
    assert_eq!(report["ok"], Value::Bool(true));
    assert!(
        report["revision"]
            .as_str()
            .unwrap_or("")
            .starts_with("2026-12-"),
        "manifest revision must stay dated: {report}"
    );
    let cases = report["cases"].as_array().expect("cases array");
    assert_eq!(cases.len(), 6, "three pinned starters plus three combined complex cases");
    let ids: Vec<String> = cases
        .iter()
        .map(|c| c["id"].as_str().unwrap_or("").to_string())
        .collect();
    for id in [
        "DOCX-RESUME-01",
        "XLSX-PAINEL-01",
        "PPTX-NUTRITION-01",
        "DOCX-AGREEMENT-01",
        "XLSX-CLOSE-01",
        "PPTX-BOARD-01",
    ] {
        assert!(ids.contains(&id.to_string()), "missing case {id}");
    }
    for case in cases {
        assert_eq!(case["status"], "pinned-ok", "case {:?}", case["id"]);
        assert_eq!(case["errors"].as_array().map(|a| a.len()), Some(0));
    }
    let manifest = read_json(&manifest_path);
    let manifest_cases = manifest["cases"].as_array().expect("manifest cases");
    assert_eq!(manifest_cases.len(), 6);
    for id in ["DOCX-AGREEMENT-01", "XLSX-CLOSE-01", "PPTX-BOARD-01"] {
        let case = manifest_cases
            .iter()
            .find(|c| c["id"] == id)
            .unwrap_or_else(|| panic!("missing combined case {id}"));
        assert!(
            case["source"]["sha256"].as_str().map(|s| s.len()).unwrap_or(0) == 64,
            "combined case {id} must pin a SHA-256"
        );
        assert!(
            !case["issues"].as_array().map(|a| a.is_empty()).unwrap_or(true),
            "combined case {id} must map issues"
        );
        assert!(
            !case["required_checks"].as_array().map(|a| a.is_empty()).unwrap_or(true),
            "combined case {id} must map required checks"
        );
        assert_eq!(case["results_artifacts"]["matrix"], "botsampledocs/matrix.json");
        assert_eq!(
            case["results_artifacts"]["report"],
            format!("botsampledocs/results/2026-12-17.1/{id}.json")
        );
    }
    assert!(manifest.get("planned_combined_cases").is_none());
    assert_eq!(manifest["matrix_path"], "botsampledocs/matrix.json");
    assert_eq!(
        manifest["fallback_language_corpus"]["archive_sha256"],
        "6346bc44f0427e5e46ac377ffafd79f1e20552a5bd896fd4d9793acc93790084"
    );
}

#[test]
fn negative_controls_reject_header_formula_and_swapped_pictures() {
    let root = repo_root();
    let manifest_path = root.join("botsampledocs/manifest.json");
    let tmp = unique_temp_dir(Path::new("/tmp/opencode"), "office-controls-").expect("temp dir");
    let out_json = tmp.join("controls.json");
    let output = run(&[
        "negative-controls",
        "--manifest",
        manifest_path.to_str().unwrap(),
        "--root",
        root.to_str().unwrap(),
        "--json",
        out_json.to_str().unwrap(),
    ]);
    assert!(
        output.status.success(),
        "negative-controls failed: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let report = read_json(&out_json);
    assert_eq!(report["ok"], Value::Bool(true));
    let controls = report["controls"].as_array().expect("controls array");
    assert!(controls.len() >= 7, "expected at least seven controls: {controls:?}");
    let header = controls
        .iter()
        .find(|c| c["id"] == "NEG-DOCX-CHANGED-HEADER")
        .expect("header control");
    let header_diag = header["diagnostic"].as_str().unwrap_or("");
    assert_eq!(header["rejected"], Value::Bool(true));
    assert_eq!(header["passed"], Value::Bool(true));
    assert!(header_diag.contains("word/header1.xml"), "{header_diag}");
    assert!(header_diag.contains("FIN-204"), "{header_diag}");
    assert!(header_diag.contains("FIN-999"), "{header_diag}");
    assert!(header_diag.contains("section"), "{header_diag}");

    let formula = controls
        .iter()
        .find(|c| c["id"] == "NEG-XLSX-WRONG-FORMULA")
        .expect("formula control");
    let formula_diag = formula["diagnostic"].as_str().unwrap_or("");
    assert_eq!(formula["passed"], Value::Bool(true));
    assert!(formula_diag.contains("F7"), "{formula_diag}");
    assert!(formula_diag.contains("D7-E7"), "{formula_diag}");
    assert!(formula_diag.contains("D7+E7"), "{formula_diag}");
    assert!(formula_diag.contains("stale cache"), "{formula_diag}");

    let follower = controls
        .iter()
        .find(|c| c["id"] == "NEG-XLSX-FOLLOWER-ONLY")
        .expect("follower-only control");
    let follower_diag = follower["diagnostic"].as_str().unwrap_or("");
    assert_eq!(follower["rejected"], Value::Bool(true));
    assert_eq!(follower["passed"], Value::Bool(true));
    assert!(follower_diag.contains("E5"), "{follower_diag}");
    assert!(follower_diag.contains("follower-only"), "{follower_diag}");
    assert!(follower_diag.contains("missing master"), "{follower_diag}");
    assert!(follower_diag.contains("si=0"), "{follower_diag}");

    let picture = controls
        .iter()
        .find(|c| c["id"] == "NEG-PPTX-SWAPPED-PICTURES")
        .expect("picture control");
    let picture_diag = picture["diagnostic"].as_str().unwrap_or("");
    assert_eq!(picture["passed"], Value::Bool(true));
    assert!(
        picture["source"]
            .as_str()
            .unwrap_or("")
            .contains("pinned-fixture:") ||
            picture["source"].as_str().unwrap_or("").contains("synthetic"),
        "picture control source: {:?}",
        picture["source"]
    );
    assert!(picture_diag.contains("ppt/slides/slide6.xml"), "{picture_diag}");
    assert!(picture_diag.contains("shape id="), "{picture_diag}");
    assert!(picture_diag.contains("relationship"), "{picture_diag}");
    assert!(picture_diag.contains("sha256"), "{picture_diag}");

    let notes = controls
        .iter()
        .find(|c| c["id"] == "NEG-PPTX-WRONG-OWNER-NOTES")
        .expect("wrong-owner notes control");
    let notes_diag = notes["diagnostic"].as_str().unwrap_or("");
    assert_eq!(notes["rejected"], Value::Bool(true));
    assert_eq!(notes["passed"], Value::Bool(true));
    assert_eq!(notes["expected_category"], "ownership");
    assert!(notes_diag.contains("ownership"), "{notes_diag}");
    assert!(notes_diag.contains("ppt/slides/slide1.xml"), "{notes_diag}");
    assert!(notes_diag.contains("notesSlide1.xml"), "{notes_diag}");
    assert!(notes_diag.contains("notesSlide2.xml"), "{notes_diag}");
    assert!(notes_diag.contains("A-only"), "{notes_diag}");
    assert!(notes_diag.contains("B-only"), "{notes_diag}");
    assert!(notes_diag.contains("Review"), "{notes_diag}");

    let comments = controls
        .iter()
        .find(|c| c["id"] == "NEG-PPTX-WRONG-OWNER-COMMENTS")
        .expect("wrong-owner comments control");
    let comments_diag = comments["diagnostic"].as_str().unwrap_or("");
    assert_eq!(comments["rejected"], Value::Bool(true));
    assert_eq!(comments["passed"], Value::Bool(true));
    assert_eq!(comments["expected_category"], "ownership");
    assert!(comments_diag.contains("ownership"), "{comments_diag}");
    assert!(comments_diag.contains("ppt/slides/slide1.xml"), "{comments_diag}");
    assert!(comments_diag.contains("comment1.xml"), "{comments_diag}");
    assert!(comments_diag.contains("comment2.xml"), "{comments_diag}");
    assert!(comments_diag.contains("author=Alice"), "{comments_diag}");
    assert!(comments_diag.contains("author=Bob"), "{comments_diag}");
    assert!(comments_diag.contains("A comment"), "{comments_diag}");
    assert!(comments_diag.contains("B comment"), "{comments_diag}");
    assert!(comments_diag.contains("Review"), "{comments_diag}");

    let layout = controls
        .iter()
        .find(|c| c["id"] == "NEG-PPTX-LAYOUT-REDIRECT")
        .expect("same-named layout redirect control");
    let layout_diag = layout["diagnostic"].as_str().unwrap_or("");
    assert_eq!(layout["rejected"], Value::Bool(true));
    assert_eq!(layout["passed"], Value::Bool(true));
    assert_eq!(layout["expected_category"], "relationship");
    assert!(
        layout["source"]
            .as_str()
            .unwrap_or("")
            .contains("synthetic"),
        "layout control source: {:?}",
        layout["source"]
    );
    assert!(layout_diag.contains("ppt/slides/slide1.xml"), "{layout_diag}");
    assert!(layout_diag.contains("relationship"), "{layout_diag}");
    assert!(layout_diag.contains("slideLayout1.xml"), "{layout_diag}");
    assert!(layout_diag.contains("slideLayout4.xml"), "{layout_diag}");
    let layout_deltas = layout["deltas"].as_array().expect("layout deltas");
    let relationship_delta = layout_deltas
        .iter()
        .find(|delta| delta["category"] == "relationship")
        .unwrap_or_else(|| panic!("relationship delta missing: {layout_deltas:?}"));
    assert!(relationship_delta["before"]
        .as_str()
        .unwrap_or("")
        .contains("slideLayout1.xml"));
    assert!(relationship_delta["after"]
        .as_str()
        .unwrap_or("")
        .contains("slideLayout4.xml"));
    assert!(
        !layout_deltas.iter().any(|delta| matches!(
            delta["category"].as_str(),
            Some("part_missing" | "part_extra" | "opaque_part" | "xml_part" | "picture" | "story" | "header" | "formula")
        )),
        "text/XML/object counts must stay identical: {layout_deltas:?}"
    );

    let missing_cache = controls
        .iter()
        .find(|c| c["id"] == "NEG-XLSX-MISSING-CACHE-RELATION")
        .expect("missing cache relationship control");
    let missing_cache_diag = missing_cache["diagnostic"].as_str().unwrap_or("");
    assert_eq!(missing_cache["rejected"], Value::Bool(true));
    assert_eq!(missing_cache["passed"], Value::Bool(true));
    assert_eq!(missing_cache["expected_category"], "pivot_cache");
    assert!(missing_cache_diag.contains("missing cache relationship"), "{missing_cache_diag}");
    assert!(missing_cache_diag.contains("pivotTable1.xml"), "{missing_cache_diag}");
    assert!(missing_cache_diag.contains("cacheId=0"), "{missing_cache_diag}");

    let chartsheet = controls
        .iter()
        .find(|c| c["id"] == "NEG-XLSX-CHARTSHEET-MISCLASSIFIED")
        .expect("chart-sheet misclassification control");
    let chartsheet_diag = chartsheet["diagnostic"].as_str().unwrap_or("");
    assert_eq!(chartsheet["rejected"], Value::Bool(true));
    assert_eq!(chartsheet["passed"], Value::Bool(true));
    assert_eq!(chartsheet["expected_category"], "chartsheet");
    assert!(chartsheet_diag.contains("chart-sheet misclassification"), "{chartsheet_diag}");
    assert!(chartsheet_diag.contains("Chart2"), "{chartsheet_diag}");
    assert!(chartsheet_diag.contains("xl/chartsheets/sheet1.xml"), "{chartsheet_diag}");
    assert!(chartsheet_diag.contains("worksheet"), "{chartsheet_diag}");

    let external = controls
        .iter()
        .find(|c| c["id"] == "NEG-DOCX-EXTERNAL-HYPERLINK-TARGET")
        .expect("external hyperlink target control");
    let external_diag = external["diagnostic"].as_str().unwrap_or("");
    assert_eq!(external["rejected"], Value::Bool(true));
    assert_eq!(external["passed"], Value::Bool(true));
    assert_eq!(external["expected_category"], "relationship");
    assert!(external_diag.contains("word/document.xml"), "{external_diag}");
    assert!(external_diag.contains("relationship"), "{external_diag}");
    assert!(external_diag.contains("https://example.invalid/contract"), "{external_diag}");
    assert!(external_diag.contains("https://example.invalid/tampered"), "{external_diag}");

    let harmless = report["harmless_controls"].as_array().expect("harmless");
    assert!(!harmless.is_empty());
    for item in harmless {
        assert_eq!(item["passed"], Value::Bool(true), "{item}");
    }
}

#[test]
fn compare_rejects_mutations_below_perfect_score_and_accepts_harmless_packaging() {
    let tmp = unique_temp_dir(Path::new("/tmp/opencode"), "office-compare-").expect("temp dir");

    // Mutated corpus: four files, each with a single semantic mutation.
    let mut_orig = tmp.join("mut-original");
    let mut_rt = tmp.join("mut-roundtrip");
    write_file(&mut_orig.join("header.docx"), &docx("FIN-204 Fee review", "Body stays intact"));
    write_file(&mut_rt.join("header.docx"), &docx("FIN-999 Fee review", "Body stays intact"));
    write_file(&mut_orig.join("formula.xlsx"), &xlsx("D7-E7", "D7-E7", "0"));
    write_file(&mut_rt.join("formula.xlsx"), &xlsx("D7+E7", "D7-E7", "0"));
    write_file(&mut_orig.join("follower.xlsx"), &xlsx_shared(true));
    write_file(&mut_rt.join("follower.xlsx"), &xlsx_shared(false));
    write_file(&mut_orig.join("pictures.pptx"), &pptx(false));
    write_file(&mut_rt.join("pictures.pptx"), &pptx(true));

    let mut_json = tmp.join("mut-report.json");
    let output = run(&[
        "--original",
        mut_orig.to_str().unwrap(),
        "--roundtrip",
        mut_rt.to_str().unwrap(),
        "--threshold",
        "1",
        "--json",
        mut_json.to_str().unwrap(),
    ]);
    assert!(
        !output.status.success(),
        "mutated corpus unexpectedly passed: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let report = read_json(&mut_json);
    assert_eq!(report["summary"]["passed"], Value::Bool(false));
    assert!(
        report["summary"]["semantic_failures"].as_u64().unwrap_or(0) >= 4,
        "expected the four semantic mutations to fail: {report}"
    );
    let files = report["files"].as_array().expect("files");
    assert!(files.len() >= 4, "expected at least four compared files");
    let find = |path: &str| {
        files
            .iter()
            .find(|f| f["path"] == path)
            .unwrap_or_else(|| panic!("missing report entry for {path}"))
    };
    let header = find("header.docx");
    assert_eq!(header["semantic_ok"], Value::Bool(false));
    assert!(header["score"].as_f64().unwrap_or(1.0) < 1.0);
    let header_deltas = header["deltas"].as_array().expect("header deltas");
    assert!(
        header_deltas.iter().any(|d| d["category"] == "header"
            && d["message"].as_str().unwrap_or("").contains("FIN-204")
            && d["message"].as_str().unwrap_or("").contains("FIN-999")),
        "header deltas: {header_deltas:?}"
    );

    let formula = find("formula.xlsx");
    assert_eq!(formula["semantic_ok"], Value::Bool(false));
    assert!(formula["score"].as_f64().unwrap_or(1.0) < 1.0);
    let formula_deltas = formula["deltas"].as_array().expect("formula deltas");
    assert!(
        formula_deltas.iter().any(|d| d["category"] == "formula"
            && d["message"].as_str().unwrap_or("").contains("F7")
            && d["message"].as_str().unwrap_or("").contains("stale cache")),
        "formula deltas: {formula_deltas:?}"
    );

    let follower = find("follower.xlsx");
    assert_eq!(follower["semantic_ok"], Value::Bool(false));
    assert!(follower["score"].as_f64().unwrap_or(1.0) < 1.0);
    let follower_deltas = follower["deltas"].as_array().expect("follower deltas");
    assert!(
        follower_deltas.iter().any(|d| d["category"] == "formula"
            && d["message"].as_str().unwrap_or("").contains("E5")
            && d["message"].as_str().unwrap_or("").contains("follower-only")
            && d["message"].as_str().unwrap_or("").contains("missing master")
            && d["message"].as_str().unwrap_or("").contains("si=0")),
        "follower-only deltas: {follower_deltas:?}"
    );

    let pictures = find("pictures.pptx");
    assert_eq!(pictures["semantic_ok"], Value::Bool(false));
    assert!(pictures["score"].as_f64().unwrap_or(1.0) < 1.0);
    let picture_deltas = pictures["deltas"].as_array().expect("picture deltas");
    assert!(
        picture_deltas.iter().any(|d| d["category"] == "picture"
            && d["message"].as_str().unwrap_or("").contains("slide6.xml")
            && d["message"].as_str().unwrap_or("").contains("sha256")),
        "picture deltas: {picture_deltas:?}"
    );

    // Harmless corpus: namespace prefix, consistent rel-id renumbering, and a
    // deflated deck re-packed stored in reverse ZIP entry order must all pass.
    let harm_orig = tmp.join("harm-original");
    let harm_rt = tmp.join("harm-roundtrip");
    write_file(&harm_orig.join("header.docx"), &docx("FIN-204 Fee review", "Body stays intact"));
    write_file(&harm_rt.join("header.docx"), &docx_harmless_namespace_and_relid());
    let root = repo_root();
    let deck_bytes = fs::read(root.join("bottest/tests/fixtures/office-fidelity/Rice_and_Beans_Nutrition.pptx"))
        .expect("pinned deck fixture");
    write_file(&harm_orig.join("deck.pptx"), &deck_bytes);
    write_file(&harm_rt.join("deck.pptx"), &reverse_repack(&deck_bytes));
    let harm_json = tmp.join("harm-report.json");
    let output = run(&[
        "--original",
        harm_orig.to_str().unwrap(),
        "--roundtrip",
        harm_rt.to_str().unwrap(),
        "--threshold",
        "1",
        "--json",
        harm_json.to_str().unwrap(),
    ]);
    assert!(
        output.status.success(),
        "harmless packaging change failed: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let report = read_json(&harm_json);
    assert_eq!(report["summary"]["passed"], Value::Bool(true));
    let files = report["files"].as_array().expect("files");
    assert_eq!(files.len(), 2);
    for file in files {
        assert_eq!(file["semantic_ok"], Value::Bool(true), "{file}");
        assert_eq!(file["score"].as_f64(), Some(1.0), "{file}");
    }
}

#[test]
fn rejects_neighbor_cell_and_story_mutations() {
    let tmp = unique_temp_dir(Path::new("/tmp/opencode"), "office-neighbor-").expect("temp dir");
    let orig = tmp.join("original");
    let rt = tmp.join("roundtrip");
    // Header story unchanged, body story changed: must fail as a story delta.
    write_file(&orig.join("body.docx"), &docx("FIN-204 Fee review", "Body stays intact"));
    write_file(&rt.join("body.docx"), &docx("FIN-204 Fee review", "Body changed"));
    // F7 stays D7-E7 / cached 0, neighbor G7 changes to D7+E7: must report G7.
    write_file(&orig.join("neighbor.xlsx"), &xlsx("D7-E7", "D7-E7", "0"));
    write_file(&rt.join("neighbor.xlsx"), &xlsx("D7-E7", "D7+E7", "0"));

    let report_path = tmp.join("report.json");
    let output = run(&[
        "--original",
        orig.to_str().unwrap(),
        "--roundtrip",
        rt.to_str().unwrap(),
        "--threshold",
        "1",
        "--json",
        report_path.to_str().unwrap(),
    ]);
    assert!(!output.status.success());
    let report = read_json(&report_path);
    assert_eq!(report["summary"]["semantic_failures"].as_u64(), Some(2));
    let files = report["files"].as_array().expect("files");
    let body = files.iter().find(|f| f["path"] == "body.docx").unwrap();
    let body_deltas = body["deltas"].as_array().unwrap();
    assert!(body_deltas.iter().any(|d| d["category"] == "story"
        && d["message"].as_str().unwrap_or("").contains("Body changed")));
    let neighbor = files.iter().find(|f| f["path"] == "neighbor.xlsx").unwrap();
    let neighbor_deltas = neighbor["deltas"].as_array().unwrap();
    let formula_messages: Vec<&str> = neighbor_deltas
        .iter()
        .filter(|d| d["category"] == "formula")
        .filter_map(|d| d["message"].as_str())
        .collect();
    assert!(
        formula_messages.iter().any(|m| m.contains("G7") && m.contains("D7-E7") && m.contains("D7+E7")),
        "neighbor formula messages: {formula_messages:?}"
    );
    assert!(
        !formula_messages.iter().any(|m| m.contains("!F7 ")),
        "F7 must not be blamed: {formula_messages:?}"
    );
}

#[test]
fn missing_unreadable_dangling_and_zero_case_inputs_fail_explicitly() {
    let root = repo_root();
    let tmp = unique_temp_dir(Path::new("/tmp/opencode"), "office-failures-").expect("temp dir");

    // Zero files.
    let empty_a = tmp.join("empty-a");
    let empty_b = tmp.join("empty-b");
    fs::create_dir_all(&empty_a).unwrap();
    fs::create_dir_all(&empty_b).unwrap();
    let empty_json = tmp.join("empty.json");
    let output = run(&[
        "--original",
        empty_a.to_str().unwrap(),
        "--roundtrip",
        empty_b.to_str().unwrap(),
        "--json",
        empty_json.to_str().unwrap(),
    ]);
    assert!(!output.status.success(), "empty corpus must fail");
    let report = read_json(&empty_json);
    assert_eq!(report["summary"]["passed"], Value::Bool(false));
    assert_eq!(report["summary"]["note"], "no-office-files");

    // Missing expected output.
    let orig = tmp.join("origs");
    let rt = tmp.join("rts");
    write_file(&orig.join("header.docx"), &docx("FIN-204 Fee review", "Body stays intact"));
    fs::create_dir_all(&rt).unwrap();
    let missing_json = tmp.join("missing.json");
    let output = run(&[
        "--original",
        orig.to_str().unwrap(),
        "--roundtrip",
        rt.to_str().unwrap(),
        "--json",
        missing_json.to_str().unwrap(),
    ]);
    assert!(!output.status.success());
    let report = read_json(&missing_json);
    assert_eq!(report["summary"]["files_missing"].as_u64(), Some(1));
    assert_eq!(report["files"][0]["status"], "missing");

    // Unreadable XML in the round-trip.
    let rt_bad = tmp.join("rt-bad");
    let bad_ct = content_types();
    let bad_root_rels = rels(&[("rId1", "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument", "word/document.xml")]);
    let bad_doc: &[u8] = b"<w:document";
    let bad_bytes = zip(&[
        ("[Content_Types].xml", bad_ct.as_slice()),
        ("_rels/.rels", bad_root_rels.as_slice()),
        ("word/document.xml", bad_doc),
    ]);
    write_file(&rt_bad.join("header.docx"), &bad_bytes);
    let bad_json = tmp.join("bad.json");
    let output = run(&[
        "--original",
        orig.to_str().unwrap(),
        "--roundtrip",
        rt_bad.to_str().unwrap(),
        "--json",
        bad_json.to_str().unwrap(),
    ]);
    assert!(!output.status.success(), "unreadable XML must fail");
    let report = read_json(&bad_json);
    assert_eq!(report["summary"]["passed"], Value::Bool(false));
    assert_eq!(report["files"][0]["status"], "unreadable-roundtrip");
    assert!(
        report["files"][0]["error"]
            .as_str()
            .unwrap_or("")
            .contains("bad-xml"),
        "error: {:?}",
        report["files"][0]["error"]
    );

    // Dangling relationship target.
    let dangling_entries: Vec<(&str, Vec<u8>)> = vec![
        ("[Content_Types].xml", content_types()),
        (
            "_rels/.rels",
            rels(&[("rId1", "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument", "word/document.xml")]),
        ),
        (
            "word/document.xml",
            format!("<w:document xmlns:w=\"{}\"/>", W_NS).into_bytes(),
        ),
        (
            "word/_rels/document.xml.rels",
            rels(&[("rId9", "http://schemas.openxmlformats.org/officeDocument/2006/relationships/header", "header-missing.xml")]),
        ),
    ];
    let dangling_refs: Vec<(&str, &[u8])> = dangling_entries
        .iter()
        .map(|(n, d)| (*n, d.as_slice()))
        .collect();
    let rt_dangling = tmp.join("rt-dangling");
    write_file(&rt_dangling.join("header.docx"), &zip(&dangling_refs));
    let dangling_json = tmp.join("dangling.json");
    let output = run(&[
        "--original",
        orig.to_str().unwrap(),
        "--roundtrip",
        rt_dangling.to_str().unwrap(),
        "--json",
        dangling_json.to_str().unwrap(),
    ]);
    assert!(!output.status.success(), "dangling relationship must fail");
    let report = read_json(&dangling_json);
    assert_eq!(report["files"][0]["semantic_ok"], Value::Bool(false));
    assert!(
        report["files"][0]["error"]
            .as_str()
            .unwrap_or("")
            .contains("dangling-relationship"),
        "error: {:?}",
        report["files"][0]["error"]
    );

    // Missing manifest fixture pin.
    let manifest_text = fs::read_to_string(root.join("botsampledocs/manifest.json")).unwrap();
    let missing_manifest = manifest_text.replace(
        "bottest/tests/fixtures/office-fidelity/Alex_Rivera_Resume_Futuristic.docx",
        "bottest/tests/fixtures/office-fidelity/Does_Not_Exist.docx",
    );
    let missing_manifest_path = tmp.join("missing-manifest.json");
    write_file(&missing_manifest_path, missing_manifest.as_bytes());
    let output = run(&[
        "verify-manifest",
        "--manifest",
        missing_manifest_path.to_str().unwrap(),
        "--root",
        root.to_str().unwrap(),
    ]);
    assert!(!output.status.success(), "missing manifest fixture must fail");
    let report = stdout_json(&output);
    assert_eq!(report["ok"], Value::Bool(false));
    assert!(
        report["errors"]
            .as_array()
            .map(|arr| arr.iter().any(|e| e.as_str().unwrap_or("").contains("missing pinned fixture")))
            .unwrap_or(false),
        "errors: {:?}",
        report["errors"]
    );

    // Structurally simplified fixture fails even with matching hash list shape.
    let simplified_manifest = manifest_text.replace("\"paragraphs\": 61", "\"paragraphs\": 60");
    assert_ne!(simplified_manifest, manifest_text);
    let simplified_manifest_path = tmp.join("simplified-manifest.json");
    write_file(&simplified_manifest_path, simplified_manifest.as_bytes());
    let output = run(&[
        "verify-manifest",
        "--manifest",
        simplified_manifest_path.to_str().unwrap(),
        "--root",
        root.to_str().unwrap(),
    ]);
    assert!(!output.status.success(), "structural simplification must fail");
    let report = stdout_json(&output);
    assert!(
        report["errors"]
            .as_array()
            .map(|arr| arr.iter().any(|e| e.as_str().unwrap_or("").contains("structural count mismatch")))
            .unwrap_or(false),
        "errors: {:?}",
        report["errors"]
    );

    // certify with missing expected outputs fails explicitly.
    let pin_orig = tmp.join("cert-orig");
    write_file(
        &pin_orig.join("Rice_and_Beans_Nutrition.pptx"),
        &fs::read(root.join("bottest/tests/fixtures/office-fidelity/Rice_and_Beans_Nutrition.pptx")).unwrap(),
    );
    let cert_rt = tmp.join("cert-rt");
    fs::create_dir_all(&cert_rt).unwrap();
    let cert_json = tmp.join("cert.json");
    let output = run(&[
        "certify",
        "--manifest",
        root.join("botsampledocs/manifest.json").to_str().unwrap(),
        "--root",
        root.to_str().unwrap(),
        "--original",
        pin_orig.to_str().unwrap(),
        "--roundtrip",
        cert_rt.to_str().unwrap(),
        "--case",
        "PPTX-NUTRITION-01",
        "--json",
        cert_json.to_str().unwrap(),
    ]);
    assert!(!output.status.success(), "missing expected output must fail");
    let report = read_json(&cert_json);
    assert_eq!(report["ok"], Value::Bool(false));
    assert_eq!(report["summary"]["cases_missing"].as_u64(), Some(1));
}
