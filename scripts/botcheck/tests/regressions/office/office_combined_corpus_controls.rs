//! Regression coverage for #4246: pinned combined corpus metadata, controls,
//! offline cache resolution/tamper rejection and per-fixture green/failing
//! mutation evidence for #4169.

#[path = "../../../src/bin/office_support/mod.rs"]
mod support;

use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use support::{sha256_hex, unique_temp_dir};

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

fn stdout_json(output: &Output) -> Value {
    let text = String::from_utf8_lossy(&output.stdout);
    serde_json::from_str(&text).unwrap_or_else(|e| {
        panic!(
            "binary did not emit JSON: {e}\nstdout={}\nstderr={}",
            text,
            String::from_utf8_lossy(&output.stderr)
        )
    })
}

fn read_json(path: &Path) -> Value {
    let text = fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    serde_json::from_str(&text)
        .unwrap_or_else(|e| panic!("invalid JSON in {}: {e}", path.display()))
}

fn write_file(path: &Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .unwrap_or_else(|e| panic!("mkdir {}: {e}", parent.display()));
    }
    fs::write(path, bytes).unwrap_or_else(|e| panic!("write {}: {e}", path.display()));
}

fn copy_tree(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).unwrap_or_else(|e| panic!("mkdir {}: {e}", dst.display()));
    let entries = fs::read_dir(src).unwrap_or_else(|e| panic!("read {}: {e}", src.display()));
    for entry in entries {
        let entry = entry.unwrap_or_else(|e| panic!("read entry: {e}"));
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if from.is_dir() {
            copy_tree(&from, &to);
        } else {
            write_file(&to, &fs::read(&from).unwrap_or_else(|e| panic!("read {}: {e}", from.display())));
        }
    }
}

fn assert_file_hash(root: &Path, rel: &str, expected: &str, label: &str) {
    let path = root.join(rel);
    assert!(path.is_file(), "{label}: missing {}", path.display());
    let actual = sha256_hex(&fs::read(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display())));
    assert_eq!(actual, expected, "{label}: hash mismatch for {rel}");
}

