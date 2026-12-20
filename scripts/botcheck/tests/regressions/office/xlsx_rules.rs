//! Offline Rust contracts for #4262: XLSX validation lists resolve named,
//! scoped, direct, structured and formula sources without collapsing them to
//! literals; formula conditional formatting retains expressions, priorities
//! and stop-if-true; #4247 rejects name/expression-only mutations with
//! unchanged cell values.

#[path = "../../../src/bin/office_support/mod.rs"]
mod support;

use serde_json::Value;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use support::{unique_temp_dir, zip_stored, ZipBuildEntry};

const BIN: &str = env!("CARGO_BIN_EXE_office-fidelity");
const S_NS: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const R_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PKG_REL_NS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const CT_NS: &str = "http://schemas.openxmlformats.org/package/2006/content-types";

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn repo_file(relative: &str) -> String {
    let root = repo_root();
    let path = root.join(relative);
    fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()))
}

fn assert_contains(source: &str, needle: &str, label: &str) {
    assert!(source.contains(needle), "{label}: missing `{needle}`");
}

fn assert_absent(source: &str, needle: &str, label: &str) {
    assert!(!source.contains(needle), "{label}: must not contain `{needle}`");
}

#[test]
fn validation_and_conditional_format_resolution_distinguish_sources() {
    let rules = repo_file("botserver/crates/botsheet/src/storage/xlsx_rules.rs");
    assert_contains(&rules, "pub(crate) fn literal_list_values", "literal list helper");
    assert_contains(&rules, "literal_list_values(formula1)", "list_values only expands quoted literals");
    assert_contains(&rules, "value1: non_empty(formula1)", "validation keeps formula1/value1");
    assert_contains(&rules, "allow_blank: dv.allow_blank()", "validation keeps allowBlank policy");
    assert_contains(&rules, "let allowed_values = list_values(&validation_type, formula1);", "literal allowed values at extraction");
    assert_contains(&rules, "stop_if_true: rule.stop_if_true()", "conditional stop-if-true retained");
    assert_contains(&rules, "priority,", "conditional priority retained");
    assert_contains(&rules, "Some((sr.min(er), sc.min(ec), sr.max(er), sc.max(ec)))", "single-cell sqref ranges supported");
    assert_absent(&rules, "Some(vec![formula1.to_string()])", "formula token is never a singleton literal");

    let context = repo_file("botserver/crates/botsheet/src/storage/xlsx_rules_context.rs");
    assert_contains(&context, "resolve_workbook_rules", "workbook rule resolver");
    assert_contains(&context, "resolve_list_source(", "list source resolution");
    assert_contains(&context, "parse_defined_names", "defined names read from raw workbook");
    assert_contains(&context, "parse_tables", "structured tables read from raw package");
    assert_contains(&context, "condition_from_rule(&rule_type, &operator", "conditional formulas recovered from raw XML");
    assert_contains(&context, "rule.condition = condition.clone()", "expression condition applied to model");
    assert_contains(&context, "config.columns = Some(table.columns.clone())", "table columns exposed for dynamic lists");
    assert_contains(&context, "\"unresolved\"", "unresolvable list status explicit");
    assert_contains(&context, "rule.list_source = source.map(String::from)", "list source kind retained on rule");
    assert_contains(&context, "rule.list_expression = expression", "browser expression retained on rule");
    assert_contains(&context, "browser_list_expression(", "named source target exposed for live browser resolution");
    assert_absent(&context, "xl/queries", "resolver never follows query metadata");
    assert_absent(&context, "Command::new", "resolver never executes external content");

    let tables = repo_file("botserver/crates/botsheet/src/storage/xlsx_rules_tables.rs");
    assert_contains(&tables, "localSheetId", "sheet-scoped defined names");
    assert_contains(&tables, "tableColumn", "table column order");
    assert_contains(&tables, "data_start", "table header row excluded from data values");

    let eval = repo_file("botserver/crates/botsheet/src/storage/xlsx_rules_eval.rs");
    assert_contains(&eval, "local.or(workbook)?", "sheet-local name wins over workbook collision");
    assert_contains(&eval, "Expr::Structured", "structured references are evaluated");
    assert_contains(&eval, "Expr::Range", "direct ranges are evaluated");
    assert_contains(&eval, "Expr::Call", "expression sources are evaluated");
    assert_contains(&eval, "\"IF\" =>", "IF-based list expressions resolve");
    assert_contains(&eval, "eval_structured", "structured table column lookup");
    assert_contains(&eval, "target.name.to_ascii_lowercase()", "recursion visits are keyed by name and scope");
    assert_contains(&eval, "\"sheet:{sheet}\"", "scoped name key includes the sheet");

    let parse = repo_file("botserver/crates/botsheet/src/storage/xlsx_rules_eval_parse.rs");
    assert_contains(&parse, "structured_column", "structured column parser");
    assert_contains(&parse, "parse_coord", "A1 coordinate parser");
    assert_contains(&parse, "read_quoted_sheet", "quoted sheet names supported");
}

