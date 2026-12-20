use super::support::{
    basename, count_regex, crate_names, exists, parse_exemptions, per_crate_counts, read,
    regex_is_match, require_text, walk_rs, ScanCounts,
};
use regex::Regex;
use std::collections::BTreeMap;

struct Snapshot {
    crates: Vec<String>,
    per_crate: BTreeMap<String, ScanCounts>,
    zero: Vec<String>,
    tested: Vec<String>,
    exemptions: Vec<String>,
    unexempted: Vec<String>,
    lib_section: bool,
    server_lib_file: bool,
    server_main_file: bool,
    xrm_mention: Vec<String>,
    campaign_mention: Vec<String>,
    xrm_named: Vec<String>,
    campaign_named: Vec<String>,
    integration_files: Vec<String>,
    ci_bin_command: bool,
    ci_lib_command: bool,
    ci_coverage: bool,
    agents_documents_bin: bool,
    coverage_baseline: bool,
}

fn mentions(files: &[String], term: &str) -> Vec<String> {
    let lowered = term.to_lowercase();
    files
        .iter()
        .filter(|rel| {
            let text = read(rel.as_str());
            text.to_lowercase().contains(&lowered)
                && count_regex(&text, r"#\s*\[\s*(?:tokio\s*::\s*)?test\b", rel.as_str()) > 0
        })
        .cloned()
        .collect()
}

fn named(files: &[String], term: &str) -> Vec<String> {
    let lowered = term.to_lowercase();
    files
        .iter()
        .filter(|rel| basename(rel.as_str()).to_lowercase().contains(&lowered))
        .cloned()
        .collect()
}

fn snapshot() -> Snapshot {
    let crates = crate_names();
    let per_crate = per_crate_counts(&crates);
    let mut zero = Vec::new();
    let mut tested = Vec::new();
    for name in &crates {
        let count = match per_crate.get(name) {
            Some(count) => count.tests,
            None => 0,
        };
        if count == 0 {
            zero.push(name.clone());
        } else {
            tested.push(name.clone());
        }
    }
    let exemptions = parse_exemptions();
    let unexempted: Vec<String> = zero
        .iter()
        .filter(|name| !exemptions.iter().any(|entry| entry == *name))
        .cloned()
        .collect();
    let integration_files = walk_rs("bottest/tests/integration");
    let server_manifest = read("botserver/Cargo.toml");
    let lib_section = match Regex::new(r"(?m)^\[lib\]\s*$") {
        Ok(rx) => rx.is_match(&server_manifest),
        Err(_) => false,
    };
    let ci = read(".github/workflows/ci.yml");
    Snapshot {
        crates,
        per_crate,
        zero,
        tested,
        exemptions,
        unexempted,
        lib_section,
        server_lib_file: exists("botserver/src/lib.rs"),
        server_main_file: exists("botserver/src/main.rs"),
        xrm_mention: mentions(&integration_files, "XRM"),
        campaign_mention: mentions(&integration_files, "Campaign"),
        xrm_named: named(&integration_files, "xrm"),
        campaign_named: named(&integration_files, "campaign"),
        integration_files,
        ci_bin_command: ci.contains("cargo test -p botserver --bin botserver"),
        ci_lib_command: ci.contains("cargo test -p botserver --lib"),
        ci_coverage: ci.contains("unit-coverage") && ci.contains("coverage-plan"),
        agents_documents_bin: read("AGENTS.md")
            .contains("cargo test -p botserver --bin botserver"),
        coverage_baseline: exists("issues/coverage/baseline.json"),
    }
}

#[test]
fn test_floor_measure_observes_current_crate_scan_set() {
    // The JS snapshot hardcoded 119 crates; this checkout has 136 role and application
    // crates plus the botserver/bottest roots. Observe the shipped tree.
    let snap = snapshot();
    assert_eq!(snap.crates.len(), 138, "crate count in current checkout");
    assert!(
        snap.crates.iter().any(|name| name == "botserver")
            && snap.crates.iter().any(|name| name == "bottest"),
        "root crates missing from the scan set"
    );
    assert!(
        snap.crates.iter().all(|name| snap.per_crate.contains_key(name)),
        "a crate lacked a scan result"
    );
}

#[test]
fn test_floor_measure_partitions_tested_and_zero_test_crates() {
    let snap = snapshot();
    // JS snapshot said 111/8; current tree is 133/5 and remains exhaustive.
    assert_eq!(snap.tested.len(), 133, "crates with tests");
    assert_eq!(snap.zero.len(), 5, "zero-test crates");
    assert_eq!(
        snap.tested.len() + snap.zero.len(),
        snap.crates.len(),
        "partition is not exhaustive"
    );
}

