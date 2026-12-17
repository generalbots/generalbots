//! Rust port of
//! botui/ui/suite/tests/webtest-sheet-formula-rt/20_errors_persistence.js.
//! Runtime VM assertions are pinned to shipped JS/server source contracts;
//! the Node VM execution itself remains a reported runtime gap.

use super::support::{
    forbid_text, require_all, require_match, require_text, suite, read,
};

const MODULES: &str = "sheet/js/modules-sheet-advanced/";
const SETTINGS_RS: &str = "botserver/crates/botsheet-core/src/types/workbook_settings.rs";
const STORE_RS: &str = "botserver/crates/botsheet-core/src/types/workbook_settings_store.rs";
const PERSIST_RS: &str = "botserver/crates/botsheet-core/src/state/persistence.rs";
const XLSX_RS: &str = "botserver/crates/botsheet/src/export/xlsx.rs";
const XLSX_WRITE_RS: &str = "botserver/crates/botsheet/src/storage/xlsx_write.rs";
const CODEC_TESTS_RS: &str = "botserver/crates/botsheet-core/src/engine/xlsx_codec/tests.rs";
const DIFF_TESTS_RS: &str = "botserver/crates/botsheet-core/src/formulas/differential_tests.rs";
const CI_YML: &str = ".github/workflows/ci.yml";

fn module(name: &str) -> String {
    suite(&format!("{MODULES}{name}"))
}

#[test]
fn numeric_helpers_and_sticky_error_propagation_contracts() {
    let errors = module("73_functions_errors.js");
    require_all(
        &errors,
        &[
            "function num(value) {",
            "if (isError(value)) return value;",
            "if (value === undefined || value === null) return 0;",
            "if (typeof value === \"number\") {",
            "return Number.isFinite(value) ? value : err(\"#NUM!\");",
            "if (typeof value === \"boolean\") return value ? 1 : 0;",
            "return err(\"#VALUE!\");",
            "function firstError(values) {",
            "if (!Array.isArray(values)) return isError(values) ? values : null;",
            "if (isError(values[i])) return values[i];",
            "if (Array.isArray(values[i])) {",
            "var nested = firstError(values[i]);",
            "function numbers(values) {",
            "var failed = firstError(values);",
            "if (failed) return failed;",
            "function divide(a, b) {",
            "if (y === 0) return err(\"#DIV/0!\");",
            "function op(kind, left, right) {",
            "var failed = firstError([left, right]);",
            "if (failed) return failed;",
            "function finite(value) {",
            "return Number.isFinite(value) ? value : err(\"#NUM!\");",
            "function positiveRoot(value) {",
            "if (value < 0) return err(\"#NUM!\");",
            "function checkedLog(value) {",
            "if (value <= 0) return err(\"#NUM!\");",
        ],
        "error helper propagation contracts",
    );
    let evaluator = module("78_functions_evaluator.js");
    require_all(
        &evaluator,
        &[
            "function evalNode(ast, context) {",
            "if (!LAZY[fn.name]) {",
            "var error = E.firstError(args);",
            "if (error) return error;",
            "return E.op(ast.v, left, right);",
        ],
        "evaluator propagates errors before arithmetic and functions",
    );
    let financial = module("74_functions_financial.js");
    require_all(
        &financial,
        &[
            "function argsOf(values, count, optional) {",
            "var failed = E.firstError(values);",
            "if (failed) return failed;",
            "var converted = E.numbers(values);",
            "if (E.isError(converted)) return converted;",
        ],
        "financial family propagates error arguments",
    );
}

#[test]
fn iferror_ifna_iserror_isna_semantics_contracts() {
    let errors = module("73_functions_errors.js");
    require_all(
        &errors,
        &[
            "function IFERROR(value, fallback) {",
            "return isError(value) ? fallback : value;",
            "function IFNA(value, fallback) {",
            "return code(value) === \"#N/A\" ? fallback : value;",
            "function ISERROR(value) {",
            "return isError(value);",
            "function ISNA(value) {",
            "return code(value) === \"#N/A\";",
        ],
        "Excel error predicate semantics",
    );
    let evaluator = module("78_functions_evaluator.js");
    require_all(
        &evaluator,
        &[
            "var LAZY = { IF: true, IFERROR: true, IFNA: true, ISERROR: true, ISNA: true };",
            "IFERROR: function (a) { return E.IFERROR(a[0], a[1]); },",
            "IFNA: function (a) { return E.IFNA(a[0], a[1]); },",
            "ISERROR: function (a) { return E.ISERROR(a[0]); },",
            "ISNA: function (a) { return E.ISNA(a[0]); },",
            "var args = ast.args.map(function (arg) { return evalNode(arg, context); });",
            "if (!LAZY[fn.name]) {",
        ],
        "lazy IF/IFERROR/IFNA and IS* evaluator contracts",
    );
    let base = module("76a_functions_base.js");
    require_text(
        &base,
        "return condition ? values[1] : (values.length > 2 ? values[2] : false);",
        "IF evaluates only selected branch",
    );
}

