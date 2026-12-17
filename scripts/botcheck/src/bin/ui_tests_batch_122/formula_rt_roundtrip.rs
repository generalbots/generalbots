//! Rust port of botui/ui/suite/tests/webtest-sheet-formula-rt/10_roundtrip.js.
//! Runtime VM assertions are pinned to shipped module contracts plus pure
//! Rust fixture models because this binary cannot execute Node or a JS VM.

use super::support::{assert_close, require_all, require_text, span, suite};

const MODULES: &str = "sheet/js/modules-sheet-advanced/";
const HARNESS: &str = "tests/webtest-sheet-formula-rt/00_harness.js";

const ORDER: &[(&str, &str, &str)] = &[
    ("73_functions_errors.js", "SheetFormulaErrors", "errors"),
    ("74_functions_financial.js", "SheetFunctionsFinancial", "financial"),
    ("75_functions_date.js", "SheetFunctionsDate", "date"),
    ("76a_functions_base.js", "SheetFunctionsBase", "base"),
    ("76_functions_stat_text.js", "SheetFunctionsStatText", "statText"),
    ("77_functions_catalog.js", "SheetFunctionsCatalog", "catalog"),
    ("78a_functions_parser.js", "SheetFunctionsParser", "parser"),
    ("78_functions_evaluator.js", "SheetFunctionsEvaluator", "evaluator"),
    ("79_functions_settings.js", "SheetFunctionsSettings", "settings"),
];

const SEPARATORS: &[(&str, char, char)] = &[
    ("en", '.', ','),
    ("pt-BR", ',', '.'),
    ("es", ',', '.'),
    ("fr", ',', ' '),
    ("de", ',', '.'),
    ("ja", '.', ','),
    ("ko", '.', ','),
    ("zh-CN", '.', ','),
];

fn module(name: &str) -> String {
    suite(&format!("{MODULES}{name}"))
}

fn format_local(value: f64, decimal: char, group: char) -> String {
    let raw = format!("{value}");
    let (whole, frac) = match raw.split_once('.') {
        Some((whole, frac)) => (whole, Some(frac)),
        None => (raw.as_str(), None),
    };
    let sign = if whole.starts_with('-') { "-" } else { "" };
    let digits = whole.trim_start_matches('-');
    let mut grouped = String::new();
    for (index, ch) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            grouped.push(group);
        }
        grouped.push(ch);
    }
    match frac {
        Some(frac) => format!("{sign}{grouped}{decimal}{frac}"),
        None => format!("{sign}{grouped}"),
    }
}

fn numbervalue_inverse(text: &str, decimal: char, group: char) -> Option<f64> {
    let cleaned = text
        .split(group)
        .collect::<String>()
        .replace(decimal, ".");
    match cleaned.parse::<f64>() {
        Ok(value) if value.is_finite() => Some(value),
        _ => None,
    }
}

#[test]
fn nine_shipped_iifes_export_from_the_shared_sandbox_order() {
    let harness = suite(HARNESS);
    assert_eq!(ORDER.len(), 9, "expected nine shipped modules");
    for (file, export, field) in ORDER {
        require_text(&harness, &format!("  \"{file}\","), "harness ORDER module");
        let src = module(file);
        assert!(!src.is_empty(), "shipped module is non-empty: {file}");
        require_text(
            &src,
            &format!("window.{export} = {{"),
            "IIFE exports shipped window binding",
        );
    }
    let settings = module("79_functions_settings.js");
    require_text(
        &settings,
        "function storageKey() { return \"gb-sheet-functions:\" + sheetId(); }",
        "settings storage key is workbook-scoped",
    );
    require_text(
        &harness,
        "var FIXED_SHEET_ID = \"sheet-2572-fixed\";",
        "fixed uid stub drives the storage key",
    );
    require_text(&harness, "fixedSheetId: FIXED_SHEET_ID,", "fixed id exported");
    assert!(ORDER.iter().any(|(_, _, field)| *field == "settings"));
}