#[test]
fn sheet_grid_uses_dynamic_lists_and_formula_conditional_formats() {
    let core = repo_file("botserver/crates/botsheet-core/src/types/core.rs");
    assert_contains(&core, "pub columns: Option<Vec<String>>", "table column metadata");
    assert_contains(&core, "pub stop_if_true: bool", "conditional stop-if-true model field");
    assert_contains(&core, "pub list_expression: Option<String>", "dynamic list expression model field");
    assert_contains(&core, "pub allow_blank: bool", "allow-blank validation policy model field");

    let html = repo_file("botui/ui/suite/sheet/sheet.html");
    let parse_pos = html
        .find("07b_rule_formula_parse.js")
        .expect("parser module script tag");
    let formula_pos = html
        .find("07b_rule_formula.js")
        .expect("formula module script tag");
    let render_pos = html
        .find("07_conditional_render.js")
        .expect("render module script tag");
    assert!(parse_pos < formula_pos && formula_pos < render_pos, "formula modules load before renderer");

    let formula = repo_file("botui/ui/suite/sheet/js/modules-sheet-advanced/07b_rule_formula.js");
    assert_contains(&formula, "resolveValidationList", "dynamic validation list resolver");
    assert_contains(&formula, "rule.list_expression", "named target expression used at click time");
    assert_contains(&formula, "structuredValues", "structured column values in browser");
    assert_contains(&formula, "tableEntry", "cross-sheet structured table lookup");
    assert_contains(&formula, "tableColumns", "header fallback for table columns");
    assert_contains(&formula, "isFormulaCondition", "formula conditional condition detection");
    assert_contains(&formula, "evaluateCondition", "formula conditional evaluation");

    let parse = repo_file("botui/ui/suite/sheet/js/modules-sheet-advanced/07b_rule_formula_parse.js");
    assert_contains(&parse, "SheetRuleFormulaParser", "browser formula parser export");
    assert_contains(&parse, "readStructured", "browser structured reference parser");

    let render = repo_file("botui/ui/suite/sheet/js/modules-sheet-advanced/07_conditional_render.js");
    assert_contains(&render, "function evalRule(rule, cellValue)", "legacy condition evaluator kept");
    assert_contains(&render, "orderedRules", "priorities determine evaluation order");
    assert_contains(&render, "rule.stop_if_true", "stop-if-true respected");
    assert_contains(&render, "mergeStyle", "effective style merge keeps higher priority properties");
    assert_contains(&render, "styleForCell", "grid render style lookup exposed");
    assert_contains(&render, "resolveValidationList(rule, row, col", "edit validation uses dynamic lists");

    let editor = repo_file("botui/ui/suite/sheet/js/modules-sheet-advanced/09_validation_editor.js");
    assert_contains(&editor, "resolveValidationList(rule, r, c", "dropdown resolves dynamic list at click time");
    let grid = repo_file("botui/ui/suite/sheet/js/constants/03_grid_render.js");
    assert_contains(&grid, "SheetConditionalRender.styleForCell", "virtual grid delegates formula rule rendering");
}

