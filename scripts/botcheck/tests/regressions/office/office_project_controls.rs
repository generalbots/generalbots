//! A04 #4667 — standalone Project XML oracle in the CLI self-test and the
//! pinned Project control manifest (`botsampledocs/project/manifest.json`).

#[path = "../../../src/bin/office_support/mod.rs"]
mod support;

use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use support::unique_temp_dir;

const BIN: &str = env!("CARGO_BIN_EXE_office-fidelity");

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
fn self_test_includes_project_xml_control_pairs() {
    let output = run(&["--self-test"]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "office-fidelity --self-test failed:\n{stdout}\n{stderr}"
    );
    for marker in [
        "identical project xml control pair",
        "exact allowed project edit",
        "assignment UID redirect rejected with identical counts",
        "dangling assignment resource UID rejected",
        "malformed standalone project xml rejected",
    ] {
        assert!(
            stdout.contains(marker),
            "self-test output is missing project oracle marker {marker:?}:\n{stdout}"
        );
    }
}

#[test]
fn project_manifest_verify_and_combined_controls_run_green() {
    let root = repo_root();
    let manifest = root.join("botsampledocs/project/manifest.json");
    assert!(manifest.is_file(), "missing {}", manifest.display());

    let verify = run(&[
        "verify-manifest",
        "--manifest",
        manifest.to_str().unwrap(),
        "--root",
        root.to_str().unwrap(),
    ]);
    let verify_stderr = String::from_utf8_lossy(&verify.stderr);
    assert!(
        verify.status.success(),
        "verify-manifest failed for the Project control manifest:\n{verify_stderr}\n{}",
        String::from_utf8_lossy(&verify.stdout)
    );
    let verify_text = String::from_utf8_lossy(&verify.stdout);
    let report: Value = serde_json::from_str(&verify_text)
        .unwrap_or_else(|e| panic!("verify-manifest emitted invalid JSON: {e}\n{verify_text}"));
    assert_eq!(report["ok"], Value::Bool(true));
    assert_eq!(report["cases"][0]["id"], Value::String("PROJECT-XML-01".to_string()));
    assert_eq!(report["cases"][0]["format"], Value::String("project-xml".to_string()));
    assert_eq!(report["cases"][0]["status"], Value::String("pinned-ok".to_string()));

    let tmp = unique_temp_dir(Path::new("/tmp/opencode"), "project-controls-")
        .expect("temp dir");
    let json_path = tmp.join("combined.json");
    let combined = run(&[
        "combined-controls",
        "--manifest",
        manifest.to_str().unwrap(),
        "--root",
        root.to_str().unwrap(),
        "--json",
        json_path.to_str().unwrap(),
    ]);
    let combined_stderr = String::from_utf8_lossy(&combined.stderr);
    assert!(
        combined.status.success(),
        "combined-controls failed for the Project manifest:\n{combined_stderr}"
    );
    let combined_report = read_json(&json_path);
    assert_eq!(combined_report["ok"], Value::Bool(true));
    let case = &combined_report["cases"][0];
    assert_eq!(case["id"], Value::String("PROJECT-XML-01".to_string()));
    assert_eq!(case["passed"], Value::Bool(true));
    assert_eq!(case["green_control_passed"], Value::Bool(true));
    assert_eq!(case["failing_mutation_passed"], Value::Bool(true));
    assert_eq!(case["no_edit_control"]["deltas_count"], Value::from(0_u64));
    assert_eq!(case["edited_control"]["deltas_count"], Value::from(0_u64));
    let mutations = case["failing_mutations"].as_array().expect("mutations");
    assert_eq!(mutations.len(), 3);
    for mutation in mutations {
        assert_eq!(mutation["passed"], Value::Bool(true), "{mutation}");
        assert_eq!(mutation["rejected"], Value::Bool(true), "{mutation}");
        assert_eq!(mutation["category_ok"], Value::Bool(true), "{mutation}");
        assert_eq!(mutation["diagnostics_ok"], Value::Bool(true), "{mutation}");
    }
    assert_eq!(case["issue_4169_log"]["status"], Value::String("pass".to_string()));
}

#[test]
fn project_controls_reject_a_tampered_manifest_pin() {
    let root = repo_root();
    let manifest_path = root.join("botsampledocs/project/manifest.json");
    let original = fs::read_to_string(&manifest_path).expect("read project manifest");
    let edited_sha = read_json(&manifest_path)["cases"][0]["controls"]["edited"]["sha256"]
        .as_str()
        .expect("edited sha")
        .to_string();
    let tampered = original.replace(
        &format!("\"sha256\": \"{edited_sha}\""),
        "\"sha256\": \"0000000000000000000000000000000000000000000000000000000000000000\"",
    );
    let tmp = unique_temp_dir(Path::new("/tmp/opencode"), "project-tamper-")
        .expect("temp dir");
    let tampered_manifest = tmp.join("manifest.json");
    fs::write(&tampered_manifest, tampered).expect("write tampered manifest");
    // Keep relative paths resolving from the repository root.
    let output = run(&[
        "combined-controls",
        "--manifest",
        tampered_manifest.to_str().unwrap(),
        "--root",
        root.to_str().unwrap(),
    ]);
    assert!(
        !output.status.success(),
        "tampered edited control pin must fail the combined-controls run"
    );
}
