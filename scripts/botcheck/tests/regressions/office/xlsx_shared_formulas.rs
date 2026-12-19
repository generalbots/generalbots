//! Offline Rust contracts for #4253: shared-formula masters and followers are
//! reconciled per worksheet before single-cell patching, affected survivors are
//! materialized as concrete translated formulas, untouched groups stay intact,
//! and array/data-table structures remain separate.

use std::fs;
use std::path::{Path, PathBuf};

#[path = "../../../../../botserver/crates/botsheet/src/storage/xlsx_formula.rs"]
mod xlsx_formula;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("repository root")
}

fn read(path: &str) -> String {
    fs::read_to_string(root().join(path))
        .unwrap_or_else(|error| panic!("cannot read {path}: {error}"))
}

#[test]
fn shared_groups_resolve_before_patching_and_keep_the_sheet_scope() {
    let patch = read("botserver/crates/botsheet/src/storage/xlsx_cell_patch.rs");
    let shared = read("botserver/crates/botsheet/src/storage/xlsx_cell_shared.rs");

    for contract in [
        "let scan = scan_sheet(&text)?;",
        "let rewrites = shared_rewrites(&scan, worksheet, &text);",
        "let derived = shared_derived_formulas(&scan);",
        "let mut applied_rewrites: HashSet<String> = HashSet::new();",
        "if applied_rewrites.contains(&cell.reference) {",
        "formulas_equivalent(formula, body)",
        "if let Some(rewrite) = rewrites.get(&reference) {",
    ] {
        assert!(
            patch.contains(contract),
            "patch_cells must resolve and apply sheet-scoped shared groups first: missing `{contract}`"
        );
    }
    assert!(
        !patch.contains("formula.trim() == body.trim()"),
        "untouched shared followers must not be re-emitted because of renderer spacing"
    );
    assert!(
        patch.contains("formula_cache_matches(source_raw, cache.as_ref())"),
        "untouched groups must keep their cached-value refresh path"
    );

    for contract in [
        "pub(crate) fn shared_derived_formulas(scan: &ScannedSheet)",
        "pub(crate) fn shared_rewrites(",
        "fn collect_groups(",
        "kind.eq_ignore_ascii_case(\"shared\")",
        "translate_formula(",
        "formulas_equivalent(body, &old_formula)",
        "SharedRewrite::Normal",
        "changed: false",
        "changed: true",
        "forced.contains(si)",
        "range.contains(row, col)",
        "source_xml",
    ] {
        assert!(
            shared.contains(contract),
            "shared-formula reconciliation contract missing `{contract}`"
        );
    }
    assert!(
        !shared.contains(".unwrap()") && !shared.contains(".expect("),
        "shared-formula reconciliation must not panic in production"
    );
}

#[test]
fn split_groups_materialize_every_scanned_survivor_without_orphaned_si() {
    let patch = read("botserver/crates/botsheet/src/storage/xlsx_cell_patch.rs");
    let build = read("botserver/crates/botsheet/src/storage/xlsx_cell_build.rs");
    let cache = read("botserver/crates/botsheet/src/storage/xlsx_cell_cache.rs");

    assert!(
        patch.contains("let source_raw = &text[cell.start..cell.end];")
            && patch.contains("edits.push((cell.start, cell.end, replacement));"),
        "scanned followers omitted from the model must still be materialized"
    );
    assert!(
        patch.contains("let SharedRewrite::Formula {"),
        "materialization carries the translated formula body and cache"
    );
    assert!(
        build.contains("pub(super) fn build_formula_cell(")
            && build.contains("let mut body = format!(\"<{f}>{}</{f}>\", xml_escape(formula));"),
        "survivors must be emitted as concrete `<f>` formulas, never shared `si` shells"
    );
    assert!(
        !build.contains("let mut body = format!(\"<{f} t=\\\"shared\\\"")
            && !build.contains("si=\"{si}\""),
        "materialized survivors must not retain shared `si` attributes"
    );
    assert!(
        cache.contains("pub(crate) fn formula_cache_from_source(raw: &str)"),
        "a survivor with no model row preserves its source cache when materialized"
    );
}

#[test]
fn shared_translation_handles_ranges_anchors_names_sheets_and_ref_errors() {
    let translate = read("botserver/crates/botsheet/src/storage/xlsx_formula_translate.rs");
    let refs = read("botserver/crates/botsheet/src/storage/xlsx_formula_refs.rs");
    let combined = format!("{translate}\n{refs}");

    for contract in [
        "pub(crate) fn formulas_equivalent(left: &str, right: &str)",
        "pub(crate) fn translate_formula(text: &str, drow: i64, dcol: i64)",
        "fn unquoted_sheet_end(",
        "fn translate_whole_columns(",
        "fn translate_whole_rows(",
        "fn translate_cell_ref(",
        "fn translate_cell_range(",
        "\"#REF!\"",
        "is_boundary(chars, start)",
        "next_is_identifier(chars, index)",
        "if cell.abs_col {\n        cell.col\n    } else {\n        cell.col + dcol\n    }",
        "if cell.abs_row {\n        cell.row\n    } else {\n        cell.row + drow\n    }",
    ] {
        assert!(
            combined.contains(contract),
            "shared translation contract missing `{contract}`"
        );
    }
    assert!(
        translate.contains("if ch == '['")
            && translate.contains("if ch == '\"'")
            && translate.contains("if ch == '\\''"),
        "structured refs, strings and quoted sheet names must be copied verbatim"
    );
    assert!(
        !combined.contains(".unwrap()") && !combined.contains(".expect("),
        "shared translation must not panic in production"
    );
}

