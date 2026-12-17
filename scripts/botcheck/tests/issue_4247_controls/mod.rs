//! #4247 regression checks: pinned workday negative controls, solo/full-corpus
//! runs, permitted edits with dependent updates and before/after results.

use crate::office_fidelity::{apply_allowed_deltas, compare_packages, load_package_bytes, Package};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use crate::support::{
    sha256_hex, zip_entries, zip_read_entry, zip_stored, ZipBuildEntry,
};

pub const BIN: &str = env!("CARGO_BIN_EXE_bottest-fidelity");
pub const FIN_DOCX: &str = "botsampledocs/fixtures/FIN-204 Fee review.docx";
pub const FIN_XLSX: &str = "botsampledocs/fixtures/FIN-204 Daily review.xlsx";
pub const ARCHIVE: &str = "botsampledocs/fixtures/sample-workdays-10x10.zip";
pub const DECK: &str = "bottest/tests/fixtures/office-fidelity/Rice_and_Beans_Nutrition.pptx";
pub const TMP_PARENT: &str = "/tmp/vibe1/wave2";
pub const DOCX_MEMBER: &str = "finance/en/FIN-204 Fee review.docx";
pub const XLSX_MEMBER: &str = "finance/en/FIN-204 Daily review.xlsx";
pub const PPTX_MEMBER: &str = "pinned/PPTX-NUTRITION-01.pptx";

pub fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

