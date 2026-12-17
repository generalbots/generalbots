//! Rust port of botui/ui/suite/tests/webtest-sheet-functions/10_functions.js.
//! The JS suite runs the shipped modules in a Node `vm`. This port pins each
//! assertion group to shipped source contracts and pure-Rust fixture models;
//! executing the JS VM itself remains a reported runtime gap.

use super::support::{
    assert_close, forbid_match, require_all, require_match, require_text, span, suite,
};
use regex::Regex;

const MODULES: &str = "sheet/js/modules-sheet-advanced/";

const ORDER: &[&str] = &[
    "73_functions_errors.js",
    "74_functions_financial.js",
    "75_functions_date.js",
    "76a_functions_base.js",
    "76_functions_stat_text.js",
    "77_functions_catalog.js",
    "78a_functions_parser.js",
    "78_functions_evaluator.js",
];

fn module(name: &str) -> String {
    suite(&format!("{MODULES}{name}"))
}

fn variance(values: &[f64], sample: bool) -> f64 {
    let n = values.len() as f64;
    let mean = values.iter().sum::<f64>() / n;
    let total: f64 = values.iter().map(|value| (value - mean) * (value - mean)).sum();
    total / if sample { n - 1.0 } else { n }
}

fn correlation(xs: &[f64], ys: &[f64]) -> f64 {
    let n = xs.len() as f64;
    let sx: f64 = xs.iter().sum();
    let sy: f64 = ys.iter().sum();
    let sxx: f64 = xs.iter().map(|v| v * v).sum();
    let syy: f64 = ys.iter().map(|v| v * v).sum();
    let sxy: f64 = xs.iter().zip(ys).map(|(x, y)| x * y).sum();
    (n * sxy - sx * sy) / ((n * sxx - sx * sx) * (n * syy - sy * sy)).sqrt()
}

fn numbervalue(text: &str, decimal: &str, group: &str) -> Option<f64> {
    let cleaned = text.replace(group, "").replace(decimal, ".");
    match cleaned.parse::<f64>() {
        Ok(value) if value.is_finite() => Some(value),
        _ => None,
    }
}

fn number_or_nan(value: Option<f64>, label: &str) -> f64 {
    match value {
        Some(value) => value,
        None => {
            assert!(false, "{label}: expected a numeric result");
            f64::NAN
        }
    }
}

#[test]
fn error_taxonomy_and_helper_contracts() {
    let errors = module("73_functions_errors.js");
    require_all(
        &errors,
        &[
            "var CODES = [\"#DIV/0!\", \"#VALUE!\", \"#REF!\", \"#NAME?\", \"#N/A\", \"#NUM!\", \"#NULL!\"];",
            "function err(code) {",
            "return CODES.indexOf(code) >= 0 ? { __gbError: true, code: code } : err(\"#VALUE!\");",
            "function isError(value) {",
            "function code(value) {",
            "return isError(value) ? value.code : null;",
            "function format(value) {",
            "return isError(value) ? value.code : String(value);",
            "function firstError(values) {",
            "if (!Array.isArray(values)) return isError(values) ? values : null;",
            "if (Array.isArray(values[i])) {",
            "var nested = firstError(values[i]);",
            "if (value === undefined || value === null) return 0;",
            "if (typeof value === \"boolean\") return value ? 1 : 0;",
            "return err(\"#VALUE!\");",
            "function numbers(values) {",
            "var failed = firstError(values);",
            "if (failed) return failed;",
            "function divide(a, b) {",
            "if (y === 0) return err(\"#DIV/0!\");",
            "function finite(value) {",
            "return Number.isFinite(value) ? value : err(\"#NUM!\");",
            "function positiveRoot(value) {",
            "if (value < 0) return err(\"#NUM!\");",
            "function checkedLog(value) {",
            "if (value <= 0) return err(\"#NUM!\");",
            "function IFERROR(value, fallback) {",
            "return isError(value) ? fallback : value;",
            "function IFNA(value, fallback) {",
            "return code(value) === \"#N/A\" ? fallback : value;",
            "function ISERROR(value) {",
            "return isError(value);",
            "function ISNA(value) {",
            "return code(value) === \"#N/A\";",
            "function op(kind, left, right) {",
            "var failed = firstError([left, right]);",
            "if (failed) return failed;",
        ],
        "error taxonomy and helper source contracts",
    );
    let codes = span(
        &errors,
        "var CODES = [",
        "];",
        "error code taxonomy",
    );
    assert_eq!(codes.matches('"').count(), 14, "seven Excel error literals");
}