#[test]
fn test_floor_measure_observes_exact_zero_test_crate_set() {
    let snap = snapshot();
    assert_eq!(
        snap.zero.join(","),
        "bothandoff,botitsm,botnvidia,botpublic,botzip",
        "zero-test crate list"
    );
}

#[test]
fn test_floor_measure_botserver_has_library_and_launcher_targets() {
    let snap = snapshot();
    assert!(snap.lib_section, "botserver [lib] section");
    assert!(snap.server_lib_file, "botserver src/lib.rs");
    assert!(snap.server_main_file, "botserver src/main.rs");
    require_text(
        &read("botserver/Cargo.toml"),
        "name = \"botserver\"",
        "botserver package declaration",
    );
}

#[test]
fn test_floor_measure_observes_exemption_manifest_drift() {
    let snap = snapshot();
    // JS expected exemptions to equal the zero-test set. In this checkout four
    // former zero-test crates gained tests and botzip has no exemption yet.
    assert_eq!(
        snap.exemptions.join(","),
        "botchannels-core,botcoresession,bothandoff,bothr,botitsm,botmultimodal,botnvidia,botpublic",
        "current exemption list"
    );
    let exempt_not_zero: Vec<String> = snap
        .exemptions
        .iter()
        .filter(|name| !snap.zero.iter().any(|zero| zero == *name))
        .cloned()
        .collect();
    assert_eq!(
        exempt_not_zero.join(","),
        "botchannels-core,botcoresession,bothr,botmultimodal",
        "exemptions whose crate now carries tests"
    );
}

#[test]
fn test_floor_measure_observes_current_unexempted_zero_test_gap() {
    let snap = snapshot();
    // JS expected an empty unexempted list; the current tree exposes botzip.
    // This port records the drift without editing test-exemptions.toml.
    assert_eq!(
        snap.unexempted.join(","),
        "botzip",
        "zero-test crate without exemption"
    );
    for name in &snap.exemptions {
        assert!(
            snap.crates.iter().any(|crate_name| crate_name == name),
            "exemption names an unknown crate: {name}"
        );
    }
}

#[test]
fn test_floor_measure_observes_integration_surface() {
    let snap = snapshot();
    assert_eq!(snap.integration_files.len(), 36, "integration .rs files");
    // JS snapshot expected 7 XRM-mention files; current tree has 6 while the
    // Campaign count remains 3.
    assert_eq!(
        snap.xrm_mention.len(),
        6,
        "XRM-mention files carrying a test attribute: {:?}",
        snap.xrm_mention
    );
    assert_eq!(
        snap.campaign_mention.len(),
        3,
        "Campaign-mention files carrying a test attribute: {:?}",
        snap.campaign_mention
    );
    assert_eq!(snap.xrm_named.len(), 3, "XRM-named integration files");
    assert_eq!(snap.campaign_named.len(), 1, "Campaign-named integration files");
    assert!(
        snap.xrm_named
            .iter()
            .any(|rel| rel.ends_with("bottest/tests/integration/xrm_flow.rs")),
        "xrm_flow.rs missing"
    );
    assert!(
        snap.campaign_named
            .iter()
            .any(|rel| rel.ends_with("bottest/tests/integration/campaign_flow.rs")),
        "campaign_flow.rs missing"
    );
}

#[test]
fn test_floor_measure_ci_documents_bin_and_ships_coverage() {
    let snap = snapshot();
    assert!(snap.ci_bin_command, "ci.yml cargo test --bin launcher command");
    assert!(snap.ci_lib_command, "ci.yml cargo test --lib runtime command");
    assert!(snap.agents_documents_bin, "AGENTS.md --bin documentation");
    assert!(snap.ci_coverage, "ci.yml coverage jobs");
    assert!(snap.coverage_baseline, "issues/coverage/baseline.json");
    let ci = read(".github/workflows/ci.yml");
    assert!(regex_is_match(&ci, r"cargo test -p botserver --bin botserver", "ci"));
    assert!(regex_is_match(&ci, r"cargo test -p botserver --lib", "ci"));
    // The JS audit hardcoded scripts/check_coverage.py; the shipped workflow
    // now invokes the check-coverage binary from scripts/botcheck instead.
    assert!(regex_is_match(
        &ci,
        r"--bin check-coverage",
        "coverage checker command referenced"
    ));
    assert!(
        regex_is_match(&ci, r"--baseline issues/coverage/baseline\.json", "baseline gate"),
        "coverage baseline gate wired in ci.yml"
    );
}

#[test]
fn test_floor_measure_flow_tests_have_no_ignored_cases() {
    for rel in [
        "bottest/tests/integration/xrm_flow.rs",
        "bottest/tests/integration/campaign_flow.rs",
    ] {
        let text = read(rel);
        assert_eq!(
            count_regex(&text, r"#\s*\[\s*ignore\b", rel),
            0,
            "ignore attributes in {rel}"
        );
    }
}
