//! #4247 regression checks: pinned workday negative controls, solo/full-corpus
//! runs, permitted edits with dependent updates and before/after results.

#[path = "../../../src/bin/office_support/mod.rs"]
mod support;
#[path = "../../../src/bin/office_fidelity/mod.rs"]
mod office_fidelity;
#[path = "office_fidelity_controls_support/mod.rs"]
mod office_fidelity_controls_support;

use office_fidelity_controls_support::*;
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use support::{sha256_hex, unique_temp_dir, zip_entries, zip_read_entry};

#[test]
fn negative_controls_pin_workday_sources_and_run_solo_and_full_corpus() {
    let root = repo_root();
    let manifest = read_json(&root.join("botsampledocs/manifest.json"));
    let controls = manifest["negative_controls"].as_array().expect("negative controls");
    assert!(controls.len() >= 10, "expanded manifest controls must all be exercised");
    for (id, expected_sha, expected_path) in [
        ("NEG-DOCX-CHANGED-HEADER", "9c3fe74a88f3e699e087ff08958c0099f7eee7b232e41a972d9f9052694190fa", FIN_DOCX),
        ("NEG-XLSX-WRONG-FORMULA", "ae68d63653ee2b02f5f37281b97446e4f5641f55715b957429e5cfc61e84a9d7", FIN_XLSX),
        ("NEG-PPTX-SWAPPED-PICTURES", "c93cbd2f6e7d9bb98350ba26c9af23a1674f33908316f33d0cff1c25ae4eeeb0", DECK),
    ] {
        let control = controls
            .iter()
            .find(|c| c["id"] == id)
            .unwrap_or_else(|| panic!("missing control {id}"));
        assert_eq!(control["source"]["local_path"], expected_path);
        let bytes = read_repo(expected_path);
        assert_eq!(sha256_hex(&bytes), expected_sha);
    }

    let tmp = unique_temp_dir(Path::new(TMP_PARENT), "issue-4247-controls-").expect("temp dir");
    let full_json = tmp.join("controls-full.json");
    let output = run(&[
        "negative-controls",
        "--manifest",
        root.join("botsampledocs/manifest.json").to_str().unwrap(),
        "--root",
        root.to_str().unwrap(),
        "--json",
        full_json.to_str().unwrap(),
    ]);
    assert!(output.status.success(), "full controls failed: {}", String::from_utf8_lossy(&output.stderr));
    let report = read_json(&full_json);
    assert_eq!(report["ok"], Value::Bool(true));
    let reported = report["controls"].as_array().expect("controls");
    let manifest_ids: BTreeSet<String> = controls
        .iter()
        .map(|control| control["id"].as_str().expect("manifest control id").to_string())
        .collect();
    let reported_ids: BTreeSet<String> = reported
        .iter()
        .map(|control| control["id"].as_str().expect("reported control id").to_string())
        .collect();
    assert_eq!(manifest_ids.len(), controls.len(), "manifest control ids are unique");
    assert_eq!(reported_ids.len(), reported.len(), "reported control ids are unique");
    assert_eq!(reported_ids, manifest_ids, "the full approved manifest must be exercised");
    for control in reported {
        let id = control["id"].as_str().unwrap_or("");
        assert_eq!(control["passed"], Value::Bool(true), "{control}");
        let source = control["source"].as_str().unwrap_or("");
        assert!(
            source.starts_with("pinned-fixture:") || source.contains("synthetic-equivalent"),
            "{control}"
        );
        assert_eq!(control["diagnostic"].as_str().unwrap_or("").contains("missing fixture"), false);
    }
    let header = reported.iter().find(|c| c["id"] == "NEG-DOCX-CHANGED-HEADER").unwrap();
    for needle in ["word/header1.xml", "FIN-204", "FIN-999", "section"] {
        assert!(header["diagnostic"].as_str().unwrap_or("").contains(needle));
    }
    let formula = reported.iter().find(|c| c["id"] == "NEG-XLSX-WRONG-FORMULA").unwrap();
    for needle in ["F7", "D7-E7", "D7+E7", "stale cache"] {
        assert!(formula["diagnostic"].as_str().unwrap_or("").contains(needle));
    }
    let picture = reported.iter().find(|c| c["id"] == "NEG-PPTX-SWAPPED-PICTURES").unwrap();
    for needle in ["ppt/slides/slide6.xml", "shape id=", "relationship", "sha256"] {
        assert!(picture["diagnostic"].as_str().unwrap_or("").contains(needle));
    }
    for id in ["NEG-DOCX-CHANGED-HEADER", "NEG-XLSX-WRONG-FORMULA", "NEG-PPTX-SWAPPED-PICTURES"] {
        let solo_json = tmp.join(format!("solo-{id}.json"));
        let output = run(&[
            "negative-controls",
            "--manifest",
            root.join("botsampledocs/manifest.json").to_str().unwrap(),
            "--root",
            root.to_str().unwrap(),
            "--case",
            id,
            "--json",
            solo_json.to_str().unwrap(),
        ]);
        assert!(output.status.success(), "solo {id} failed: {}", String::from_utf8_lossy(&output.stderr));
        let solo = read_json(&solo_json);
        assert_eq!(solo["ok"], Value::Bool(true));
        assert_eq!(solo["selected_case"], id);
        let items = solo["controls"].as_array().expect("solo controls");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0]["id"], id);
        assert_eq!(items[0]["passed"], Value::Bool(true));
    }
    let unknown = run(&[
        "negative-controls",
        "--manifest",
        root.join("botsampledocs/manifest.json").to_str().unwrap(),
        "--root",
        root.to_str().unwrap(),
        "--case",
        "NEG-MISSING-CASE",
    ]);
    assert!(!unknown.status.success(), "unknown control case must fail");

    let manifest_text = fs::read_to_string(root.join("botsampledocs/manifest.json")).unwrap();
    let missing_text = manifest_text.replace(
        "botsampledocs/fixtures/FIN-204 Daily review.xlsx",
        "botsampledocs/fixtures/Does_Not_Exist.xlsx",
    );
    assert_ne!(missing_text, manifest_text);
    let missing_manifest = tmp.join("missing-control-manifest.json");
    write_file(&missing_manifest, missing_text.as_bytes());
    let missing_json = tmp.join("missing-control.json");
    let output = run(&[
        "negative-controls",
        "--manifest",
        missing_manifest.to_str().unwrap(),
        "--root",
        root.to_str().unwrap(),
        "--case",
        "NEG-XLSX-WRONG-FORMULA",
        "--json",
        missing_json.to_str().unwrap(),
    ]);
    assert!(!output.status.success(), "missing control fixture must fail explicitly");
    let missing = read_json(&missing_json);
    assert_eq!(missing["ok"], Value::Bool(false));
    let item = &missing["controls"][0];
    assert_eq!(item["passed"], Value::Bool(false));
    assert_eq!(item["source"], "missing-local-fixture");
    assert!(item["diagnostic"].as_str().unwrap_or("").contains("missing fixture"));

    // Full 203 positive-control corpus: 200 workday files + 3 pinned starters.
    let original_dir = tmp.join("full-original");
    let roundtrip_dir = tmp.join("full-roundtrip");
    let archive_bytes = read_repo(ARCHIVE);
    assert_eq!(sha256_hex(&archive_bytes), "6346bc44f0427e5e46ac377ffafd79f1e20552a5bd896fd4d9793acc93790084");
    let mut positive_count = 0usize;
    for info in zip_entries(&archive_bytes).expect("archive entries") {
        let lower = info.name.to_lowercase();
        if !(lower.ends_with(".docx") || lower.ends_with(".xlsx") || lower.ends_with(".pptx")) {
            continue;
        }
        let rel = info.name.strip_prefix("bottemplates/sample-workday/").unwrap_or(&info.name);
        let data = zip_read_entry(&archive_bytes, &info).expect("archive entry");
        write_file(&original_dir.join(rel), &data);
        write_file(&roundtrip_dir.join(rel), &data);
        positive_count += 1;
    }
    assert_eq!(positive_count, 200);
    for (rel, fixture) in [
        ("pinned/DOCX-RESUME-01.docx", "bottest/tests/fixtures/office-fidelity/Alex_Rivera_Resume_Futuristic.docx"),
        ("pinned/XLSX-PAINEL-01.xlsx", "bottest/tests/fixtures/office-fidelity/Painel_Financeiro_Completo.xlsx"),
        ("pinned/PPTX-NUTRITION-01.pptx", DECK),
    ] {
        let data = read_repo(fixture);
        write_file(&original_dir.join(rel), &data);
        write_file(&roundtrip_dir.join(rel), &data);
        positive_count += 1;
    }
    assert_eq!(positive_count, 203);
    let positive_json = tmp.join("full-positive.json");
    let output = run(&[
        "--original", original_dir.to_str().unwrap(),
        "--roundtrip", roundtrip_dir.to_str().unwrap(),
        "--threshold", "1",
        "--json", positive_json.to_str().unwrap(),
    ]);
    assert!(output.status.success(), "203 positive controls failed: {}", String::from_utf8_lossy(&output.stderr));
    let positive = read_json(&positive_json);
    assert_eq!(positive["summary"]["files_total"].as_u64(), Some(203));
    assert_eq!(positive["summary"]["files_passed"].as_u64(), Some(203));
    assert_eq!(positive["summary"]["semantic_failures"].as_u64(), Some(0));
    assert_eq!(positive["summary"]["passed"], Value::Bool(true));

    let docx_orig = read_repo(FIN_DOCX);
    let xlsx_orig = read_repo(FIN_XLSX);
    let pptx_orig = read_repo(DECK);
    let cases: Vec<(&str, &str, &str, Vec<u8>, Vec<u8>)> = vec![
        ("NEG-DOCX-CHANGED-HEADER", DOCX_MEMBER, "header", docx_orig.clone(), mutate_header(&docx_orig)),
        ("NEG-XLSX-WRONG-FORMULA", XLSX_MEMBER, "formula", xlsx_orig.clone(), mutate_formula(&xlsx_orig)),
        ("NEG-PPTX-SWAPPED-PICTURES", PPTX_MEMBER, "picture", pptx_orig.clone(), mutate_pictures(&pptx_orig)),
    ];
    for (id, member, category, orig, mutated) in &cases {
        write_file(&roundtrip_dir.join(member), mutated);
        let full_report = tmp.join(format!("full-{id}.json"));
        let output = run(&[
            "--original", original_dir.to_str().unwrap(),
            "--roundtrip", roundtrip_dir.to_str().unwrap(),
            "--threshold", "1",
            "--json", full_report.to_str().unwrap(),
        ]);
        assert!(!output.status.success(), "{id} full corpus unexpectedly passed");
        let report = read_json(&full_report);
        assert_eq!(report["summary"]["files_total"].as_u64(), Some(203));
        assert_eq!(report["summary"]["semantic_failures"].as_u64(), Some(1));
        assert_eq!(report["summary"]["passed"], Value::Bool(false));
        let entry = report["files"]
            .as_array()
            .expect("files")
            .iter()
            .find(|f| f["path"] == *member)
            .unwrap_or_else(|| panic!("missing {member}"));
        assert_eq!(entry["semantic_ok"], Value::Bool(false));
        assert!(entry["deltas"].as_array().expect("deltas").iter().any(|d| d["category"] == *category));
        write_file(&roundtrip_dir.join(member), orig);

        let solo_orig = tmp.join(format!("solo-orig-{id}"));
        let solo_rt = tmp.join(format!("solo-rt-{id}"));
        write_file(&solo_orig.join(member), orig);
        write_file(&solo_rt.join(member), mutated);
        let solo_report = tmp.join(format!("solo-compare-{id}.json"));
        let output = run(&[
            "--original", solo_orig.to_str().unwrap(),
            "--roundtrip", solo_rt.to_str().unwrap(),
            "--threshold", "0",
            "--json", solo_report.to_str().unwrap(),
        ]);
        assert!(!output.status.success(), "{id} solo at threshold 0 unexpectedly passed");
        let report = read_json(&solo_report);
        assert_eq!(report["summary"]["files_total"].as_u64(), Some(1));
        assert_eq!(report["summary"]["semantic_failures"].as_u64(), Some(1));
    }
}