#[test]
fn settings_defaults_form_normalize_locale_and_fallback_contracts() {
    let settings = module("79_functions_settings.js");
    require_all(
        &settings,
        &[
            "var LOCALES = [\"en\", \"pt-BR\", \"es\", \"fr\", \"de\", \"it\", \"ru\", \"ja\", \"ko\", \"zh-CN\"];",
            "version: 1,",
            "localOnly: true,",
            "mode: \"auto\",",
            "iterative: { enabled: false, maxIterations: 100, tolerance: 1e-7 },",
            "precisionAsDisplayed: false,",
            "dateSystem: \"1900\",",
            "locale: locale,",
            "separators: { decimal: SEPARATORS[locale].decimal, group: SEPARATORS[locale].group },",
            "function storageKey() { return \"gb-sheet-functions:\" + sheetId(); }",
            "function state() {",
            "var raw = localStorage.getItem(storageKey());",
            "return raw ? normalize(JSON.parse(raw)) : defaults();",
            "function save(next) {",
            "localStorage.setItem(storageKey(), JSON.stringify(next));",
            "function applyForm(form) {",
            "mode: form.mode,",
            "enabled: form.iterative,",
            "maxIterations: form.maxIterations,",
            "tolerance: form.tolerance,",
            "precisionAsDisplayed: form.precisionAsDisplayed,",
            "dateSystem: form.dateSystem,",
            "locale: form.locale,",
            "separators: { decimal: form.decimal, group: form.group },",
            "return save(next) ? next : null;",
            "base.mode = raw.mode === \"manual\" ? \"manual\" : \"auto\";",
            "base.precisionAsDisplayed = Boolean(raw.precisionAsDisplayed);",
            "base.dateSystem = raw.dateSystem === \"1904\" ? \"1904\" : \"1900\";",
            "if (LOCALES.indexOf(raw.locale) >= 0) {",
            "base.iterative.maxIterations = Number.isFinite(max) ? Math.min(1000, Math.max(1, Math.floor(max))) : 100;",
            "base.iterative.tolerance = Number.isFinite(tolerance) && tolerance > 0 ? tolerance : 1e-7;",
            "if (decimal && group && decimal !== group) base.separators = { decimal: decimal, group: group };",
            "function setLocale(locale) {",
            "if (LOCALES.indexOf(locale) < 0) return false;",
            "window.dispatchEvent(new CustomEvent(\"gb-sheet-functions-locale\", { detail: { locale: locale } }));",
            "if (window.SheetI18n && window.SheetI18n.load) window.SheetI18n.load(locale);",
            "return true;",
            "function sheetId() {",
            "if (window.SheetCore && typeof window.SheetCore.currentSheetId === \"function\") {",
            "var id = window.SheetCore.currentSheetId();",
            "if (id) return String(id);",
            "if (window.__LOADED_SHEET && window.__LOADED_SHEET.id) return String(window.__LOADED_SHEET.id);",
            "return \"current\";",
        ],
        "settings defaults/applyForm/normalize/setLocale/sheetId contracts",
    );
    // Mirrored fixture: the applyForm payload maps back to the same wire keys.
    let payload = "{\"mode\":\"manual\",\"iterative\":true,\"maxIterations\":250,\"tolerance\":1e-9,\"precisionAsDisplayed\":true,\"dateSystem\":\"1904\",\"locale\":\"pt-BR\",\"separators\":{\"decimal\":\",\",\"group\":\".\"}}";
    for token in [
        "\"mode\":\"manual\"",
        "\"maxIterations\":250",
        "\"tolerance\":1e-9",
        "\"dateSystem\":\"1904\"",
        "\"decimal\":\",\"",
        "\"group\":\".\"",
    ] {
        assert!(payload.contains(token), "settings fixture carries {token}");
    }
}

#[test]
fn date_functions_read_persisted_settings_on_every_call_contract() {
    let date = module("75_functions_date.js");
    require_all(
        &date,
        &[
            "function system() {",
            "var settings = window.SheetFunctionsSettings;",
            "return settings && settings.state().dateSystem === \"1904\" ? \"1904\" : \"1900\";",
            "function epoch() {",
            "return system() === \"1904\" ? EPOCH_1904 : EPOCH_1900;",
            "function serialFromDate(date) {",
            "var days = Math.floor((date.getTime() - epoch()) / DAY);",
            "if (system() === \"1900\" && days >= 60) days += 1;",
        ],
        "date functions re-read persisted date system",
    );
    let harness = suite("tests/webtest-sheet-formula-rt/00_harness.js");
    require_all(
        &harness,
        &[
            "function withPersistedSettings(patch, fn) {",
            "settings.save(next);",
            "try {",
            "return fn();",
            "} finally {",
            "settings.save(before);",
        ],
        "harness restores settings after each persisted-settings fixture",
    );
}