pub fn read_repo(rel: &str) -> Vec<u8> {
    let path = repo_root().join(rel);
    fs::read(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

pub fn run(args: &[&str]) -> Output {
    Command::new(BIN)
        .args(args)
        .output()
        .unwrap_or_else(|e| panic!("cannot run {BIN}: {e}"))
}

pub fn read_json(path: &Path) -> Value {
    let text = fs::read_to_string(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("json {}: {e}", path.display()))
}

pub fn write_file(path: &Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap_or_else(|e| panic!("mkdir {}: {e}", parent.display()));
    }
    fs::write(path, bytes).unwrap_or_else(|e| panic!("write {}: {e}", path.display()));
}

pub fn rebuild_part<F: FnOnce(&str) -> String>(bytes: &[u8], part: &str, change: F) -> Vec<u8> {
    let infos = zip_entries(bytes).expect("zip entries");
    let mut change = Some(change);
    let mut built: Vec<ZipBuildEntry> = Vec::new();
    let mut found = false;
    for info in infos {
        let mut data = zip_read_entry(bytes, &info).expect("zip entry data");
        if info.name == part {
            found = true;
            let text = String::from_utf8(data).expect("utf8 part");
            let updated = (change.take().expect("single change"))(&text);
            assert_ne!(updated, text, "mutation must change {part}");
            data = updated.into_bytes();
        }
        built.push(ZipBuildEntry { name: info.name, data });
    }
    assert!(found, "missing part {part}");
    zip_stored(&built, 0o644u32 << 16)
}

pub fn mutate_header(bytes: &[u8]) -> Vec<u8> {
    rebuild_part(bytes, "word/header1.xml", |text| {
        text.replacen("FIN-204", "FIN-999", 1)
    })
}

pub fn mutate_formula(bytes: &[u8]) -> Vec<u8> {
    rebuild_part(bytes, "xl/worksheets/sheet1.xml", |text| {
        text.replacen("D7-E7", "D7+E7", 1)
    })
}

pub fn mutate_pictures(bytes: &[u8]) -> Vec<u8> {
    rebuild_part(bytes, "ppt/slides/_rels/slide6.xml.rels", |text| {
        let placeholder = "__SWAP_IMAGE__";
        text.replace("../media/image5.jpg", placeholder)
            .replace("../media/image2.jpg", "../media/image5.jpg")
            .replace(placeholder, "../media/image2.jpg")
    })
}

pub fn edit_docx_body(bytes: &[u8]) -> Vec<u8> {
    rebuild_part(bytes, "word/document.xml", |text| {
        text.replacen("Fee review", "Fee assessment", 1)
    })
}

pub fn replace_cell_value(xml: &str, cell: &str, new_value: &str) -> String {
    let marker = format!("r=\"{}\"", cell);
    let pos = xml.find(&marker).unwrap_or_else(|| panic!("missing cell {cell}"));
    let open_start = xml[..pos].rfind('<').expect("cell open");
    let open_end = pos + xml[pos..].find('>').expect("cell tag end");
    let open_tag = &xml[open_start..=open_end];
    let name_end = open_tag
        .find(|c: char| c.is_whitespace() || c == '>' || c == '/')
        .unwrap_or(open_tag.len());
    let qname = &open_tag[1..name_end];
    let close = format!("</{}>", qname);
    let close_at = open_end + 1 + xml[open_end + 1..].find(&close).expect("cell close");
    let cell_xml = &xml[open_start..close_at + close.len()];
    let v_start = cell_xml.find("<x:v>").expect("cell value");
    let v_end = v_start + cell_xml[v_start..].find("</x:v>").expect("cell value close");
    let new_cell = format!(
        "{}<x:v>{}</x:v>{}",
        &cell_xml[..v_start],
        new_value,
        &cell_xml[v_end + "</x:v>".len()..]
    );
    xml.replacen(cell_xml, &new_cell, 1)
}

pub fn edit_xlsx_dependents(bytes: &[u8]) -> Vec<u8> {
    rebuild_part(bytes, "xl/worksheets/sheet1.xml", |text| {
        let mut xml = replace_cell_value(text, "D7", "25");
        for (cell, value) in [
            ("F7", "1"),
            ("G7", "0.96"),
            ("D11", "50"),
            ("F11", "6"),
            ("G11", "0.88"),
        ] {
            xml = replace_cell_value(&xml, cell, value);
        }
        xml
    })
}

pub fn edit_pptx_slide1(bytes: &[u8]) -> Vec<u8> {
    rebuild_part(bytes, "ppt/slides/slide1.xml", |text| {
        text.replacen("NUTRITION &amp; HEALTH", "NUTRITION AND HEALTH", 1)
    })
}

pub fn docx_allowance() -> Value {
    json!({"allowed_deltas": [{
        "kind": "text_token_replacement",
        "part": "word/document.xml",
        "from": "Fee review",
        "to": "Fee assessment",
        "count": 1
    }]})
}

pub fn xlsx_allowance() -> Value {
    json!({"allowed_deltas": [
        {"kind": "xlsx_value_change", "sheet": "Daily review", "cell": "D7", "delta": 1},
        {"kind": "xlsx_formula_cache_update", "sheet": "Daily review", "cell": "F7", "to": "1"},
        {"kind": "xlsx_formula_cache_update", "sheet": "Daily review", "cell": "G7", "to": "0.96"},
        {"kind": "xlsx_formula_cache_update", "sheet": "Daily review", "cell": "D11", "to": "50"},
        {"kind": "xlsx_formula_cache_update", "sheet": "Daily review", "cell": "F11", "to": "6"},
        {"kind": "xlsx_formula_cache_update", "sheet": "Daily review", "cell": "G11", "to": "0.88"}
    ]})
}

pub fn pptx_allowance() -> Value {
    json!({"allowed_deltas": [{
        "kind": "text_token_replacement",
        "part": "ppt/slides/slide1.xml",
        "from": "NUTRITION & HEALTH",
        "to": "NUTRITION AND HEALTH",
        "count": 1
    }]})
}

pub fn assert_allowed(
    before_bytes: &[u8],
    after_bytes: &[u8],
    kind: &str,
    allowance: &Value,
    neighbor_bytes: &[u8],
    neighbor_category: &str,
) {
    let before: Package = load_package_bytes(before_bytes, kind).expect("load before");
    let after: Package = load_package_bytes(after_bytes, kind).expect("load after");
    assert!(
        !compare_packages(&before, &after)
            .expect("raw compare")
            .passed(),
        "{kind} unapproved edit unexpectedly passed"
    );
    let patched = apply_allowed_deltas(&before, allowance).expect("apply allowed deltas");
    let comparison = compare_packages(&patched, &after).expect("allowed compare");
    assert!(
        comparison.passed(),
        "{kind} permitted edit rejected: {:?}",
        comparison.deltas
    );
    let neighbor = load_package_bytes(neighbor_bytes, kind).expect("load neighbor");
    let neighbor_cmp = compare_packages(&patched, &neighbor).expect("neighbor compare");
    assert!(!neighbor_cmp.passed(), "{kind} neighbor unexpectedly passed");
    assert!(
        neighbor_cmp
            .deltas
            .iter()
            .any(|delta| delta.category == neighbor_category),
        "{kind} neighbor delta categories: {:?}",
        neighbor_cmp.deltas
    );
}

