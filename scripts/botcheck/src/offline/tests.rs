use super::{is_candidate, validate};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

mod extra;

struct TempRoot(PathBuf);

impl TempRoot {
    fn new(tag: &str) -> Self {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "botcheck-offline-{tag}-{}-{now}",
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("temp root");
        Self(path)
    }

    fn root(&self) -> &Path {
        &self.0
    }

    fn write(&self, relative: &str, body: &str) {
        let path = self.0.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("parent directory");
        }
        fs::write(path, body).expect("fixture file");
    }
}

impl Drop for TempRoot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn candidate(name: &str) -> String {
    format!("botui/ui/suite/tests/{name}")
}

fn row(
    path: &str,
    classification: &str,
    owner: &str,
    execution: &str,
    parent: &str,
    disposition: &str,
) -> String {
    format!("{path}\t{classification}\t{owner}\t{execution}\t{parent}\t{disposition}")
}

fn base_fixture(tag: &str) -> (TempRoot, Vec<String>) {
    let fixture = TempRoot::new(tag);
    let a = candidate("issue_1_a_offline.js");
    let b = candidate("issue_2_b_offline.js");
    let c = candidate("issue_3_c_offline.js");
    let d = candidate("issue_4_d_offline.js");
    let e = candidate("issue_5_e_offline.js");
    for path in [&a, &b, &c, &d, &e] {
        fixture.write(path, "\"use strict\"; // fixture\n");
    }
    fixture.write(
        "botui/package.json",
        r#"{"scripts":{"test":"node tests/test_entry_paths.test.js && node ui/suite/tests/issue_1_a_offline.js && node ui/suite/tests/issue_2_b_offline.js","verify":"node tests/test_entry_paths.test.js"}}"#,
    );
    fixture.write("botui/tests/test_entry_paths.test.js", "// present\n");
    fixture.write(
        ".github/workflows/ci.yml",
        "jobs:\n  test:\n    steps:\n      - run: |\n          node botui/ui/suite/tests/issue_1_a_offline.js\n          node botui/ui/suite/tests/issue_3_c_offline.js\n",
    );
    fixture.write(
        "scripts/botcheck/src/catalog.rs",
        "pub static CASES: &[Case] = &[suite!(\n    \"d.case\",\n    \"issue_4_d_offline.js\",\n    4,\n    \"shared-ui\",\n    \"docs/\"\n)];\n",
    );
    fixture.write("scripts/botcheck/pending.txt", &format!("{e}\n"));
    fixture.write(
        "scripts/botcheck/offline-inventory/00.tsv",
        &([
            "path\tclassification\towner\texecution\tparent\tdisposition".to_owned(),
            row(&a, "standalone-offline", "suite-docs", "npm,ci", "-", "scheduled"),
            row(&b, "standalone-offline", "suite-docs", "npm", "-", "scheduled"),
            row(&c, "standalone-offline", "suite-docs", "ci", "-", "scheduled"),
            row(&d, "standalone-offline", "suite-docs", "botcheck:d.case", "-", "scheduled"),
            row(&e, "pending-review", "suite-docs", "none", "-", "pending-review"),
        ]
        .join("\n")
            + "\n"),
    );
    (fixture, vec![a, b, c, d, e])
}

#[test]
fn candidate_pattern_is_direct_child_issue_offline_js() {
    assert!(is_candidate(
        "botui/ui/suite/tests/issue_3723_offline_draft_retention_offline.js"
    ));
    assert!(!is_candidate(
        "botui/ui/suite/tests/sub/issue_3723_offline.js"
    ));
    assert!(!is_candidate(
        "botui/ui/suite/tests/issue_3723_live.js"
    ));
    assert!(!is_candidate("botui/tests/issue_3723_offline.js"));
}