#[test]
fn manifest_pins_controls_renders_fonts_and_combined_metadata() {
    let root = repo_root();
    let manifest_path = root.join("botsampledocs/manifest.json");
    let manifest = read_json(&manifest_path);
    assert_eq!(manifest["revision"], "2026-12-17.1");
    assert_ne!(manifest["status"], "scaffolding");
    assert_eq!(manifest["provenance"]["personal_metadata_stripped"], Value::Bool(true));
    assert_eq!(
        manifest["provenance"]["combined_fixture_origin"]["personal_metadata_stripped"],
        Value::Bool(true)
    );
    assert!(manifest["provenance"]["generation_instructions"]["steps"]
        .as_array()
        .map(|a| !a.is_empty())
        .unwrap_or(false));
    assert_eq!(
        manifest["provenance"]["generation_instructions"]["no_macros"],
        Value::Bool(true)
    );
    assert_eq!(manifest["provenance"]["generation_instructions"]["no_external_relationships"], Value::Bool(false));
    let external_policy = manifest["provenance"]["generation_instructions"]["external_relationships_policy"]
        .as_str()
        .expect("external relationships policy");
    assert!(external_policy.contains("https://example.invalid/contract"), "{external_policy}");
    let negative_ids: Vec<String> = manifest["negative_controls"]
        .as_array()
        .expect("negative controls")
        .iter()
        .map(|control| control["id"].as_str().unwrap_or("").to_string())
        .collect();
    assert!(
        negative_ids.contains(&"NEG-DOCX-EXTERNAL-HYPERLINK-TARGET".to_string()),
        "missing external hyperlink negative control: {negative_ids:?}"
    );

    let fonts = &manifest["reference_environment"]["fonts"];
    assert_eq!(fonts["pinned"], Value::Bool(true));
    let font_files = fonts["local_files"].as_object().expect("pinned local font files");
    assert!(!font_files.is_empty());
    for (path, info) in font_files {
        let expected = info["sha256"].as_str().expect("font sha256");
        let font_path = Path::new(path);
        if font_path.is_file() {
            let actual = sha256_hex(&fs::read(font_path).unwrap_or_else(|e| panic!("read font {path}: {e}")));
            assert_eq!(actual, expected, "font hash mismatch for {path}");
        }
    }
    assert!(fonts["installation_instructions"]
        .as_array()
        .map(|a| !a.is_empty())
        .unwrap_or(false));

    let render = &manifest["reference_environment"]["render"];
    assert_eq!(render["status"], "pinned");
    assert_eq!(render["format"], "PNG");
    assert_eq!(render["dpi"].as_i64(), Some(96));
    assert_eq!(render["locale"], "C.UTF-8");
    assert!(render["tolerances"].as_object().map(|o| !o.is_empty()).unwrap_or(false));

    let cache = &manifest["cache_resolution"];
    assert_eq!(cache["environment_variable"], "BOTSAMPLEDOCS_CACHE");
    assert_eq!(cache["implemented_in"], "scripts/botcheck/src/bin/office_fidelity/corpus.rs");
    assert!(root.join(cache["implemented_in"].as_str().unwrap_or("")).is_file());

    let log_rel = manifest["issue_4169_log"].as_str().expect("issue 4169 log path");
    let log = read_json(&root.join(log_rel));
    let log_cases = log["cases"].as_array().expect("issue 4169 log cases");
    let log_ids: Vec<String> = log_cases
        .iter()
        .map(|c| c["case_id"].as_str().unwrap_or("").to_string())
        .collect();
    for required in ["DOCX-AGREEMENT-01", "XLSX-CLOSE-01", "PPTX-BOARD-01"] {
        assert!(log_ids.contains(&required.to_string()), "missing #4169 log for {required}");
    }

    let cases = manifest["cases"].as_array().expect("manifest cases");
    assert_eq!(cases.len(), 6);
    for case in cases {
        let id = case["id"].as_str().unwrap_or("<missing>");
        assert!(
            case["preconditions"].as_array().map(|a| !a.is_empty()).unwrap_or(false),
            "{id}: missing preconditions"
        );
        let native_status = case["native_expected"]["status"].as_str().unwrap_or("");
        assert!(!native_status.is_empty() && native_status != "not-run", "{id}: native_expected status");
        let visual = &case["visual"];
        assert!(!visual["approved_by"].as_str().unwrap_or("").is_empty(), "{id}: approved_by");
        let baseline_rel = visual["baseline"].as_str().unwrap_or("");
        let baseline_sha = visual["baseline_sha256"].as_str().unwrap_or("");
        assert_file_hash(&root, baseline_rel, baseline_sha, &format!("{id} baseline"));
        if case["role"] == "combined-complex-case" {
            assert_eq!(case["source"]["metadata_stripped"], Value::Bool(true), "{id}: metadata_stripped");
            let source_sha = case["source"]["sha256"].as_str().unwrap_or("");
            let source_rel = case["source"]["local_path"].as_str().unwrap_or("");
            assert_file_hash(&root, source_rel, source_sha, &format!("{id} source"));
            assert!(!case["source"]["generation_instructions"].as_str().unwrap_or("").is_empty());
            let external = case["expected_structure"]["external_relationships"]
                .as_array()
                .unwrap_or_else(|| panic!("{id}: missing expected_structure.external_relationships"));
            if id == "DOCX-AGREEMENT-01" {
                assert_eq!(external.len(), 1, "{id}: declared external relationships");
                assert_eq!(external[0]["owner"], "word/document.xml", "{id}: external owner");
                assert_eq!(external[0]["id"], "rId11", "{id}: external relationship id");
                assert_eq!(external[0]["type_suffix"], "/hyperlink", "{id}: external type");
                assert_eq!(
                    external[0]["target"], "https://example.invalid/contract",
                    "{id}: external target"
                );
                assert_eq!(external[0]["target_mode"], "External", "{id}: external target mode");
                assert_eq!(
                    external[0]["policy"], "allowed-inert-hyperlink-never-fetched-or-activated",
                    "{id}: external policy"
                );
                assert_eq!(
                    case["source"]["no_external_relationships"], Value::Bool(false),
                    "{id}: source external claim must match declaration"
                );
                assert!(
                    case["preconditions"].as_array().map(|items| items.iter().any(|item| {
                        let text = item.as_str().unwrap_or("");
                        text.contains("rId11") && text.contains("https://example.invalid/contract")
                    })).unwrap_or(false),
                    "{id}: precondition must disclose the declared inert hyperlink"
                );
            } else {
                assert!(external.is_empty(), "{id}: unexpected declared external relationships");
                assert_eq!(
                    case["source"]["no_external_relationships"], Value::Bool(true),
                    "{id}: source external claim must match declaration"
                );
            }
            let locale = case["source"]["locale"].as_str().unwrap_or("");
            assert!(
                case["preconditions"].as_array().map(|items| items.iter().any(|item| {
                    item.as_str().unwrap_or("").contains(&format!("locale {} and", locale))
                })).unwrap_or(false),
                "{id}: locale precondition must match source.locale={locale}"
            );
            let controls = &case["controls"];
            for key in ["no_edit", "edited"] {
                let rel = controls[key]["path"].as_str().unwrap_or("");
                let sha = controls[key]["sha256"].as_str().unwrap_or("");
                assert_file_hash(&root, rel, sha, &format!("{id} {key}"));
            }
            if id == "DOCX-AGREEMENT-01" {
                for key in ["accept_all", "reject_all"] {
                    let rel = controls[key]["path"].as_str().unwrap_or("");
                    let sha = controls[key]["sha256"].as_str().unwrap_or("");
                    assert_file_hash(&root, rel, sha, &format!("{id} {key}"));
                }
            }
            let renders = controls["renders"].as_object().expect("control renders map");
            assert!(!renders.is_empty(), "{id}: no renders pinned");
            for (control, pages) in renders {
                let pages = pages.as_array().expect("render pages");
                assert!(!pages.is_empty(), "{id}: empty renders for {control}");
                for page in pages {
                    let rel = page["path"].as_str().unwrap_or("");
                    let sha = page["sha256"].as_str().unwrap_or("");
                    assert_file_hash(&root, rel, sha, &format!("{id} render {control}"));
                }
            }
            let mutations = case["combined_controls"]["failing_mutations"]
                .as_array()
                .expect("failing mutations");
            assert!(!mutations.is_empty(), "{id}: missing failing mutation");
            for mutation in mutations {
                assert!(!mutation["part"].as_str().unwrap_or("").is_empty());
                let expected = &mutation["expected_diagnostic"];
                assert!(!expected["category"].as_str().unwrap_or("").is_empty());
                assert!(expected["must_include"].as_array().map(|a| !a.is_empty()).unwrap_or(false));
            }
        } else {
            assert_eq!(case["source"]["metadata_stripped"], Value::Bool(false), "{id}: starter metadata flag");
        }
    }

    let tmp = unique_temp_dir(Path::new("/tmp/opencode"), "office-4246-manifest-").expect("temp dir");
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
    let verified = report["cases"].as_array().expect("verified cases");
    let docx = verified
        .iter()
        .find(|case| case["id"] == "DOCX-AGREEMENT-01")
        .expect("verified DOCX case");
    assert_eq!(docx["external_relationships"].as_u64(), Some(1));
    for id in ["XLSX-CLOSE-01", "PPTX-BOARD-01"] {
        let case = verified
            .iter()
            .find(|case| case["id"] == id)
            .unwrap_or_else(|| panic!("verified case {id}"));
        assert_eq!(case["external_relationships"].as_u64(), Some(0), "{id}");
    }
}