fn content_types() -> Vec<u8> {
    format!("<Types xmlns=\"{CT_NS}\"/>").into_bytes()
}

fn rels(entries: &[(&str, &str, &str)]) -> Vec<u8> {
    let mut body = String::new();
    for (id, kind, target) in entries {
        body.push_str(&format!(
            "<Relationship Id=\"{id}\" Type=\"{kind}\" Target=\"{target}\"/>"
        ));
    }
    format!("<Relationships xmlns=\"{PKG_REL_NS}\">{body}</Relationships>").into_bytes()
}

fn fixture_xlsx(defined_target: &str, validation_formula: &str, cf_formula: &str) -> Vec<u8> {
    let office = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument";
    let worksheet = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet";
    let workbook = format!(
        "<workbook xmlns=\"{S_NS}\" xmlns:r=\"{R_NS}\"><sheets><sheet name=\"Sheet1\" sheetId=\"1\" r:id=\"rId1\"/></sheets><definedNames><definedName name=\"states\">{defined_target}</definedName><definedName name=\"states\" localSheetId=\"0\">Sheet1!$B$1:$B$3</definedName><definedName name=\"broken\">#REF!</definedName></definedNames></workbook>"
    );
    let validation = if validation_formula.is_empty() {
        "<dataValidation type=\"list\" sqref=\"B5\"/>".to_string()
    } else {
        format!(
            "<dataValidation type=\"list\" allowBlank=\"1\" sqref=\"B5\"><formula1>{validation_formula}</formula1></dataValidation>"
        )
    };
    let condition = if cf_formula.is_empty() {
        "<cfRule type=\"expression\" dxfId=\"9\" priority=\"2\" stopIfTrue=\"1\"/>".to_string()
    } else {
        format!(
            "<cfRule type=\"expression\" dxfId=\"9\" priority=\"2\" stopIfTrue=\"1\"><formula>{cf_formula}</formula></cfRule>"
        )
    };
    let sheet = format!(
        "<worksheet xmlns=\"{S_NS}\"><sheetData><row r=\"1\"><c r=\"A1\"><v>1</v></c><c r=\"B1\" t=\"inlineStr\"><is><t>one</t></is></c></row><row r=\"2\"><c r=\"A2\"><v>2</v></c><c r=\"B2\" t=\"inlineStr\"><is><t>two</t></is></c></row><row r=\"3\"><c r=\"A3\"><v>3</v></c><c r=\"B3\" t=\"inlineStr\"><is><t>three</t></is></c></row><row r=\"9\"><c r=\"C9\"><v>10</v></c><c r=\"E9\"><v>1</v></c></row></sheetData><dataValidations count=\"3\">{validation}<dataValidation type=\"list\" sqref=\"C5\"><formula1>\"Yes,No\"</formula1></dataValidation><dataValidation type=\"list\" sqref=\"D5\"><formula1>broken</formula1></dataValidation></dataValidations><conditionalFormatting sqref=\"H9 C9:C46 E9:E46 L8:L10\">{condition}</conditionalFormatting></worksheet>"
    );
    let entries = vec![
        ZipBuildEntry { name: "[Content_Types].xml".to_string(), data: content_types() },
        ZipBuildEntry { name: "_rels/.rels".to_string(), data: rels(&[("rId1", office, "xl/workbook.xml")]) },
        ZipBuildEntry { name: "xl/workbook.xml".to_string(), data: workbook.into_bytes() },
        ZipBuildEntry { name: "xl/_rels/workbook.xml.rels".to_string(), data: rels(&[("rId1", worksheet, "worksheets/sheet1.xml")]) },
        ZipBuildEntry { name: "xl/worksheets/sheet1.xml".to_string(), data: sheet.into_bytes() },
    ];
    zip_stored(&entries, 0o644u32 << 16)
}