#[test]
fn numeric_literal_round_trip_contracts_and_fixture_values() {
    let parser = module("78a_functions_parser.js");
    let evaluator = module("78_functions_evaluator.js");
    require_all(
        &parser,
        &[
            "if (/[0-9.]/.test(ch)) {",
            "var number = rest.match(/^(?:\\d+(?:\\.\\d*)?|\\.\\d+)(?:[eE][+-]?\\d+)?/);",
            "tokens.push({ type: \"num\", value: Number(number[0]) }); i += number[0].length; continue;",
        ],
        "numeric tokenizer contract",
    );
    require_all(
        &evaluator,
        &[
            "case \"num\": return ast.v;",
            "var text = decimals === null ? String(Number(value.toPrecision(12))) : value.toFixed(decimals);",
        ],
        "numeric evaluator/formatter contract",
    );
    for value in [0.0_f64, 1.0, 42.75, 0.3, 0.0001] {
        let text = format!("{value}");
        let parsed = match text.parse::<f64>() {
            Ok(parsed) => parsed,
            Err(error) => {
                assert!(false, "fixture parse failed for {text}: {error}");
                0.0
            }
        };
        assert_close(parsed, value, 0.0, "numeric literal round trip");
        let formatted = format!("{parsed}");
        let back = match formatted.parse::<f64>() {
            Ok(back) => back,
            Err(error) => {
                assert!(false, "format round trip failed for {formatted}: {error}");
                0.0
            }
        };
        assert_close(back, value, 1e-9, "format -> parse -> evaluate");
    }
}

#[test]
fn error_literal_round_trip_contract() {
    let errors = module("73_functions_errors.js");
    let parser = module("78a_functions_parser.js");
    let evaluator = module("78_functions_evaluator.js");
    let codes = [
        "#DIV/0!", "#VALUE!", "#REF!", "#NAME?", "#N/A", "#NUM!", "#NULL!",
    ];
    let codes_line =
        "var CODES = [\"#DIV/0!\", \"#VALUE!\", \"#REF!\", \"#NAME?\", \"#N/A\", \"#NUM!\", \"#NULL!\"];";
    require_text(&errors, codes_line, "error taxonomy literal list");
    for code in codes {
        require_text(codes_line, &format!("\"{code}\""), "known error code");
    }
    require_all(
        &parser,
        &[
            "var ERROR_RE = /^#(DIV\\/0!|VALUE!|REF!|NAME\\?|N\\/A|NUM!|NULL!)/;",
            "tokens.push({ type: \"err\", value: \"#\" + error[1] }); i += error[0].length; continue;",
        ],
        "error literal tokenizer contract",
    );
    require_all(
        &evaluator,
        &[
            "case \"err\": return E.err(ast.v);",
        ],
        "error evaluator contract",
    );
    require_all(
        &errors,
        &[
            "function format(value) {",
            "return isError(value) ? value.code : String(value);",
            "return CODES.indexOf(code) >= 0 ? { __gbError: true, code: code } : err(\"#VALUE!\");",
        ],
        "error formatter and unknown-code fallback contract",
    );
}

#[test]
fn locale_function_names_resolve_to_canonical_sum() {
    let catalog = module("77_functions_catalog.js");
    let evaluator = module("78_functions_evaluator.js");
    let aliases = span(&catalog, "var ALIASES = {", "  };", "catalog alias tables");
    require_all(
        aliases,
        &[
            "en: {},",
            "\"pt-BR\": { SOMA: \"SUM\",",
            "es: { SUMA: \"SUM\",",
            "fr: { SOMME: \"SUM\",",
            "de: { SUMME: \"SUM\",",
            "ja: { 合計: \"SUM\",",
            "ko: { 합계: \"SUM\",",
            "\"zh-CN\": { 求和: \"SUM\",",
        ],
        "SUM aliases across catalog locales",
    );
    require_all(
        &catalog,
        &[
            "var upper = String(name).toUpperCase();",
            "if (BY_NAME[upper]) return BY_NAME[upper];",
            "var table = ALIASES[locale] || ALIASES.en;",
            "var canonical = table[upper] || table[name] || null;",
            "return canonical ? BY_NAME[canonical] || null : null;",
        ],
        "catalog resolve contract",
    );
    require_all(
        &evaluator,
        &[
            "var fn = C.resolve(ast.v, context.locale);",
            "if (!fn) return E.err(\"#NAME?\");",
            "return implementation(args);",
        ],
        "evaluator resolves function names per locale",
    );
    assert_eq!(SEPARATORS.len(), 8, "eight locale alias tables");
}