#[test]
fn manifest_external_relationship_declaration_is_enforced() {
    let root = repo_root();
    let manifest_path = root.join("botsampledocs/manifest.json");
    let tmp = unique_temp_dir(Path::new("/tmp/opencode"), "office-4246-external-").expect("temp dir");
    let docx_index = read_json(&manifest_path)["cases"]
        .as_array()
        .expect("manifest cases")
        .iter()
        .position(|case| case["id"] == "DOCX-AGREEMENT-01")
        .expect("DOCX case index");

    // Removing the declaration leaves the real DOCX hyperlink undeclared.
    let mut undeclared = read_json(&manifest_path);
    undeclared["cases"][docx_index]["expected_structure"]
        .as_object_mut()
        .expect("DOCX expected_structure")
        .remove("external_relationships");
    let undeclared_path = tmp.join("undeclared.json");
    write_file(
        &undeclared_path,
        &serde_json::to_vec(&undeclared).expect("serialize undeclared manifest"),
    );
    let undeclared_report_path = tmp.join("undeclared-report.json");
    let output = run(&[
        "verify-manifest",
        "--manifest",
        undeclared_path.to_str().unwrap(),
        "--root",
        root.to_str().unwrap(),
        "--json",
        undeclared_report_path.to_str().unwrap(),
    ]);
    assert!(!output.status.success(), "undeclared external relationship must fail");
    let report = read_json(&undeclared_report_path);
    assert_eq!(report["ok"], Value::Bool(false));
    let errors = report["errors"].to_string();
    for needle in [
        "undeclared external relationship",
        "word/document.xml",
        "rId11",
        "https://example.invalid/contract",
    ] {
        assert!(errors.contains(needle), "missing {needle:?} in {errors}");
    }

    // Altering the declared target must fail as a missing declaration.
    let mut altered = read_json(&manifest_path);
    altered["cases"][docx_index]["expected_structure"]["external_relationships"][0]["target"] =
        Value::String("https://example.invalid/other".to_string());
    let altered_path = tmp.join("altered.json");
    write_file(
        &altered_path,
        &serde_json::to_vec(&altered).expect("serialize altered manifest"),
    );
    let altered_report_path = tmp.join("altered-report.json");
    let output = run(&[
        "verify-manifest",
        "--manifest",
        altered_path.to_str().unwrap(),
        "--root",
        root.to_str().unwrap(),
        "--json",
        altered_report_path.to_str().unwrap(),
    ]);
    assert!(!output.status.success(), "altered external target declaration must fail");
    let report = read_json(&altered_report_path);
    assert_eq!(report["ok"], Value::Bool(false));
    let errors = report["errors"].to_string();
    assert!(
        errors.contains("missing declared external relationship")
            && errors.contains("https://example.invalid/other")
            && errors.contains("undeclared external relationship")
            && errors.contains("https://example.invalid/contract"),
        "errors: {errors}"
    );

    // A true source.no_external_relationships claim contradicts the DOCX package.
    let mut contradicted = read_json(&manifest_path);
    contradicted["cases"][docx_index]["source"]["no_external_relationships"] = Value::Bool(true);
    let contradicted_path = tmp.join("contradicted.json");
    write_file(
        &contradicted_path,
        &serde_json::to_vec(&contradicted).expect("serialize contradicted manifest"),
    );
    let contradicted_report_path = tmp.join("contradicted-report.json");
    let output = run(&[
        "verify-manifest",
        "--manifest",
        contradicted_path.to_str().unwrap(),
        "--root",
        root.to_str().unwrap(),
        "--json",
        contradicted_report_path.to_str().unwrap(),
    ]);
    assert!(!output.status.success(), "contradicted external metadata claim must fail");
    let report = read_json(&contradicted_report_path);
    assert_eq!(report["ok"], Value::Bool(false));
    let errors = report["errors"].to_string();
    assert!(
        errors.contains("source.no_external_relationships=true contradicts 1 external relationship"),
        "errors: {errors}"
    );
}

