use super::{base_fixture, candidate, row, TempRoot};
use crate::offline::{parse_execution, sources, validate};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

#[test]
fn manifest_parser_handles_shards_comments_and_rejects_malformed_rows() {
    let fixture = TempRoot::new("parser");
    let a = candidate("issue_1_a_offline.js");
    fixture.write(
        "scripts/botcheck/offline-inventory/00.tsv",
        "\r\n  # comment\r\npath\tclassification\towner\texecution\tparent\tdisposition\r\n",
    );
    fixture.write(
        "scripts/botcheck/offline-inventory/01.tsv",
        &format!(
            "{}\n",
            row(&a, "pending-review", "suite-docs", "none", "-", "pending-review")
        ),
    );
    let entries = sources::load_manifest(fixture.root()).expect("valid sharded manifest");
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].path, a);
    fixture.write(
        "scripts/botcheck/offline-inventory/00.tsv",
        "path\tclassification\n",
    );
    let error = sources::load_manifest(fixture.root()).expect_err("malformed header must fail");
    assert!(error.contains("expected 6 tab-separated columns"));
    fixture.write(
        "scripts/botcheck/offline-inventory/01.tsv",
        "\tpending-review\tsuite-docs\tnone\t-\tpending-review\n",
    );
    fixture.write(
        "scripts/botcheck/offline-inventory/00.tsv",
        "path\tclassification\towner\texecution\tparent\tdisposition\n",
    );
    let error = sources::load_manifest(fixture.root()).expect_err("empty path must fail");
    assert!(error.contains("empty manifest path"));
}

#[test]
fn paths_and_runner_tokens_are_normalized_strictly() {
    assert_eq!(
        sources::normalize_path("./botui//ui/./suite/../suite/tests/x\\y.js"),
        "botui/ui/suite/tests/x/y.js"
    );
    assert_eq!(sources::normalize_path("../outside.js"), "../outside.js");
    assert_eq!(sources::normalize_path("a/../../b"), "../b");
    assert_eq!(sources::normalize_path("/botui/x/../y"), "/botui/y");
    let combined = parse_execution("npm, ci, botcheck:mail.narrow").expect("mixed tokens");
    assert!(combined.npm && combined.ci && !combined.none);
    assert_eq!(combined.botcheck.as_deref(), Some("mail.narrow"));
    let none = parse_execution("none").expect("none token");
    assert!(none.none && !none.any());
    for invalid in [
        "",
        "npm,npm",
        "ci,ci",
        "none,none",
        "none,npm",
        "npm,none",
        "botcheck:",
        "botcheck:a,botcheck:b",
        "botcheck:a b",
        "npm,,ci",
        ",npm",
        "npm,",
        "nope",
    ] {
        assert!(
            parse_execution(invalid).is_err(),
            "{invalid:?} must be rejected"
        );
    }
}

#[test]
fn package_parser_ignores_flags_and_accepts_botui_prefixes() {
    let fixture = TempRoot::new("package");
    fixture.write(
        "botui/package.json",
        r#"{"scripts":{"test":"node -e \"noop\" && node --test && node ./botui/ui/suite/tests/issue_1_a_offline.js && node ui/suite/tests/issue_2_b_offline.js"}}"#,
    );
    let entries = sources::package_entries(fixture.root()).expect("package entries");
    assert_eq!(
        entries,
        vec![
            candidate("issue_1_a_offline.js"),
            candidate("issue_2_b_offline.js")
        ]
    );
}

#[test]
fn duplicate_catalog_paths_and_ids_are_rejected() {
    let fixture = TempRoot::new("catalog-dup");
    fixture.write(
        "scripts/botcheck/src/catalog.rs",
        "suite!(\"a\", \"issue_1_a_offline.js\", 1, \"e\", \"x/\");\nsuite!(\"b\", \"issue_1_a_offline.js\", 1, \"e\", \"x/\");\n",
    );
    let error = sources::catalog_cases(fixture.root()).expect_err("duplicate path");
    assert!(error.contains("duplicate botcheck catalog case path"));
    fixture.write(
        "scripts/botcheck/src/catalog.rs",
        "suite!(\"a\", \"issue_1_a_offline.js\", 1, \"e\", \"x/\");\nsuite!(\"a\", \"issue_2_b_offline.js\", 1, \"e\", \"x/\");\n",
    );
    let error = sources::catalog_cases(fixture.root()).expect_err("duplicate id");
    assert!(error.contains("duplicate botcheck catalog case id"));
}

