//! A04 (#4667) — same-element-count XLSX cached-value-only negative control.
//!
//! Proves the independent package oracle rejects a `<v>` cached-value mutation
//! even when every structural element count (`c`, `f`, `sheet`, ...) stays
//! identical and the `<f>` formula expression is untouched.

#[path = "../../../src/bin/office_support/mod.rs"]
mod support;

use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use support::unique_temp_dir;

const BIN: &str = env!("CARGO_BIN_EXE_office-fidelity");
const MUTATION_ID: &str = "XLSX-CLOSE-01-FAIL-CACHED-VALUE";

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn run(args: &[&str]) -> Output {
    Command::new(BIN)
        .args(args)
        .output()
        .unwrap_or_else(|e| panic!("cannot run {BIN}: {e}"))
}

fn read_json(path: &Path) -> Value {
    let text = fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    serde_json::from_str(&text)
        .unwrap_or_else(|e| panic!("invalid JSON in {}: {e}", path.display()))
}

#[test]
fn cached_value_only_mutation_is_rejected_with_identical_element_counts() {
    let root = repo_root();
    let manifest_path = root.join("botsampledocs/manifest.json");
    let manifest = read_json(&manifest_path);
    let xlsx_case = manifest["cases"]
        .as_array()
        .expect("manifest cases")
        .iter()
        .find(|case| case["id"] == "XLSX-CLOSE-01")
        .expect("XLSX-CLOSE-01 case");
    let spec = xlsx_case["combined_controls"]["failing_mutations"]
        .as_array()
        .expect("failing mutations")
        .iter()
        .find(|mutation| mutation["id"] == MUTATION_ID)
        .unwrap_or_else(|| panic!("missing {MUTATION_ID} in manifest"));
    assert_eq!(spec["kind"], "xml_text_replace");
    assert_eq!(spec["part"], "xl/worksheets/sheet1.xml");
    assert_eq!(spec["from"], "<v>360</v>");
    assert_eq!(spec["to"], "<v>361</v>");
    assert_eq!(spec["require_same_element_counts"], Value::Bool(true));

    let tmp = unique_temp_dir(Path::new("/tmp/opencode"), "office-a04-cached-value-")
        .expect("temp dir");
    let report_path = tmp.join("combined-controls.json");
    let output = run(&[
        "combined-controls",
        "--manifest",
        manifest_path.to_str().unwrap(),
        "--root",
        root.to_str().unwrap(),
        "--json",
        report_path.to_str().unwrap(),
    ]);
    assert!(
        output.status.success(),
        "combined-controls failed: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let report = read_json(&report_path);
    assert_eq!(report["ok"], Value::Bool(true));
    let case = report["cases"]
        .as_array()
        .expect("case reports")
        .iter()
        .find(|case| case["id"] == "XLSX-CLOSE-01")
        .expect("XLSX-CLOSE-01 report");
    let mutation = case["failing_mutations"]
        .as_array()
        .expect("failing mutation reports")
        .iter()
        .find(|mutation| mutation["id"] == MUTATION_ID)
        .unwrap_or_else(|| panic!("missing {MUTATION_ID} run report"));

    assert_eq!(mutation["passed"], Value::Bool(true), "{mutation}");
    assert_eq!(mutation["rejected"], Value::Bool(true), "{mutation}");
    assert_eq!(mutation["expected_category"], "value", "{mutation}");
    assert_eq!(mutation["category_ok"], Value::Bool(true), "{mutation}");
    assert_eq!(mutation["diagnostics_ok"], Value::Bool(true), "{mutation}");
    assert_eq!(
        mutation["require_same_element_counts"],
        Value::Bool(true),
        "{mutation}"
    );
    assert_eq!(
        mutation["element_counts_equal"],
        Value::Bool(true),
        "cached-value-only edit must not alter element counts: {mutation}"
    );
    assert_eq!(
        mutation["same_element_counts_ok"],
        Value::Bool(true),
        "{mutation}"
    );
    assert_eq!(
        mutation["element_counts_before"], mutation["element_counts_after"],
        "before/after structural counts must be identical: {mutation}"
    );
    let formulas = mutation["element_counts_before"]["formulas"]
        .as_i64()
        .unwrap_or(-1);
    assert!(formulas > 0, "fixture must contain formula elements: {mutation}");

    let diagnostic = mutation["diagnostic"].as_str().unwrap_or("");
    assert!(diagnostic.contains("C2"), "{diagnostic}");
    assert!(diagnostic.contains("cached/value changed 360 -> 361"), "{diagnostic}");

    let deltas = mutation["deltas"].as_array().expect("deltas");
    let value_delta = deltas
        .iter()
        .find(|delta| delta["category"] == "value")
        .unwrap_or_else(|| panic!("missing cached value delta: {deltas:?}"));
    assert_eq!(value_delta["path"], "Transactions!C2", "{deltas:?}");
    assert_eq!(value_delta["before"], "360", "{deltas:?}");
    assert_eq!(value_delta["after"], "361", "{deltas:?}");
    assert!(
        !deltas.iter().any(|delta| delta["category"] == "formula"),
        "the formula expression must stay untouched: {deltas:?}"
    );
}