#[test]
fn fresh_checkout_cache_prepare_offline_verify_and_tamper_rejection() {
    let root = repo_root();
    let manifest_path = root.join("botsampledocs/manifest.json");
    let tmp = unique_temp_dir(Path::new("/tmp/opencode"), "office-4246-cache-").expect("temp dir");
    let cache = tmp.join("cache");
    let prepare_json = tmp.join("prepare.json");
    let output = run(&[
        "prepare-cache",
        "--manifest",
        manifest_path.to_str().unwrap(),
        "--root",
        root.to_str().unwrap(),
        "--cache",
        cache.to_str().unwrap(),
        "--json",
        prepare_json.to_str().unwrap(),
    ]);
    assert!(
        output.status.success(),
        "prepare-cache failed: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let prepared = read_json(&prepare_json);
    assert_eq!(prepared["ok"], Value::Bool(true));
    // A single invalid pin used to disappear from an otherwise successful run.
    let invalid = tmp.join("incomplete.json");
    for field in ["sha256", "local_path"] {
        let mut partial = read_json(&manifest_path);
        let case = &mut partial["cases"][1];
        let id = case["id"].as_str().unwrap().to_string();
        case["source"][field] = Value::Null;
        write_file(&invalid, &serde_json::to_vec(&partial).unwrap());
        let failed = run(&["prepare-cache", "--manifest", invalid.to_str().unwrap(),
            "--root", root.to_str().unwrap(), "--cache", cache.to_str().unwrap()]);
        assert!(!failed.status.success(), "missing {field} for {id}");
        let report = stdout_json(&failed);
        assert_eq!(report["ok"], false);
        assert!(report["errors"].to_string().contains(&id));
    }
    let entries = prepared["entries"].as_array().expect("prepared entries");
    assert!(entries.len() >= 9, "expected six cases plus local negative controls");
    let docx_entry = entries
        .iter()
        .find(|entry| entry["id"] == "DOCX-AGREEMENT-01")
        .expect("DOCX cache entry");
    let docx_cache_path = PathBuf::from(docx_entry["cache_path"].as_str().expect("cache path"));
    assert!(docx_cache_path.is_file());
    for entry in entries {
        let cache_path = PathBuf::from(entry["cache_path"].as_str().unwrap_or(""));
        let expected = entry["sha256"].as_str().unwrap_or("");
        let actual = sha256_hex(&fs::read(&cache_path).unwrap_or_default());
        assert_eq!(actual, expected, "cache entry hash for {:?}", entry["id"]);
    }

    // Simulate a fresh checkout containing only repository metadata/results,
    // with all case/fixture files absent from the checkout tree and resolved
    // from the pinned local cache.
    let offline_root = tmp.join("offline-root");
    copy_tree(
        &root.join("botsampledocs/results"),
        &offline_root.join("botsampledocs/results"),
    );
    fs::create_dir_all(offline_root.join("botsampledocs")).expect("offline botsampledocs");
    write_file(
        &offline_root.join("botsampledocs/matrix.json"),
        &fs::read(root.join("botsampledocs/matrix.json")).expect("matrix"),
    );

    let verify_json = tmp.join("offline-verify.json");
    let output = run(&[
        "verify-manifest",
        "--manifest",
        manifest_path.to_str().unwrap(),
        "--root",
        offline_root.to_str().unwrap(),
        "--cache",
        cache.to_str().unwrap(),
        "--json",
        verify_json.to_str().unwrap(),
    ]);
    assert!(
        output.status.success(),
        "cache-backed verify-manifest failed: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let report = read_json(&verify_json);
    assert_eq!(report["ok"], Value::Bool(true));
    let report_cases = report["cases"].as_array().expect("verified cases");
    assert_eq!(report_cases.len(), 6);
    for case in report_cases {
        assert_eq!(case["status"], "pinned-ok", "case {:?}", case["id"]);
        assert_eq!(case["source_kind"], "cache", "case {:?}", case["id"]);
    }

    // A tampered cache entry must fail explicitly before work and must not
    // silently fall back to another copy.
    write_file(&docx_cache_path, b"tampered cached fixture");
    let tamper_json = tmp.join("tamper.json");
    let output = run(&[
        "verify-manifest",
        "--manifest",
        manifest_path.to_str().unwrap(),
        "--root",
        offline_root.to_str().unwrap(),
        "--cache",
        cache.to_str().unwrap(),
        "--json",
        tamper_json.to_str().unwrap(),
    ]);
    assert!(!output.status.success(), "tampered cache must fail");
    let report = read_json(&tamper_json);
    assert_eq!(report["ok"], Value::Bool(false));
    assert!(
        report["errors"]
            .as_array()
            .map(|errors| errors.iter().any(|e| {
                e.as_str()
                    .unwrap_or("")
                    .contains("cache hash mismatch for DOCX-AGREEMENT-01")
            }))
            .unwrap_or(false),
        "errors: {:?}",
        report["errors"]
    );

    // Empty cache and no local fixtures fail explicitly.
    let empty_cache = tmp.join("empty-cache");
    fs::create_dir_all(&empty_cache).expect("empty cache");
    let missing_json = tmp.join("missing.json");
    let output = run(&[
        "verify-manifest",
        "--manifest",
        manifest_path.to_str().unwrap(),
        "--root",
        offline_root.to_str().unwrap(),
        "--cache",
        empty_cache.to_str().unwrap(),
        "--json",
        missing_json.to_str().unwrap(),
    ]);
    assert!(!output.status.success(), "missing pinned fixtures must fail");
    let report = read_json(&missing_json);
    assert!(
        report["errors"]
            .as_array()
            .map(|errors| errors.iter().any(|e| {
                e.as_str().unwrap_or("").contains("missing pinned fixture")
            }))
            .unwrap_or(false),
        "errors: {:?}",
        report["errors"]
    );
}

#[test]
fn combined_controls_report_green_and_failing_mutation_per_combined_case() {
    let root = repo_root();
    let manifest_path = root.join("botsampledocs/manifest.json");
    let tmp = unique_temp_dir(Path::new("/tmp/opencode"), "office-4246-controls-").expect("temp dir");
    let out_json = tmp.join("combined-controls.json");
    let output = run(&[
        "combined-controls",
        "--manifest",
        manifest_path.to_str().unwrap(),
        "--root",
        root.to_str().unwrap(),
        "--json",
        out_json.to_str().unwrap(),
    ]);
    assert!(
        output.status.success(),
        "combined-controls failed: stdout={} stderr={} report={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
        fs::read_to_string(&out_json).unwrap_or_default()
    );
    let report = read_json(&out_json);
    assert_eq!(report["ok"], Value::Bool(true));
    let cases = report["cases"].as_array().expect("combined case reports");
    assert_eq!(cases.len(), 3);
    for id in ["DOCX-AGREEMENT-01", "XLSX-CLOSE-01", "PPTX-BOARD-01"] {
        let case = cases
            .iter()
            .find(|case| case["id"] == id)
            .unwrap_or_else(|| panic!("missing combined control report for {id}"));
        assert_eq!(case["green_control_passed"], Value::Bool(true), "{id}");
        assert_eq!(case["failing_mutation_passed"], Value::Bool(true), "{id}");
        assert_eq!(case["passed"], Value::Bool(true), "{id}");
        assert_eq!(case["no_edit_control"]["passed"], Value::Bool(true), "{id}");
        assert_eq!(case["no_edit_control"]["deltas_count"].as_u64(), Some(0), "{id}");
        assert_eq!(case["edited_control"]["passed"], Value::Bool(true), "{id}");
        assert_eq!(case["edited_control"]["deltas_count"].as_u64(), Some(0), "{id}");
        let mutations = case["failing_mutations"].as_array().expect("failing mutations");
        let expected_mutations = if id == "XLSX-CLOSE-01" { 2 } else { 1 };
        assert_eq!(mutations.len(), expected_mutations, "{id}");
        for mutation in mutations {
            assert_eq!(mutation["passed"], Value::Bool(true), "{id}");
            assert_eq!(mutation["rejected"], Value::Bool(true), "{id}");
            assert_eq!(mutation["category_ok"], Value::Bool(true), "{id}");
            assert_eq!(mutation["diagnostics_ok"], Value::Bool(true), "{id}");
        }
        let mutation = &mutations[0];
        assert_eq!(mutation["passed"], Value::Bool(true), "{id}");
        assert_eq!(mutation["rejected"], Value::Bool(true), "{id}");
        assert_eq!(mutation["category_ok"], Value::Bool(true), "{id}");
        assert_eq!(mutation["diagnostics_ok"], Value::Bool(true), "{id}");
        let diagnostic = mutation["diagnostic"].as_str().unwrap_or("");
        match id {
            "DOCX-AGREEMENT-01" => {
                assert!(diagnostic.contains("word/header1.xml"), "{diagnostic}");
                assert!(diagnostic.contains("Service Agreement — default/first header"), "{diagnostic}");
                assert!(diagnostic.contains("Tampered header"), "{diagnostic}");
                assert!(diagnostic.contains("section"), "{diagnostic}");
            }
            "XLSX-CLOSE-01" => {
                assert!(diagnostic.contains("C2"), "{diagnostic}");
                assert!(diagnostic.contains("ROUND(B2*4,0)"), "{diagnostic}");
                assert!(diagnostic.contains("ROUND(B2+4,0)"), "{diagnostic}");
                assert!(diagnostic.contains("stale cache"), "{diagnostic}");
            }
            "PPTX-BOARD-01" => {
                assert!(diagnostic.contains("ppt/slides/slide2.xml"), "{diagnostic}");
                assert!(diagnostic.contains("shape id=4"), "{diagnostic}");
                assert!(diagnostic.contains("relationship"), "{diagnostic}");
                assert!(diagnostic.contains("sha256"), "{diagnostic}");
            }
            _ => {}
        }
        let issue_log = &case["issue_4169_log"];
        assert_eq!(issue_log["issue"], 4169);
        assert_eq!(issue_log["case_id"], id);
        assert_eq!(issue_log["status"], "pass");
        assert_eq!(issue_log["green_control"], "pass");
        assert_eq!(issue_log["failing_mutation"], "pass");
    }
}