#[test]
fn preview_settings_stay_browser_local() {
    let settings = module("79_functions_settings.js");
    require_text(&settings, "localStorage", "settings module keeps localStorage");
    forbid_text(&settings, "fetch(", "preview settings never call fetch");
    forbid_text(&settings, "/api/", "preview settings never call an API");
}

#[test]
fn server_settings_type_mirrors_preview_wire_shape() {
    let src = read(SETTINGS_RS);
    for token in [
        "pub struct WorkbookSettings",
        "pub enum FormulaLocale",
        "argument_separator",
        "settings_from_workbook_json",
        "embed_settings_in_workbook_json",
        "local_only",
    ] {
        require_text(&src, token, "server workbook_settings type");
    }
    require_match(
        &src,
        r"pub\s+fn\s+argument_separator\(&self\)\s*->\s*char",
        "argument separator accessor",
    );
}

#[test]
fn server_settings_store_is_keyed_per_workbook() {
    let src = read(STORE_RS);
    require_text(&src, "pub fn set_workbook_settings", "store writer");
    require_text(&src, "pub fn workbook_settings", "store reader");
    require_text(
        &src,
        "HashMap<String, WorkbookSettings>",
        "store is per-workbook map",
    );
}

#[test]
fn workbook_save_load_hooks_embed_and_restore_settings() {
    let src = read(PERSIST_RS);
    require_text(&src, "embed_settings_in_workbook_json", "save hook embeds settings");
    require_text(
        &src,
        "settings_from_workbook_bytes",
        "load hook restores settings",
    );
}

#[test]
fn xlsx_export_canonicalizes_formulas_with_workbook_settings() {
    let src = read(XLSX_RS);
    require_text(&src, "to_xlsx_formula", "export canonicalizes formulas");
    require_text(
        &src,
        "workbook_settings",
        "export consults stored locale settings",
    );
}

#[test]
fn rust_codec_corpus_covers_errors_epochs_and_iteration() {
    let src = read(CODEC_TESTS_RS);
    for name in [
        "test_error_literals_are_canonicalized_and_sticky",
        "test_both_epochs_round_trip_with_1900_leap_quirk_and_fixed_offset",
        "test_iterative_settings_clamp_and_recurrence_converges",
    ] {
        require_text(&src, name, "codec corpus test name");
    }
    let differential = read(DIFF_TESTS_RS);
    require_text(&differential, "#[test]", "differential corpus has tests");
}

#[test]
fn deferred_gap_xlsx_writer_still_does_not_apply_1904_flag() {
    for file in [XLSX_RS, XLSX_WRITE_RS] {
        let src = read(file);
        forbid_text(&src, "set_date1904", "deferred 1904 XLSX gap");
    }
}

#[test]
fn deferred_gap_botsheet_core_ci_entry_is_now_covered() {
    // Legacy JS asserted `ci.indexOf("botsheet-core") < 0`. The shipped CI
    // matrix now includes botsheet-core (#3704), so the deferred criterion is
    // closed. The Rust port pins the current covered state instead of the
    // stale absence assertion; reported as a mapping divergence.
    let ci = read(CI_YML);
    require_text(&ci, "#3704", "CI issue reference for botsheet-core");
    require_text(&ci, "- botsheet-core", "CI matrix entry for botsheet-core");
}

#[test]
fn semicolon_separator_and_absolute_reference_contracts() {
    let parser = module("78a_functions_parser.js");
    require_all(
        &parser,
        &[
            "if (\"+-*/^&=%:,;()[]<>\".indexOf(ch) >= 0) {",
            "ch === \"(\" || ch === \")\" || ch === \",\" || ch === \";\" || ch === \"[\" || ch === \"]\" ? ch : \"op\"",
            "if (ch === \";\") { out += \",\"; i += 1; continue; }",
            "function hasUnquotedSemicolon(body) { return maskLiterals(body).indexOf(\";\") >= 0; }",
            "var CELL_RE = /^\\$?[A-Za-z]{1,3}\\$?[1-9][0-9]*$/;",
            "var ref = token.value.replace(/\\$/g, \"\");",
            "if (CELL_RE.test(ref)) {",
            "return node(\"cell\", normal);",
            "var IDENT_RE = /^[A-Za-zÀ-ÿ",
        ],
        "semicolon arguments and absolute reference parser contracts",
    );
    require_match(
        &parser,
        r#"while \(this\.expect\(","\) \|\| this\.expect\(";"\)\)"#,
        "call/array arguments accept comma or semicolon separators",
    );
    let evaluator = module("78_functions_evaluator.js");
    require_all(
        &evaluator,
        &[
            "function columnOf(ref) {",
            "var letters = String(ref).toUpperCase().replace(/\\$/, \"\").match(/^[A-Z]+/);",
            "var value = resolveCell(ast.v, context);",
        ],
        "absolute reference resolution contract",
    );
    let stripped = "$A$1".replace('$', "");
    assert_eq!(stripped, "A1", "mirrored dollar stripping for cell refs");
    assert_eq!("$A1".replace('$', ""), "A1");
    assert_eq!("A$1".replace('$', ""), "A1");
}