fn write_file(path: &Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap_or_else(|error| panic!("mkdir {}: {error}", parent.display()));
    }
    fs::write(path, bytes).unwrap_or_else(|error| panic!("write {}: {error}", path.display()));
}

fn run_compare(original: &Path, roundtrip: &Path, report_path: &Path) -> std::process::Output {
    Command::new(BIN)
        .args([
            "--original",
            original.to_str().unwrap_or_default(),
            "--roundtrip",
            roundtrip.to_str().unwrap_or_default(),
            "--threshold",
            "1",
            "--json",
            report_path.to_str().unwrap_or_default(),
        ])
        .output()
        .unwrap_or_else(|error| panic!("cannot run {BIN}: {error}"))
}

#[test]
fn fidelity_comparator_rejects_name_and_expression_only_mutations() {
    let tmp = unique_temp_dir(Path::new("/tmp/opencode"), "issue-4262-compare-")
        .expect("temp dir");
    let original = tmp.join("original");
    let roundtrip = tmp.join("roundtrip");
    let formula = "AND($E9&lt;&gt;\"\",$H4=\"DEC\")";
    let base = fixture_xlsx("Sheet1!$A$1:$A$3", "states", formula);
    write_file(&original.join("same.xlsx"), &base);
    write_file(&roundtrip.join("same.xlsx"), &base);

    let renamed = fixture_xlsx("Sheet1!$B$1:$B$3", "states", formula);
    write_file(&original.join("name-target.xlsx"), &base);
    write_file(&roundtrip.join("name-target.xlsx"), &renamed);

    let stripped_validation = fixture_xlsx("Sheet1!$A$1:$A$3", "", formula);
    write_file(&original.join("validation-formula.xlsx"), &base);
    write_file(&roundtrip.join("validation-formula.xlsx"), &stripped_validation);

    let stripped_cf = fixture_xlsx("Sheet1!$A$1:$A$3", "states", "");
    write_file(&original.join("conditional-formula.xlsx"), &base);
    write_file(&roundtrip.join("conditional-formula.xlsx"), &stripped_cf);

    let report_path = tmp.join("report.json");
    let output = run_compare(&original, &roundtrip, &report_path);
    assert!(
        !output.status.success(),
        "name/expression mutations unexpectedly passed: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let text = fs::read_to_string(&report_path).expect("report json");
    let report: Value = serde_json::from_str(&text).expect("valid report json");
    assert_eq!(report["summary"]["semantic_failures"].as_u64(), Some(3));
    let files = report["files"].as_array().expect("files array");
    for (path, expected_part) in [
        ("name-target.xlsx", "xl/workbook.xml"),
        ("validation-formula.xlsx", "xl/worksheets/sheet1.xml"),
        ("conditional-formula.xlsx", "xl/worksheets/sheet1.xml"),
    ] {
        let file = files
            .iter()
            .find(|file| file["path"] == path)
            .unwrap_or_else(|| panic!("missing report entry for {path}"));
        assert_eq!(file["semantic_ok"], Value::Bool(false), "{file}");
        let deltas = file["deltas"].as_array().expect("deltas");
        assert!(
            deltas.iter().any(|delta| {
                delta["category"] == "xml_part"
                    && delta["path"].as_str().unwrap_or("") == expected_part
            }) || deltas.iter().any(|delta| delta["path"].as_str().unwrap_or("") == expected_part),
            "expected {expected_part} delta for {path}: {deltas:?}"
        );
    }
    let unchanged = files
        .iter()
        .find(|file| file["path"] == "same.xlsx")
        .expect("same file report");
    assert_eq!(unchanged["semantic_ok"], Value::Bool(true), "{unchanged}");
}