#[test]
fn manifest_shards_merge_and_duplicates_across_shards_fail() {
    let fixture = TempRoot::new("shards");
    let a = candidate("issue_1_a_offline.js");
    let b = candidate("issue_2_b_offline.js");
    fixture.write(&a, "// fixture\n");
    fixture.write(&b, "// fixture\n");
    fixture.write(
        "scripts/botcheck/offline-inventory/00.tsv",
        &format!(
            "path\tclassification\towner\texecution\tparent\tdisposition\n{}\n",
            row(&a, "pending-review", "suite-docs", "none", "-", "pending-review")
        ),
    );
    fixture.write(
        "scripts/botcheck/offline-inventory/01.tsv",
        &format!(
            "path\tclassification\towner\texecution\tparent\tdisposition\n{}\n",
            row(&b, "pending-review", "suite-docs", "none", "-", "pending-review")
        ),
    );
    let report = validate(fixture.root(), &[a.clone(), b.clone()]).expect("valid shards");
    assert_eq!(report.reviewed, 2);
    assert_eq!(report.pending_review, 2);
    fixture.write(
        "scripts/botcheck/offline-inventory/01.tsv",
        &format!(
            "path\tclassification\towner\texecution\tparent\tdisposition\n{}\n",
            row(&a, "pending-review", "suite-docs", "none", "-", "pending-review")
        ),
    );
    let error =
        validate(fixture.root(), &[a.clone(), b.clone()]).expect_err("cross-shard duplicate");
    assert!(error.contains(&format!("duplicate offline inventory path: {a}")));
}

#[test]
fn cyclic_parent_reference_is_reported_once_with_canonical_rotation() {
    let fixture = TempRoot::new("cycle-once");
    let a = candidate("issue_1_a_offline.js");
    let b = candidate("issue_2_b_offline.js");
    let c = candidate("issue_3_c_offline.js");
    for path in [&a, &b, &c] {
        fixture.write(path, "// fixture\n");
    }
    fixture.write(
        "scripts/botcheck/offline-inventory/00.tsv",
        &([
            "path\tclassification\towner\texecution\tparent\tdisposition".to_owned(),
            row(
                &a,
                "transitive-with-parent",
                "suite-docs",
                "none",
                &b,
                "pending-review",
            ),
            row(
                &b,
                "transitive-with-parent",
                "suite-docs",
                "none",
                &c,
                "pending-review",
            ),
            row(
                &c,
                "transitive-with-parent",
                "suite-docs",
                "none",
                &a,
                "pending-review",
            ),
        ]
        .join("\n")
            + "\n"),
    );
    let error = validate(fixture.root(), &[a.clone(), b.clone(), c.clone()])
        .expect_err("cycle must fail");
    assert_eq!(error.matches("cyclic parent reference").count(), 1);
    assert!(error.contains(&format!(
        "cyclic parent reference: {a} -> {b} -> {c} -> {a}"
    )));
}