#[test]
fn legitimate_edits_and_dependent_updates_pass_while_neighbors_fail() {
    let docx = read_repo(FIN_DOCX);
    let docx_edited = edit_docx_body(&docx);
    let docx_neighbor = mutate_header(&docx);
    assert_allowed(&docx, &docx_edited, "docx", &docx_allowance(), &docx_neighbor, "header");

    let xlsx = read_repo(FIN_XLSX);
    let xlsx_edited = edit_xlsx_dependents(&xlsx);
    let xlsx_neighbor = rebuild_part(&xlsx, "xl/worksheets/sheet1.xml", |text| {
        replace_cell_value(text, "D8", "25")
    });
    assert_allowed(&xlsx, &xlsx_edited, "xlsx", &xlsx_allowance(), &xlsx_neighbor, "value");

    let pptx = read_repo(DECK);
    let pptx_edited = edit_pptx_slide1(&pptx);
    let pptx_neighbor = mutate_pictures(&pptx);
    assert_allowed(&pptx, &pptx_edited, "pptx", &pptx_allowance(), &pptx_neighbor, "picture");
}

#[test]
fn certify_applies_allowed_deltas_and_rejects_neighbor_edits() {
    let tmp = unique_temp_dir(Path::new(TMP_PARENT), "issue-4247-certify-").expect("temp dir");
    let manifest_root = tmp.join("root");
    let original = manifest_root.join("original");
    let roundtrip = manifest_root.join("roundtrip");
    let docx = read_repo(FIN_DOCX);
    let xlsx = read_repo(FIN_XLSX);
    let pptx = read_repo(DECK);
    let edited = [
        ("doc.docx", docx.clone(), edit_docx_body(&docx), "docx", docx_allowance()),
        ("sheet.xlsx", xlsx.clone(), edit_xlsx_dependents(&xlsx), "xlsx", xlsx_allowance()),
        ("deck.pptx", pptx.clone(), edit_pptx_slide1(&pptx), "pptx", pptx_allowance()),
    ];
    let mut cases = Vec::new();
    for (name, orig, changed, format, allowance) in &edited {
        write_file(&original.join(name), orig);
        write_file(&roundtrip.join(name), changed);
        cases.push(json!({
            "id": format!("LEGIT-{}", format.to_uppercase()),
            "format": format,
            "source": {"local_path": format!("original/{name}"), "sha256": sha256_hex(orig)},
            "expected_structure": {},
            "edit": {"applied": true, "allowed_deltas": allowance["allowed_deltas"]}
        }));
    }
    let manifest = json!({
        "schema_version": 1,
        "corpus": "issue-4247-legitimate",
        "revision": "4247-test",
        "planned_combined_cases": [
            {"id": "DOCX-AGREEMENT-01"},
            {"id": "XLSX-CLOSE-01"},
            {"id": "PPTX-BOARD-01"}
        ],
        "negative_controls": [
            {"id": "NEG-DOCX-CHANGED-HEADER"},
            {"id": "NEG-XLSX-WRONG-FORMULA"},
            {"id": "NEG-PPTX-SWAPPED-PICTURES"}
        ],
        "cases": cases
    });
    let manifest_path = manifest_root.join("manifest.json");
    write_file(&manifest_path, serde_json::to_string_pretty(&manifest).unwrap().as_bytes());
    let report_path = tmp.join("legit-report.json");
    let output = run(&[
        "certify",
        "--manifest", manifest_path.to_str().unwrap(),
        "--root", manifest_root.to_str().unwrap(),
        "--original", original.to_str().unwrap(),
        "--roundtrip", roundtrip.to_str().unwrap(),
        "--json", report_path.to_str().unwrap(),
    ]);
    assert!(output.status.success(), "certify legitimate failed: stdout={} stderr={} report={}",
        String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr),
        fs::read_to_string(&report_path).unwrap_or_default());
    let report = read_json(&report_path);
    assert_eq!(report["ok"], Value::Bool(true));
    assert_eq!(report["summary"]["cases_executed"].as_u64(), Some(3));
    assert_eq!(report["summary"]["cases_passed"].as_u64(), Some(3));
    for case in report["cases"].as_array().expect("cases") {
        assert_eq!(case["semantic_ok"], Value::Bool(true), "{case}");
        assert_eq!(case["score"].as_f64(), Some(1.0), "{case}");
    }

    let neighbor_rt = tmp.join("neighbor-roundtrip");
    for (name, _, changed, _, _) in &edited {
        write_file(&neighbor_rt.join(name), changed);
    }
    write_file(
        &neighbor_rt.join("sheet.xlsx"),
        &rebuild_part(&xlsx, "xl/worksheets/sheet1.xml", |text| {
            replace_cell_value(text, "D8", "25")
        }),
    );
    let bad_report = tmp.join("neighbor-report.json");
    let output = run(&[
        "certify",
        "--manifest", manifest_path.to_str().unwrap(),
        "--root", manifest_root.to_str().unwrap(),
        "--original", original.to_str().unwrap(),
        "--roundtrip", neighbor_rt.to_str().unwrap(),
        "--json", bad_report.to_str().unwrap(),
    ]);
    assert!(!output.status.success(), "neighbor edit unexpectedly passed certify");
    let report = read_json(&bad_report);
    assert_eq!(report["ok"], Value::Bool(false));
    let sheet_case = report["cases"]
        .as_array()
        .expect("cases")
        .iter()
        .find(|c| c["id"] == "LEGIT-XLSX")
        .expect("xlsx case");
    assert_eq!(sheet_case["passed"], Value::Bool(false));
    assert_eq!(sheet_case["semantic_ok"], Value::Bool(false));
}