#[test]
fn report_counts_are_derived_and_explain_every_selection_difference() {
    let (fixture, paths) = base_fixture("counts");
    let report = validate(fixture.root(), &paths).expect("valid inventory");
    assert_eq!(report.candidates, 5);
    assert_eq!(report.reviewed, 5);
    assert_eq!(report.scheduled, 4);
    assert_eq!(report.pending_review, 1);
    assert_eq!(report.npm_selected, 2);
    assert_eq!(report.ci_selected, 2);
    assert_eq!(report.botcheck_selected, 1);
    assert_eq!(report.both_npm_ci, 1);
    assert_eq!(report.npm_only, 1);
    assert_eq!(report.ci_only, 1);
    assert_eq!(report.neither_npm_ci, 2);
    assert_eq!(report.npm_only_paths, vec![candidate("issue_2_b_offline.js")]);
    assert_eq!(report.ci_only_paths, vec![candidate("issue_3_c_offline.js")]);
    assert_eq!(
        report.neither_paths,
        vec![
            candidate("issue_4_d_offline.js"),
            candidate("issue_5_e_offline.js")
        ]
    );
    assert_eq!(
        report.by_classification.get("standalone-offline"),
        Some(&4)
    );
    assert_eq!(report.by_classification.get("pending-review"), Some(&1));
}

#[test]
fn new_unclassified_case_is_reported_without_executing_it() {
    let (fixture, mut paths) = base_fixture("unclassified");
    let marker = fixture.root().join("marker.txt");
    let extra = candidate("issue_9_unclassified_offline.js");
    fixture.write(
        &extra,
        &format!(
            "require('fs').writeFileSync({:?}, 'ran');\n",
            marker.to_string_lossy()
        ),
    );
    paths.push(extra.clone());
    let error = validate(fixture.root(), &paths).expect_err("orphan must fail");
    assert!(error.contains(&format!(
        "unclassified offline regression candidate: {extra}"
    )));
    assert!(!marker.exists(), "validation must not execute test code");
}

#[test]
fn stale_entries_and_duplicate_rows_are_reported() {
    let (fixture, paths) = base_fixture("stale");
    let mut manifest =
        fs::read_to_string(fixture.root().join("scripts/botcheck/offline-inventory/00.tsv"))
            .expect("manifest");
    let first = row(
        &candidate("issue_1_a_offline.js"),
        "standalone-offline",
        "suite-docs",
        "npm,ci",
        "-",
        "scheduled",
    );
    manifest.push_str(&first);
    manifest.push('\n');
    manifest.push_str(&row(
        "botui/ui/suite/tests/issue_404_missing_offline.js",
        "standalone-offline",
        "suite-docs",
        "none",
        "-",
        "scheduled",
    ));
    manifest.push('\n');
    fixture.write("scripts/botcheck/offline-inventory/00.tsv", &manifest);
    let error = validate(fixture.root(), &paths).expect_err("stale/duplicate must fail");
    assert!(error.contains(&format!(
        "duplicate offline inventory path: {}",
        candidate("issue_1_a_offline.js")
    )));
    assert!(error.contains("stale offline inventory entry"));
    assert!(error.contains("botui/ui/suite/tests/issue_404_missing_offline.js"));
}

#[test]
fn missing_parent_and_cyclic_parent_reference_are_reported() {
    let (fixture, mut paths) = base_fixture("parents");
    let f = candidate("issue_6_f_offline.js");
    let g = candidate("issue_7_g_offline.js");
    fixture.write(&f, "// fixture\n");
    fixture.write(&g, "// fixture\n");
    paths.push(f.clone());
    paths.push(g.clone());
    fixture.write(
        "scripts/botcheck/offline-inventory/01.tsv",
        &([
            row(
                &f,
                "transitive-with-parent",
                "suite-docs",
                "none",
                &candidate("issue_2_b_offline.js"),
                "pending-review",
            ),
            row(
                &g,
                "transitive-with-parent",
                "suite-docs",
                "none",
                "botui/ui/suite/tests/issue_missing_parent_offline.js",
                "pending-review",
            ),
        ]
        .join("\n")
            + "\n"),
    );
    let manifest =
        fs::read_to_string(fixture.root().join("scripts/botcheck/offline-inventory/00.tsv"))
            .expect("manifest");
    let manifest = manifest.replace(
        &row(&candidate("issue_2_b_offline.js"), "standalone-offline", "suite-docs", "npm", "-", "scheduled"),
        &row(&candidate("issue_2_b_offline.js"), "standalone-offline", "suite-docs", "npm", &f, "scheduled"),
    );
    fixture.write("scripts/botcheck/offline-inventory/00.tsv", &manifest);
    let error = validate(fixture.root(), &paths).expect_err("parents must be checked");
    assert!(error.contains("missing parent botui/ui/suite/tests/issue_missing_parent_offline.js"));
    assert!(error.contains("cyclic parent reference"));
}