#[test]
fn scheduled_by_parent_requires_parent_and_has_no_direct_runner() {
    let fixture = TempRoot::new("by-parent");
    let a = candidate("issue_1_a_offline.js");
    let b = candidate("issue_2_b_offline.js");
    fixture.write(&a, "// fixture\n");
    fixture.write(&b, "// fixture\n");
    fixture.write(
        "botui/package.json",
        r#"{"scripts":{"test":"node ui/suite/tests/issue_1_a_offline.js"}}"#,
    );
    let header = "path\tclassification\towner\texecution\tparent\tdisposition";
    fixture.write(
        "scripts/botcheck/offline-inventory/00.tsv",
        &format!(
            "{header}\n{}\n{}\n",
            row(
                &a,
                "standalone-offline",
                "suite-docs",
                "npm",
                "-",
                "scheduled"
            ),
            row(
                &b,
                "transitive-with-parent",
                "suite-docs",
                "none",
                &a,
                "scheduled-by-parent"
            )
        ),
    );
    let report = validate(fixture.root(), &[a.clone(), b.clone()]).expect("by-parent valid");
    assert_eq!(report.scheduled, 2);
    assert_eq!(report.pending_review, 0);
    assert_eq!(report.npm_selected, 1);
    fixture.write(
        "scripts/botcheck/offline-inventory/00.tsv",
        &format!(
            "{header}\n{}\n{}\n",
            row(
                &a,
                "standalone-offline",
                "suite-docs",
                "npm",
                "-",
                "scheduled"
            ),
            row(
                &b,
                "transitive-with-parent",
                "suite-docs",
                "none",
                "-",
                "scheduled-by-parent"
            )
        ),
    );
    let error =
        validate(fixture.root(), &[a, b]).expect_err("by-parent without parent must fail");
    assert!(error.contains("scheduled-by-parent offline entry requires a parent"));
}

#[test]
fn pending_review_counts_pending_disposition_and_classification() {
    let (fixture, mut paths) = base_fixture("pending-disposition");
    let f = candidate("issue_6_f_offline.js");
    fixture.write(&f, "// fixture\n");
    paths.push(f.clone());
    let mut manifest =
        fs::read_to_string(fixture.root().join("scripts/botcheck/offline-inventory/00.tsv"))
            .expect("manifest");
    manifest.push_str(&row(
        &f,
        "standalone-offline",
        "suite-docs",
        "none",
        "-",
        "pending-review",
    ));
    manifest.push('\n');
    fixture.write("scripts/botcheck/offline-inventory/00.tsv", &manifest);
    let report = validate(fixture.root(), &paths).expect("pending disposition counts");
    assert_eq!(report.reviewed, 6);
    assert_eq!(report.scheduled, 4);
    assert_eq!(report.pending_review, 2);
    assert_eq!(report.by_classification.get("standalone-offline"), Some(&5));
}

#[test]
fn named_retired_cases_map_to_ci_rust_ports() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let replacements = sources::replacement_entries(&root).expect("replacement manifest");
    let by_path: BTreeMap<_, _> = replacements
        .iter()
        .map(|item| (item.former_path.as_str(), item))
        .collect();
    for (former, file, test) in [
        (
            "botui/ui/suite/tests/issue_3723_offline_draft_retention_offline.js",
            "scripts/botcheck/tests/regressions/business/batch_41/original_editor_recovers_draft_and_metadata_after.rs",
            "original_editor_recovers_draft_and_metadata_after_restart",
        ),
        (
            "botui/ui/suite/tests/issue_3866_docs_startup_recovery_offline.js",
            "scripts/botcheck/tests/regressions/apps-ui/batch_83/docs_startup_recovery_keeps_article_and_guides_user.rs",
            "edge_3866_docs_startup_recovery_keeps_article_and_guides_user",
        ),
        (
            "botui/ui/suite/tests/issue_4137_office_save_receipt_scope_offline.js",
            "scripts/botcheck/tests/regressions/apps-ui/batch_80/batch_common.rs",
            "office_save_receipt_scope_4137",
        ),
    ] {
        let item = by_path
            .get(former)
            .unwrap_or_else(|| panic!("missing retired replacement for {former}"));
        assert_eq!(item.replacement_file, file);
        assert_eq!(item.replacement_test, test);
    }
    let empty = BTreeMap::new();
    let errors = sources::validate_replacement_entries(&root, &empty, &replacements);
    assert!(errors.is_empty(), "{}", errors.join("\n"));
}