#[test]
fn shared_translation_moves_only_relative_coordinates() {
    assert_eq!(
        xlsx_formula::translate_formula("SUM(D2:D4)", 1, 1),
        "SUM(E3:E5)"
    );
    assert_eq!(
        xlsx_formula::translate_formula("SUM($D2:D$4)", 1, 1),
        "SUM($D3:E$4)"
    );
    assert_eq!(
        xlsx_formula::translate_formula("SUM(A:B)+VLOOKUP(G3,$A:$B,2,FALSE)", 0, 1),
        "SUM(B:C)+VLOOKUP(H3,$A:$B,2,FALSE)"
    );
    assert_eq!(
        xlsx_formula::translate_formula("SUM(1:3)+SUM($1:$3)", 2, 0),
        "SUM(3:5)+SUM($1:$3)"
    );
    assert_eq!(
        xlsx_formula::translate_formula("MyNamedRange+B2", 1, 1),
        "MyNamedRange+C3"
    );
    assert_eq!(
        xlsx_formula::translate_formula("Jan1!B2+'Q1'!C3", 1, 1),
        "Jan1!C3+'Q1'!D4"
    );
    assert_eq!(
        xlsx_formula::translate_formula("\"A1\"&B2+Table1[Col A1]", 1, 1),
        "\"A1\"&C3+Table1[Col A1]"
    );
    assert_eq!(
        xlsx_formula::translate_formula("SUM(A1:A2)", -1, 0),
        "SUM(#REF!)"
    );
    assert_eq!(
        xlsx_formula::translate_formula("SUM(A:A)", 0, -1),
        "SUM(#REF!)"
    );
    assert!(xlsx_formula::formulas_equivalent("=SUM( D2 : D4 )", "SUM(D2:D4)"));
    assert!(!xlsx_formula::formulas_equivalent("SUM(D2:D4)", "SUM(D2:D5)"));
}

#[test]
fn array_and_datatable_formulas_are_distinct_from_shared_groups() {
    let shared = read("botserver/crates/botsheet/src/storage/xlsx_cell_shared.rs");
    let build = read("botserver/crates/botsheet/src/storage/xlsx_cell_build.rs");

    assert!(
        shared.contains("kind.eq_ignore_ascii_case(\"shared\")"),
        "only t=\"shared\" formulas enter shared-group reconciliation"
    );
    assert!(
        !shared.contains("\"array\"") && !shared.contains("\"dataTable\""),
        "array/data-table structures must not be swept into shared groups"
    );
    assert!(
        build.contains("[\"shared\", \"array\", \"dataTable\"]"),
        "editing a structural formula keeps the typed degradation warning"
    );
}

#[test]
fn executable_botsheet_round_trip_tests_cover_every_issue_case() {
    let tests = read("botserver/crates/botsheet/src/storage/xlsx_cell_shared_tests.rs");
    let storage = read("botserver/crates/botsheet/src/storage/mod.rs");
    assert!(
        storage.contains("mod xlsx_cell_shared_tests;"),
        "the executable shared-formula round-trip tests must be registered"
    );
    for test in [
        "fn literal_edit_refreshes_followers_and_keeps_shared_groups_intact()",
        "fn replacing_master_splits_group_and_materializes_live_follower()",
        "fn replacing_follower_splits_group_without_editing_independent_master()",
        "fn long_group_sentinel_edit_materializes_every_survivor_and_mixed_refs()",
        "fn array_and_datatable_controls_never_enter_shared_reconciliation()",
    ] {
        assert!(tests.contains(test), "missing executable test `{test}`");
    }
    for contract in [
        "produce_xlsx(&sheet)",
        "xl/worksheets/sheet1.xml",
        "recalculate_workbook",
        "import_spreadsheet_bytes(&produced.bytes",
        "assert!(!xml.contains(r#\"si=\"0\"\"#)",
        "SENTINEL",
        "NamedRate",
        "B$2+$B2+NamedRate",
        "array",
        "dataTable",
        "FormulaStructureLost",
    ] {
        assert!(
            tests.contains(contract),
            "executable round-trip test missing saved-part assertion `{contract}`"
        );
    }
    let manifest = read("botsampledocs/manifest.json");
    assert!(
        manifest.contains("\"id\": \"NEG-XLSX-FOLLOWER-ONLY\"")
            && manifest.contains("xlsx_shared_follower_only"),
        "#4253 must add the invalid follower-only control to #4247"
    );
}
