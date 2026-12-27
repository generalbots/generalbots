//! Rust botcheck regression for #4245: the pinned combined DOCX/XLSX/PPTX
//! corpus, per-case unmodified/edited result reports, the published pass/fail
//! matrix, and semantic certification through the offline fidelity binary.

#[path = "../../../src/bin/office_support/mod.rs"]
mod support;

use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use support::{sha256_hex, unique_temp_dir};

const BIN: &str = env!("CARGO_BIN_EXE_office-fidelity");
const REVISION: &str = "2026-12-17.1";
const COMBINED: [(&str, &str); 3] = [
    ("DOCX-AGREEMENT-01", "DOCX-AGREEMENT-01.docx"),
    ("XLSX-CLOSE-01", "XLSX-CLOSE-01.xlsx"),
    ("PPTX-BOARD-01", "PPTX-BOARD-01.pptx"),
];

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

fn file_sha(path: &Path) -> String {
    let bytes = fs::read(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    sha256_hex(&bytes)
}

fn assert_artifact_hash(root: &Path, rel: &str, expected: &str, label: &str) {
    let path = root.join(rel);
    assert!(path.is_file(), "{label}: missing artifact {}", path.display());
    let actual = file_sha(&path);
    assert_eq!(actual.as_str(), expected, "{label}: artifact hash mismatch for {rel}");
}

#[test]
fn published_matrix_and_reports_cover_every_case_and_stage() {
    let root = repo_root();
    let manifest = read_json(&root.join("botsampledocs/manifest.json"));
    let matrix = read_json(&root.join("botsampledocs/matrix.json"));
    let revision = manifest["revision"].as_str().unwrap_or("");
    assert_eq!(revision, REVISION);
    assert_eq!(matrix["revision"], revision);
    assert_eq!(matrix["issue"], 4245);
    assert_eq!(matrix["status"], "offline-verified-native-pending");
    assert_eq!(
        matrix["compatibility_claim"]["blanket_format_or_percentage_claim"],
        Value::Bool(false)
    );
    assert_eq!(
        matrix["compatibility_claim"]["desktop_office_certified"],
        Value::Bool(false)
    );
    assert_eq!(matrix["summary"]["cases_total"].as_u64(), Some(6));
    assert_eq!(matrix["summary"]["combined_cases_total"].as_u64(), Some(3));
    assert_eq!(matrix["summary"]["starter_controls_total"].as_u64(), Some(3));
    assert_eq!(matrix["summary"]["offline_structure_passed"].as_u64(), Some(6));
    assert_eq!(matrix["summary"]["offline_unmodified_semantic_passed"].as_u64(), Some(6));
    assert_eq!(matrix["summary"]["offline_edited_semantic_passed"].as_u64(), Some(3));
    assert_eq!(matrix["summary"]["offline_libreoffice_render_passed"].as_u64(), Some(6));
    assert_eq!(matrix["summary"]["native_desktop_verified"].as_u64(), Some(0));
    assert_eq!(matrix["summary"]["product_route_verified"].as_u64(), Some(0));
    assert_eq!(matrix["summary"]["individual_data_loss_failures"].as_u64(), Some(0));
    assert_eq!(
        matrix["summary"]["blanket_percentage_override"],
        Value::Bool(false)
    );
    assert!(
        matrix["unverified_stages"]
            .as_array()
            .map(|a| !a.is_empty())
            .unwrap_or(false),
        "native/product not-run stages must stay visible"
    );
    let manifest_controls = manifest["negative_controls"]
        .as_array()
        .expect("manifest negative controls");
    let matrix_controls = matrix["negative_controls"]
        .as_array()
        .expect("matrix negative controls");
    assert_eq!(matrix_controls.len(), manifest_controls.len());
    for control in manifest_controls {
        let id = control["id"].as_str().expect("negative control id");
        let row = matrix_controls
            .iter()
            .find(|r| r["id"] == id)
            .unwrap_or_else(|| panic!("matrix missing negative control {id}"));
        assert_eq!(row["format"], control["format"], "{id}: negative control format");
        assert_eq!(row["expected"], "rejected", "{id}: expected rejected");
        assert_eq!(row["mutation_kind"], control["mutation"]["kind"], "{id}: mutation kind");
    }

    let manifest_cases = manifest["cases"].as_array().expect("manifest cases");
    assert_eq!(manifest_cases.len(), 6);
    let matrix_cases = matrix["cases"].as_array().expect("matrix cases");
    assert_eq!(matrix_cases.len(), manifest_cases.len());

    for case in manifest_cases {
        let id = case["id"].as_str().expect("case id");
        let row = matrix_cases
            .iter()
            .find(|r| r["id"] == id)
            .unwrap_or_else(|| panic!("matrix missing case {id}"));
        assert_eq!(row["format"], case["format"], "{id}: format");
        assert_eq!(row["issues"], case["issues"], "{id}: issue mapping");
        assert_eq!(
            row["required_checks"], case["required_checks"],
            "{id}: required checks mapping"
        );
        let expected_report = format!("botsampledocs/results/{REVISION}/{id}.json");
        assert_eq!(
            row["result_report"].as_str(),
            Some(expected_report.as_str()),
            "{id}: result report path"
        );
        let report_rel = case["results_artifacts"]["report"]
            .as_str()
            .unwrap_or_else(|| panic!("{id}: missing report artifact path"));
        assert_eq!(report_rel, row["result_report"].as_str().unwrap_or(""));
        let report = read_json(&root.join(report_rel));
        assert_eq!(report["revision"], revision, "{id}: report revision");
        assert_eq!(report["case_id"], id, "{id}: report case id");
        assert_eq!(report["issues"], case["issues"], "{id}: report issues");
        assert_eq!(
            report["required_checks"], case["required_checks"],
            "{id}: report required checks"
        );
        assert!(
            !case["required_checks"]
                .as_array()
                .map(|a| a.is_empty())
                .unwrap_or(true),
            "{id}: missing required checks"
        );

        let source_sha = case["source"]["sha256"].as_str().expect("source sha");
        let source_rel = case["source"]["local_path"].as_str().expect("local path");
        assert_eq!(report["source"]["path"], source_rel, "{id}: source path");
        assert_eq!(report["source"]["sha256"], source_sha, "{id}: source pin");
        assert_eq!(row["input_sha256"], source_sha, "{id}: matrix input pin");
        assert_eq!(row["unmodified_output_sha256"], report["unmodified"]["output_sha256"]);
        let unmodified_rel = report["unmodified"]["output_path"]
            .as_str()
            .expect("unmodified output path");
        assert_eq!(report["unmodified"]["input_sha256"], source_sha);
        assert_eq!(
            unmodified_rel,
            case["results_artifacts"]["unmodified_output"]
                .as_str()
                .expect("manifest unmodified path")
        );
        assert_artifact_hash(
            &root,
            unmodified_rel,
            report["unmodified"]["output_sha256"]
                .as_str()
                .expect("unmodified output sha"),
            id,
        );

        let unmod_cmp = &report["unmodified"]["semantic_compare"];
        assert_eq!(unmod_cmp["status"], "pass", "{id}: unmodified semantics");
        assert_eq!(unmod_cmp["deltas_count"].as_u64(), Some(0));
        assert_eq!(
            unmod_cmp["deltas"].as_array().map(|a| a.len()),
            Some(0),
            "{id}: unmodified deltas must be empty"
        );

        let render = &report["unmodified"]["render_evidence"];
        assert_eq!(render["status"], "pass", "{id}: render evidence");
        assert!(
            !render["tool"].as_str().unwrap_or("").is_empty(),
            "{id}: missing render tool"
        );
        assert!(
            render["unmodified"]["pdf_pages"].as_u64().unwrap_or(0) > 0,
            "{id}: missing rendered page count"
        );
        assert_eq!(render["checks"]["pdf_export_succeeded"], Value::Bool(true));
        assert_eq!(
            render["checks"]["page_count_positive_and_stable"],
            Value::Bool(true)
        );

        let native = &report["unmodified"]["native_reopen"];
        assert_eq!(native["status"], "not run", "{id}: native reopen");
        assert!(
            !native["reason"].as_str().unwrap_or("").is_empty(),
            "{id}: native not-run reason"
        );
        assert_eq!(report["unmodified"]["product_path"]["status"], "not run");
        let stage_status = &report["unmodified"]["stage_status"];
        assert_eq!(stage_status["open_verified"], "not run");
        assert_eq!(stage_status["round_trip_verified"], "not run");
        assert_eq!(stage_status["protected_read_only"], "not run");
        assert_eq!(stage_status["failed"], Value::Bool(false));

        let is_combined = COMBINED.iter().any(|(cid, _)| *cid == id);
        let stages = &row["stages"];
        assert_eq!(stages["structure_verification"]["status"], "PASS", "{id}");
        assert_eq!(stages["unmodified_offline_semantic"]["status"], "PASS", "{id}");
        assert_eq!(stages["libreoffice_render"]["status"], "PASS", "{id}");
        assert_eq!(stages["open_verified"], "not run", "{id}");
        assert_eq!(stages["round_trip_verified"], "not run", "{id}");
        assert_eq!(stages["protected_read_only"], "not run", "{id}");
        assert_eq!(stages["native_desktop_reopen"], "not run", "{id}");
        assert_eq!(stages["product_open_edit_save"], "not run", "{id}");
        assert_eq!(stages["failed"], Value::Bool(false), "{id}");
        assert_eq!(row["known_failures"], Value::Array(Vec::new()));

        if is_combined {
            assert_eq!(case["role"], "combined-complex-case");
            assert!(
                !case["required_structure"]
                    .as_array()
                    .map(|a| a.is_empty())
                    .unwrap_or(true),
                "{id}: missing required_structure"
            );
            assert!(
                case["edit"]["allowed_deltas"]
                    .as_array()
                    .map(|a| !a.is_empty())
                    .unwrap_or(false),
                "{id}: missing allowed edit deltas"
            );
            let edited = &report["edited"];
            assert_eq!(edited["input_sha256"], source_sha);
            let edited_rel = edited["output_path"]
                .as_str()
                .expect("edited output path");
            assert_eq!(
                edited_rel,
                case["results_artifacts"]["edited_output"]
                    .as_str()
                    .expect("manifest edited path")
            );
            assert_eq!(
                row["edited_output_sha256"], edited["output_sha256"],
                "{id}: matrix edited hash"
            );
            assert_artifact_hash(
                &root,
                edited_rel,
                edited["output_sha256"].as_str().expect("edited sha"),
                id,
            );
            let edit_cmp = &edited["semantic_compare"];
            assert_eq!(edit_cmp["status"], "pass", "{id}: edited semantics");
            assert_eq!(
                edit_cmp["allowed_deltas"], case["edit"]["allowed_deltas"],
                "{id}: edited allowance"
            );
            assert_eq!(edit_cmp["deltas_count"].as_u64(), Some(0));
            assert_eq!(
                edit_cmp["deltas"].as_array().map(|a| a.len()),
                Some(0),
                "{id}: unexpected edited deltas"
            );
            assert_eq!(edited["render_evidence"]["status"], "pass");
            assert_eq!(
                edited["render_evidence"]["checks"]["original_token_visible"],
                Value::Bool(true)
            );
            assert_eq!(
                edited["render_evidence"]["edited"]["pdf_pages"],
                edited["render_evidence"]["unmodified"]["pdf_pages"],
                "{id}: edited page count must be stable"
            );
            assert_eq!(
                edited["render_evidence"]["checks"]["edited_token_visible"],
                Value::Bool(true)
            );
            assert_eq!(
                stages["edited_offline_semantic"]["status"], "PASS",
                "{id}: matrix edited explicit pass"
            );
            assert_eq!(
                stages["edited_offline_semantic"]["allowed_deltas"],
                case["edit"]["allowed_deltas"]
            );
        } else {
            assert_eq!(case["role"], "pinned-starter-no-edit-control");
            assert_eq!(report["edited"]["status"], "not applicable");
            assert_eq!(row["edited_output_sha256"], Value::Null);
            assert_eq!(stages["edited_offline_semantic"]["status"], "not applicable");
        }
    }
}

#[test]
fn combined_cases_certify_no_edit_and_manifest_declared_edits() {
    let root = repo_root();
    let manifest_path = root.join("botsampledocs/manifest.json");
    let tmp = unique_temp_dir(Path::new("/tmp/vibe1/wave2"), "office-4245-").expect("temp dir");

    // Certify every combined edited output through the manifest allowance.
    for (id, _) in COMBINED {
        let out_json = tmp.join(format!("{id}-edited.json"));
        let output = run(&[
            "certify",
            "--manifest",
            manifest_path.to_str().expect("manifest path"),
            "--root",
            root.to_str().expect("root path"),
            "--original",
            root.join("botsampledocs/cases").to_str().expect("cases dir"),
            "--roundtrip",
            root.join(format!("botsampledocs/results/{REVISION}/edited"))
                .to_str()
                .expect("edited dir"),
            "--case",
            id,
            "--json",
            out_json.to_str().expect("json path"),
        ]);
        assert!(
            output.status.success(),
            "{id} edited certify failed: stdout={} stderr={} report={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr),
            fs::read_to_string(&out_json).unwrap_or_default()
        );
        let report = read_json(&out_json);
        assert_eq!(report["ok"], Value::Bool(true), "{id}: certify ok");
        assert_eq!(report["summary"]["cases_passed"].as_u64(), Some(1));
        assert_eq!(report["summary"]["cases_failed"].as_u64(), Some(0));
        let cases = report["cases"].as_array().expect("certify cases");
        assert_eq!(cases.len(), 1);
        assert_eq!(cases[0]["status"], "round-trip verified", "{id}");
        assert_eq!(cases[0]["deltas_count"].as_u64(), Some(0));
    }

    // Legacy comparator must accept unmodified copies and reject raw edits when
    // the manifest allowance is not applied.
    let noedit_orig = tmp.join("noedit-orig");
    let noedit_rt = tmp.join("noedit-rt");
    let raw_orig = tmp.join("raw-orig");
    let raw_rt = tmp.join("raw-rt");
    for dir in [
        noedit_orig.as_path(),
        noedit_rt.as_path(),
        raw_orig.as_path(),
        raw_rt.as_path(),
    ] {
        fs::create_dir_all(dir).expect("temp corpus dir");
    }
    for (_, file) in COMBINED {
        let pristine = root.join("botsampledocs/cases").join(file);
        let unmodified = root.join(format!("botsampledocs/results/{REVISION}/unmodified")).join(file);
        let edited = root.join(format!("botsampledocs/results/{REVISION}/edited")).join(file);
        fs::copy(&pristine, noedit_orig.join(file)).expect("copy pristine");
        fs::copy(&unmodified, noedit_rt.join(file)).expect("copy unmodified");
        fs::copy(&pristine, raw_orig.join(file)).expect("copy pristine");
        fs::copy(&edited, raw_rt.join(file)).expect("copy edited");
    }
    let noedit_json = tmp.join("noedit.json");
    let output = run(&[
        "compare",
        "--original",
        noedit_orig.to_str().expect("orig dir"),
        "--roundtrip",
        noedit_rt.to_str().expect("rt dir"),
        "--threshold",
        "1",
        "--json",
        noedit_json.to_str().expect("json path"),
    ]);
    assert!(
        output.status.success(),
        "unmodified combined corpus failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report = read_json(&noedit_json);
    assert_eq!(report["summary"]["passed"], Value::Bool(true));
    assert_eq!(report["summary"]["files_matched"].as_u64(), Some(3));
    assert_eq!(report["summary"]["semantic_failures"].as_u64(), Some(0));

    let raw_json = tmp.join("raw.json");
    let output = run(&[
        "compare",
        "--original",
        raw_orig.to_str().expect("orig dir"),
        "--roundtrip",
        raw_rt.to_str().expect("rt dir"),
        "--threshold",
        "1",
        "--json",
        raw_json.to_str().expect("json path"),
    ]);
    assert!(!output.status.success(), "raw edited files must not pass without allowance");
    let report = read_json(&raw_json);
    assert_eq!(report["summary"]["passed"], Value::Bool(false));
    assert_eq!(report["summary"]["semantic_failures"].as_u64(), Some(3));
}