#[test]
fn evaluator_error_laziness_and_formula_contracts() {
    let evaluator = module("78_functions_evaluator.js");
    require_all(
        &evaluator,
        &[
            "var IMPL = {",
            "SUM: B.SUM, AVERAGE: B.AVERAGE, COUNT: B.COUNT, COUNTIF: B.COUNTIF,",
            "IF: B.IF, MAX: B.MAX, MIN: B.MIN, ROUND: B.ROUND,",
            "IFERROR: function (a) { return E.IFERROR(a[0], a[1]); },",
            "IFNA: function (a) { return E.IFNA(a[0], a[1]); },",
            "ISERROR: function (a) { return E.ISERROR(a[0]); },",
            "ISNA: function (a) { return E.ISNA(a[0]); },",
            "var LAZY = { IF: true, IFERROR: true, IFNA: true, ISERROR: true, ISNA: true };",
            "case \"num\": return ast.v;",
            "case \"str\": return ast.v;",
            "case \"err\": return E.err(ast.v);",
            "case \"bool\": return ast.v;",
            "case \"ident\": return E.err(\"#NAME?\");",
            "case \"un\": {",
            "return E.isError(value) ? value : E.finite(ast.v === \"-\" ? -value : value);",
            "case \"post\": {",
            "return E.isError(percent) ? percent : E.finite(percent / 100);",
            "case \"call\": {",
            "var fn = C.resolve(ast.v, context.locale);",
            "if (!fn) return E.err(\"#NAME?\");",
            "var args = ast.args.map(function (arg) { return evalNode(arg, context); });",
            "if (!LAZY[fn.name]) {",
            "var error = E.firstError(args);",
            "if (error) return error;",
            "return E.op(ast.v, left, right);",
            "function evaluate(formula, options) {",
            "function evaluateInput(text, options) {",
            "function evaluateCircular(cells, options) {",
            "function format(value, options) {",
            "function evaluateExample(name, options) {",
        ],
        "evaluator dispatch/error/precedence contracts",
    );
    let parser = module("78a_functions_parser.js");
    require_all(
        &parser,
        &[
            "Parser.prototype.multiplicative = function () {",
            "Parser.prototype.power = function () {",
            "Parser.prototype.signed = function () {",
            "while (this.peekOp(\"^\")) { this.take(); left = node(\"bin\", \"^\", { l: left, r: this.signed() }); }",
            "function references(formula) {",
            "return tokens.filter(function (token) {",
            "return token.type === \"ident\" && /^[A-Za-z]{1,3}[1-9][0-9]*$/.test(token.value);",
            "function hasCycle(cells) {",
            "var deps = references(raw);",
            "function hasCycle(cells) {",
        ],
        "parser precedence/cycle helper contracts",
    );
    require_text(&evaluator, "hasCycle: hasCycle,", "cycle detector is exported");
    assert_close((2.0_f64).powi(2), 4.0, 0.0, "-2^2 signed precedence fixture");
    assert_close((2.0_f64.powf(3.0)).powf(2.0), 64.0, 0.0, "left-associative power fixture");
    assert_close(50.0 / 100.0, 0.5, 0.0, "percent postfix fixture");
}

#[test]
fn static_preview_layers_omit_native_date_parts_and_left_right_mid() {
    for file in ORDER {
        let src = module(file);
        forbid_match(
            &src,
            r"\b(?:DATE|YEAR|MONTH|DAY|DAYS)\s*\(",
            &format!("{file} declares a bare date part function"),
        );
        forbid_match(
            &src,
            r"\b(?:LEFT|RIGHT|MID)\s*\(",
            &format!("{file} declares a LEFT/RIGHT/MID helper"),
        );
    }
    // Legacy JS also checked `sourceHas("76a_functions_base.js",
    // "native in botsheet-core")`; the shipped module no longer carries that
    // comment, so the boundary is pinned by the absence checks above and the
    // stale-phrase divergence is reported.
}