#[test]
fn result_artifacts_record_203_positives_three_negatives_and_legitimate_edits() {
    let root = repo_root();
    let before = read_json(&root.join("botsampledocs/results/4247/before.json"));
    let after = read_json(&root.join("botsampledocs/results/4247/after.json"));
    for (phase, report) in [("before", &before), ("after", &after)] {
        assert_eq!(report["issue"], 4247, "{phase}");
        assert_eq!(report["positive_controls"]["total"].as_u64(), Some(203), "{phase}");
        assert_eq!(report["positive_controls"]["files"].as_array().map(|a| a.len()), Some(203), "{phase}");
        assert_eq!(report["negative_controls"]["total"].as_u64(), Some(3), "{phase}");
        assert_eq!(report["negative_controls"]["files"].as_array().map(|a| a.len()), Some(3), "{phase}");
        assert_eq!(report["legitimate_edited"]["total"].as_u64(), Some(3), "{phase}");
        assert_eq!(report["legitimate_edited"]["files"].as_array().map(|a| a.len()), Some(3), "{phase}");
    }
    assert_eq!(before["phase"], "before");
    assert_eq!(after["phase"], "after");
    assert_eq!(before["negative_controls"]["summary"]["passed"].as_bool(), Some(true));
    assert_eq!(after["positive_controls"]["summary"]["passed"].as_bool(), Some(true));
    assert_eq!(after["positive_controls"]["summary"]["semantic_failures"].as_u64(), Some(0));
    assert_eq!(after["negative_controls"]["summary"]["passed"].as_bool(), Some(false));
    for file in after["negative_controls"]["files"].as_array().expect("negatives") {
        assert_eq!(file["semantic_ok"].as_bool(), Some(false), "{file}");
        assert_eq!(file["passed"].as_bool(), Some(false), "{file}");
        assert!(file["diagnostic"].as_str().unwrap_or("").len() > 10, "{file}");
    }
    for file in after["legitimate_edited"]["files"].as_array().expect("legitimate") {
        assert_eq!(file["semantic_ok"].as_bool(), Some(true), "{file}");
        assert_eq!(file["passed"].as_bool(), Some(true), "{file}");
    }
    for file in after["positive_controls"]["files"].as_array().expect("positives") {
        assert_eq!(file["passed"].as_bool(), Some(true), "{file}");
        assert_eq!(file["semantic_ok"].as_bool(), Some(true), "{file}");
        assert_eq!(file["score"].as_f64(), Some(1.0), "{file}");
    }
}