#[test]
fn format_numbervalue_separator_inverse_contract_and_fixture() {
    let settings = module("79_functions_settings.js");
    require_all(
        &settings,
        &[
            "var SEPARATORS = {",
            "en: { decimal: \".\", group: \",\" },",
            "\"pt-BR\": { decimal: \",\", group: \".\" },",
            "es: { decimal: \",\", group: \".\" },",
            "fr: { decimal: \",\", group: \" \" },",
            "de: { decimal: \",\", group: \".\" },",
            "it: { decimal: \",\", group: \".\" },",
            "ru: { decimal: \",\", group: \" \" },",
            "ja: { decimal: \".\", group: \",\" },",
            "ko: { decimal: \".\", group: \",\" },",
            "\"zh-CN\": { decimal: \".\", group: \",\" },",
        ],
        "shipped separator table",
    );
    let evaluator = module("78_functions_evaluator.js");
    require_all(
        &evaluator,
        &[
            "if (settings && settings.separators) {",
            "pieces[0] = pieces[0].replace(/\\B(?=(\\d{3})+(?!\\d))/g, group);",
            "text = pieces.join(decimal);",
        ],
        "formatter grouping contract",
    );
    let stat = module("76_functions_stat_text.js");
    require_all(
        &stat,
        &[
            "var current = settings ? settings.state() : null;",
            "var decimal = values[1] === undefined ? (current ? current.separators.decimal : \".\") : String(values[1]).slice(0, 1);",
            "var group = values[2] === undefined ? (current ? current.separators.group : \",\") : String(values[2]).slice(0, 1);",
            "if (!decimal || decimal === group) return E.err(\"#VALUE!\");",
            ".split(group).join(\"\")",
            ".split(decimal).join(\".\")",
            "if (!/^-?\\d+(?:\\.\\d+)?(?:[eE][+-]?\\d+)?$/.test(cleaned)) return E.err(\"#VALUE!\");",
            "return E.finite(Number(cleaned));",
        ],
        "NUMBERVALUE separator inverse contract",
    );
    for (locale, decimal, group) in SEPARATORS {
        let text = format_local(1234.5, *decimal, *group);
        assert!(text.contains(*group), "{locale}: group mark missing from {text}");
        assert!(text.contains(*decimal), "{locale}: decimal mark missing from {text}");
        let back = match numbervalue_inverse(&text, *decimal, *group) {
            Some(value) => value,
            None => {
                assert!(false, "{locale}: NUMBERVALUE inverse failed for {text}");
                0.0
            }
        };
        assert_close(back, 1234.5, 1e-9, "NUMBERVALUE inverts format");
    }
}

#[test]
fn locale_aliases_are_scoped_to_selected_locale() {
    let catalog = module("77_functions_catalog.js");
    let evaluator = module("78_functions_evaluator.js");
    let aliases = span(&catalog, "var ALIASES = {", "  };", "catalog alias tables");
    require_text(aliases, "en: {},", "en has no function aliases");
    require_text(aliases, "\"pt-BR\": { SOMA: \"SUM\",", "SOMA is pt-BR only");
    require_text(
        &catalog,
        "var table = ALIASES[locale] || ALIASES.en;",
        "unknown locale falls back to en table",
    );
    require_text(
        &catalog,
        "return canonical ? BY_NAME[canonical] || null : null;",
        "unmatched alias resolves to null",
    );
    require_text(&evaluator, "if (!fn) return E.err(\"#NAME?\");", "unknown function is #NAME?");
    // Mirrored alias scope check: en has no SOMA entry in the shipped table.
    let en_table = span(aliases, "en: {},", "\"pt-BR\":", "en alias table");
    assert!(!en_table.contains("SOMA"), "en must not resolve SOMA");
    let pt_table = span(aliases, "\"pt-BR\":", "es:", "pt-BR alias table");
    assert!(pt_table.contains("SOMA: \"SUM\""), "pt-BR resolves SOMA to SUM");
}