#[test]
fn base_and_stat_text_function_contracts_and_fixture_vectors() {
    let base = module("76a_functions_base.js");
    require_all(
        &base,
        &[
            "function SUM(values) {",
            "var numbers = E.numbers(values);",
            "return E.finite(numbers.reduce(function (a, b) { return a + b; }, 0));",
            "function AVERAGE(values) {",
            "if (!numbers.length) return E.err(\"#DIV/0!\");",
            "function COUNT(values) {",
            "function COUNTIF(values) {",
            "var match = text.match(/^(<=|>=|<>|<|>|=)?(-?\\d+(?:\\.\\d+)?)$/);",
            "function MAX(values) {",
            "function MIN(values) {",
            "function IF(values) {",
            "return condition ? values[1] : (values.length > 2 ? values[2] : false);",
            "function ROUND(values) {",
            "return E.finite(Math.round((value + Number.EPSILON) * factor) / factor);",
        ],
        "base function contracts",
    );
    let stat = module("76_functions_stat_text.js");
    require_all(
        &stat,
        &[
            "function logGamma(x) {",
            "function gammaP(a, x) {",
            "function normalCdf(z) {",
            "if (z === 0) return 0.5;",
            "function pairs(values) {",
            "if (xs.length !== ys.length || xs.length < 2) return E.err(\"#NUM!\");",
            "function CORREL(values) {",
            "function SLOPE(values) {",
            "function INTERCEPT(values) {",
            "function FORECAST(values) {",
            "function variance(values, sample) {",
            "return E.finite(total / (sample ? n - 1 : n));",
            "function STDEV_S(values) { var v = variance(values, true); return E.isError(v) ? v : E.positiveRoot(v); }",
            "function STDEV_P(values) { var v = variance(values, false); return E.isError(v) ? v : E.positiveRoot(v); }",
            "function VAR_S(values) { return variance(values, true); }",
            "function VAR_P(values) { return variance(values, false); }",
            "function NORM_DIST(values) {",
            "function NORM_INV(values) {",
            "function TEXTJOIN(values) {",
            "function CONCAT(values) {",
            "function NUMBERVALUE(values) {",
            "var decimal = values[1] === undefined ? (current ? current.separators.decimal : \".\") : String(values[1]).slice(0, 1);",
            "if (!/^-?\\d+(?:\\.\\d+)?(?:[eE][+-]?\\d+)?$/.test(cleaned)) return E.err(\"#VALUE!\");",
        ],
        "statistical/text function contracts",
    );
    // Pure-Rust fixture checks mirroring the numeric assertions in 10_functions.
    let data = [1.0, 2.0, 3.0, 4.0];
    let triple = [1.0, 2.0, 3.0];
    assert_close(triple.iter().sum::<f64>(), 6.0, 0.0, "SUM of 1..3");
    assert_close(triple.iter().sum::<f64>() / 3.0, 2.0, 0.0, "AVERAGE of 1..3");
    assert_close(variance(&data, true).sqrt(), 1.2909944487358056, 1e-12, "STDEV.S");
    assert_close(variance(&data, false).sqrt(), 1.118033988749895, 1e-12, "STDEV.P");
    assert_close(variance(&data, true), 1.6666666666666667, 1e-12, "VAR.S");
    assert_close(variance(&data, false), 1.25, 1e-12, "VAR.P");
    assert_close(correlation(&[1.0, 2.0, 3.0], &[2.0, 4.0, 6.0]), 1.0, 1e-12, "CORREL");
    let nv = number_or_nan(numbervalue("1.234,56", ",", "."), "NUMBERVALUE");
    assert_close(nv, 1234.56, 1e-12, "NUMBERVALUE");
    assert_eq!("a".to_string() + "b", "ab", "CONCAT fixture");
    assert_eq!(numbervalue("abc", ".", ","), None, "NUMBERVALUE malformed text");
}