#[test]
fn replacement_manifest_fails_closed_on_stale_or_missing_ports() {
    let fixture = TempRoot::new("replacement");
    let retired = candidate("issue_42_retired_offline.js");
    fixture.write(&retired, "// retired fixture\n");
    fixture.write("botui/package.json", r#"{"scripts":{}}"#);
    fixture.write(
        ".github/workflows/ci.yml",
        "steps:\n  - run: cargo test --test apps-ui --test office --test business --test vibe\n",
    );
    let port = "scripts/botcheck/tests/regressions/apps-ui/batch_42/folder_root.rs";
    fixture.write(port, "#[test]\nfn retired_case_42() {}\n");
    let header = "former_path\treplacement_file\treplacement_test\towner\tdisposition";
    let manifest = format!(
        "{header}\n{retired}\t{port}\tretired_case_42\tsuite-vibe\tmigrated-rust-port\n"
    );
    fixture.write("scripts/botcheck/offline-replacements.tsv", &manifest);
    let inventory_header = "path\tclassification\towner\texecution\tparent\tdisposition";
    fixture.write(
        "scripts/botcheck/offline-inventory/00.tsv",
        &format!(
            "{inventory_header}\n{}\n",
            row(
                &retired,
                "retired-with-replacement",
                "suite-vibe",
                "none",
                "-",
                "replaced-by-rust-port"
            )
        ),
    );
    let report = validate(fixture.root(), std::slice::from_ref(&retired)).expect("replacement valid");
    assert_eq!(report.retired_replacements, 1);
    assert_eq!(report.retired_replacement_paths, vec![retired.clone()]);
    assert_eq!(report.scheduled, 0);
    assert_eq!(report.pending_review, 0);

    fixture.write(port, "#[test]\nfn renamed_case() {}\n");
    let error = validate(fixture.root(), std::slice::from_ref(&retired))
        .expect_err("missing replacement test must fail");
    assert!(error.contains("missing replacement test retired_case_42"));

    fixture.write(port, "#[test]\nfn retired_case_42() {}\n");
    fixture.write(
        "scripts/botcheck/offline-replacements.tsv",
        &format!("{header}\n{retired}\t{port}\tretired_case_42\tsuite-vibe\tmigrated-rust-port\n{retired}\t{port}\tretired_case_42\tsuite-vibe\tmigrated-rust-port\n"),
    );
    let error = validate(fixture.root(), std::slice::from_ref(&retired))
        .expect_err("duplicate replacement must fail");
    assert!(error.contains(&format!("duplicate retired replacement path: {retired}")));

    fixture.write("scripts/botcheck/offline-replacements.tsv", &manifest);
    fixture.write(
        "scripts/botcheck/offline-inventory/00.tsv",
        &format!(
            "{inventory_header}\n{}\n",
            row(&retired, "standalone-offline", "suite-vibe", "none", "-", "pending-review")
        ),
    );
    let error = validate(fixture.root(), std::slice::from_ref(&retired))
        .expect_err("active classification must not keep a retired replacement");
    assert!(error.contains("not retired-with-replacement"));

    fixture.write(
        "scripts/botcheck/offline-inventory/00.tsv",
        &format!(
            "{inventory_header}\n{}\n",
            row(
                &retired,
                "retired-with-replacement",
                "suite-vibe",
                "none",
                "-",
                "replaced-by-rust-port"
            )
        ),
    );
    fixture.write("scripts/botcheck/offline-replacements.tsv", header);
    let error = validate(fixture.root(), std::slice::from_ref(&retired))
        .expect_err("retired entry without replacement must fail");
    assert!(error.contains("has no reviewed replacement"));

    fixture.write("scripts/botcheck/offline-replacements.tsv", &manifest);
    fixture.write(port, "#[test]\nfn retired_case_42() {}\n");
    fixture.write(".github/workflows/ci.yml", "steps:\n  - run: node botui/x.js\n");
    let error = validate(fixture.root(), &[retired])
        .expect_err("CI without feature test targets must fail");
    assert!(error.contains("does not run the feature test targets"));
}