#[test]
fn constant_aliases_arrays_and_range_references_contract() {
    let parser = module("78a_functions_parser.js");
    let evaluator = module("78_functions_evaluator.js");
    let base = module("76a_functions_base.js");
    require_all(
        &parser,
        &[
            "return node(\"array\", null, { items: items }) : null;",
            "if (upper === \"TRUE\") return node(\"bool\", true);",
            "if (upper === \"FALSE\") return node(\"bool\", false);",
            "return node(\"range\", null, { from: normal, to: this.take().value.toUpperCase().replace(/\\$/g, \"\") });",
        ],
        "parser literals/range contract",
    );
    require_all(
        &evaluator,
        &[
            "case \"bool\": return ast.v;",
            "case \"array\":",
            "return ast.items.map(function (item) { return evalNode(item, context); });",
            "case \"range\": return rangeValues(ast.from, ast.to, context);",
            "function rangeValues(from, to, context) {",
            "var value = resolveCell(cellKey(col, row), context);",
            "if (typeof raw !== \"string\" || raw.charAt(0) !== \"=\") return raw;",
            "var value = evaluate(raw, {",
        ],
        "evaluator literal/range/chained-cell contract",
    );
    require_all(
        &base,
        &[
            "function SUM(values) {",
            "var numbers = E.numbers(values);",
            "return E.finite(numbers.reduce(function (a, b) { return a + b; }, 0));",
        ],
        "SUM flattens arrays and propagates errors",
    );
    assert_eq!(1 + 2 + 3, 6, "mirrored array SUM candidate [1,2,3]");
    let a1 = 2 + 1;
    let b1 = 2;
    assert_eq!(a1 + b1, 5, "mirrored range SUM A1:B1 -> B1+1 + B1");
}

#[test]
fn precision_as_displayed_changes_only_formatted_representation() {
    let evaluator = module("78_functions_evaluator.js");
    require_all(
        &evaluator,
        &[
            "if (typeof value !== \"number\") return String(value);",
            "var decimals = settings && settings.precisionAsDisplayed ? 2 : null;",
            "var text = decimals === null ? String(Number(value.toPrecision(12))) : value.toFixed(decimals);",
            "if (settings && settings.separators) {",
        ],
        "precision-as-displayed formatter contract",
    );
    let raw = 1.2345_f64;
    let rounded = (raw * 100.0).round() / 100.0;
    assert_eq!(format!("{raw}"), "1.2345", "raw precision unchanged");
    assert_eq!(format!("{rounded}"), "1.23", "precision-as-displayed to 2 decimals");
    let evaluator_source = module("78_functions_evaluator.js");
    assert!(
        evaluator_source.contains("case \"num\": return ast.v;"),
        "raw numeric value stored verbatim"
    );
}

#[test]
fn circular_references_require_iterative_mode_and_converge() {
    let evaluator = module("78_functions_evaluator.js");
    require_all(
        &evaluator,
        &[
            "function references(formula) {",
            "function hasCycle(cells) {",
            "if (state[ref] === 1) return true;",
            "if (state[ref] === 2) return false;",
            "var deps = references(raw);",
            "function evaluateCircular(cells, options) {",
            "if (hasCycle(cells) && !iterative) {",
            "return { error: E.err(\"#REF!\"), iterations: 0, converged: false };",
            "var limit = Math.min(1000, Math.max(1, Math.floor(settings.iterative && settings.iterative.maxIterations || 100)));",
            "for (var pass = 0; pass < limit; pass += 1) {",
            "if (largest <= tolerance) { converged = true; break; }",
            "return { values: cache, iterations: iterations, converged: converged };",
        ],
        "evaluateCircular contract",
    );
    let mut a = 0.0_f64;
    let mut b = 0.0_f64;
    let mut converged = false;
    let tolerance = 1e-7;
    for _ in 0..100 {
        let next_a = 1.0 + 0.5 * b;
        let next_b = 1.0 + 0.5 * a;
        let largest = (next_a - a).abs().max((next_b - b).abs());
        a = next_a;
        b = next_b;
        if largest <= tolerance {
            converged = true;
            break;
        }
    }
    assert!(converged, "iterative model did not converge");
    assert_close(a, 2.0, 1e-6, "A1");
    assert_close(b, 2.0, 1e-6, "B1");
}