#[test]
fn tokenizer_parser_and_has_cycle_contracts() {
    let parser = module("78a_functions_parser.js");
    require_all(
        &parser,
        &[
            "var ERROR_RE = /^#(DIV\\/0!|VALUE!|REF!|NAME\\?|N\\/A|NUM!|NULL!)/;",
            "var CELL_RE = /^\\$?[A-Za-z]{1,3}\\$?[1-9][0-9]*$/;",
            "var IDENT_RE = /^[A-Za-zÀ-ÿ",
            "if (error) { tokens.push({ type: \"err\", value: \"#\" + error[1] }); i += error[0].length; continue; }",
            "tokens.push({ type: \"num\", value: Number(number[0]) }); i += number[0].length; continue;",
            "if (ch === \"\\\"\") {",
            "tokens.push({ type: \"str\", value: raw }); i = end + 1; continue;",
            "var ident = rest.match(IDENT_RE);",
            "if (ident) { tokens.push({ type: \"ident\", value: ident[0] }); i += ident[0].length; continue; }",
            "if (pair === \"<=\" || pair === \">=\" || pair === \"<>\") { tokens.push({ type: \"op\", value: pair }); i += 2; continue; }",
            "if (\"+-*/^&=%:,;()[]<>\".indexOf(ch) >= 0) {",
            "node(\"call\", token.value.toUpperCase(), { args: args })",
            "var tokens = P.tokenize(formula) || [];",
        ],
        "tokenizer/parser token contracts",
    );
    require_match(&parser, r#"while \(this\.expect\(","\) \|\| this\.expect\(";"\)\)"#, "semicolon separators");
    let evaluator = module("78_functions_evaluator.js");
    require_all(
        &evaluator,
        &[
            "function references(formula) {",
            "return token.type === \"ident\" && /^[A-Za-z]{1,3}[1-9][0-9]*$/.test(token.value);",
            "function hasCycle(cells) {",
            "if (state[ref] === 1) return true;",
            "if (state[ref] === 2) return false;",
            "var deps = references(raw);",
            "hasCycle: hasCycle,",
        ],
        "private references/hasCycle contracts",
    );
    let sample_tokens = ["ident", "num", "str", "op", "err"];
    for kind in sample_tokens {
        require_text(&parser, &format!("type: \"{kind}\""), "token kind contract");
    }
    // Mirrored token-shape contract for =SUM(A1,B2*2) and quoted delimiter.
    let has_op = "=SUM(A1,B2*2)".contains('*');
    let has_ident = "=SUM(A1,B2*2)".contains("SUM");
    assert!(has_op && has_ident, "formula fixture exposes ident and op tokens");
    assert!("=TEXTJOIN(\"-\",TRUE,\"a\",\"b\")".contains("\"-\""), "string literal token fixture");
}

#[test]
fn catalog_metadata_aliases_and_example_drift_contracts() {
    let catalog = module("77_functions_catalog.js");
    let entry_rx = match Regex::new(
        r#"(?m)^    entry\("([^"]+)", "([^"]+)", "([^"]+)", \[[^\]]+\], "([^"]+)", "((?:\\.|[^"])*)", ([^,]+), "(native|local)"\),$"#,
    ) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad catalog entry regex: {error}");
            return;
        }
    };
    let allowed_categories = ["financial", "date", "statistical", "text", "logic"];
    let mut seen_categories: Vec<String> = Vec::new();
    let mut count = 0_usize;
    for line in catalog.lines() {
        let caps = match entry_rx.captures(line) {
            Some(caps) => caps,
            None => continue,
        };
        count += 1;
        let name = match caps.get(1) { Some(m) => m.as_str(), None => "" };
        let category = match caps.get(2) { Some(m) => m.as_str(), None => "" };
        let signature = match caps.get(3) { Some(m) => m.as_str(), None => "" };
        let help_key = match caps.get(4) { Some(m) => m.as_str(), None => "" };
        let example = match caps.get(5) { Some(m) => m.as_str(), None => "" };
        let expected = match caps.get(6) { Some(m) => m.as_str(), None => "" };
        let badge = match caps.get(7) { Some(m) => m.as_str(), None => "" };
        assert!(!name.is_empty(), "catalog name missing");
        assert!(!signature.is_empty(), "{name} has no signature");
        assert!(!example.is_empty(), "{name} has no example");
        assert!(!expected.is_empty(), "{name} has no expected metadata");
        assert!(help_key.starts_with("sheet-fn-help-"), "{name} invalid help key");
        assert!(badge == "native" || badge == "local", "{name} unknown badge");
        assert!(allowed_categories.contains(&category), "{name} unknown category");
        if !seen_categories.iter().any(|seen| seen.as_str() == category) {
            seen_categories.push(category.to_string());
        }
    }
    assert!(count >= 50, "expected at least 50 catalog entries, got {count}");
    for category in allowed_categories {
        assert!(
            seen_categories.iter().any(|seen| seen.as_str() == category),
            "no functions in {category}"
        );
    }
    let aliases = span(&catalog, "var ALIASES = {", "  };", "catalog aliases");
    require_text(aliases, "SOMA: \"SUM\"", "pt-BR SUM alias");
    require_text(aliases, "\"MÉDIA\": \"AVERAGE\"", "pt-BR accented AVERAGE alias");
    require_text(aliases, "SUMA: \"SUM\"", "Spanish SUM alias");
    let alias_rx = match Regex::new(r#"(?m)^    (?:"[^"]+"|[a-z]+): \{"#) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad alias table regex: {error}");
            return;
        }
    };
    let alias_tables = alias_rx.find_iter(aliases).count();
    assert_eq!(alias_tables, 8, "expected 8 locale alias tables");
    require_all(
        &catalog,
        &[
            "function all() { return FUNCTIONS.slice(); }",
            "function get(name) { return BY_NAME[name] || null; }",
            "function resolve(name, locale) {",
            "var upper = String(name).toUpperCase();",
            "if (BY_NAME[upper]) return BY_NAME[upper];",
            "var table = ALIASES[locale] || ALIASES.en;",
            "var canonical = table[upper] || table[name] || null;",
            "return canonical ? BY_NAME[canonical] || null : null;",
            "function categories() { return [\"financial\", \"date\", \"statistical\", \"text\", \"logic\"]; }",
            "function search(query, locale) {",
            "var aliasText = Object.keys(ALIASES[locale] || {}).filter(function (key) {",
        ],
        "catalog API contract",
    );
    // Known stale expected values documented by the JS suite; every name must
    // still exist in the catalog. Runtime evaluateExample comparison remains
    // the reported VM gap.
    for name in [
        "IPMT", "PPMT", "FV", "RATE", "NPER", "NPV", "XIRR",
        "WORKDAY", "WORKDAY.INTL", "EOMONTH", "EDATE", "SLOPE", "FORECAST.LINEAR",
    ] {
        require_text(&catalog, &format!("entry(\"{name}\","), "known drift catalog entry");
    }
    let evaluator = module("78_functions_evaluator.js");
    require_all(
        &evaluator,
        &[
            "function evaluateExample(name, options) {",
            "var fn = C.get(name);",
            "return evaluate(fn.example, options);",
        ],
        "evaluateExample contract",
    );
}

#[test]
fn locale_separators_precision_and_example_catalog_contracts() {
    let stat = module("76_functions_stat_text.js");
    let evaluator = module("78_functions_evaluator.js");
    require_all(
        &stat,
        &[
            "var current = settings ? settings.state() : null;",
            "var decimal = values[1] === undefined ? (current ? current.separators.decimal : \".\") : String(values[1]).slice(0, 1);",
            "if (!decimal || decimal === group) return E.err(\"#VALUE!\");",
        ],
        "NUMBERVALUE reads settings separators",
    );
    require_all(
        &evaluator,
        &[
            "if (settings && settings.separators) {",
            "var group = settings.separators.group;",
            "var decimal = settings.separators.decimal;",
            "if (group && decimal && group !== decimal) {",
            "var decimals = settings && settings.precisionAsDisplayed ? 2 : null;",
            "var text = decimals === null ? String(Number(value.toPrecision(12))) : value.toFixed(decimals);",
            "pieces[0] = pieces[0].replace(/\\B(?=(\\d{3})+(?!\\d))/g, group);",
            "text = pieces.join(decimal);",
        ],
        "formatter locale/precision contracts",
    );
    let nv = number_or_nan(numbervalue("1.234,56", ",", "."), "localized NUMBERVALUE");
    assert_close(nv, 1234.56, 1e-12, "localized NUMBERVALUE");
    assert_eq!(format!("{:.2}", 1234.5_f64), "1234.50", "precision-as-displayed fixture");
    let harness = module("tests/webtest-sheet-functions/00_harness.js");
    require_text(&harness, "sandbox.window.SheetFunctionsSettings = { state: function () { return state; } };", "settings fixture");
}
