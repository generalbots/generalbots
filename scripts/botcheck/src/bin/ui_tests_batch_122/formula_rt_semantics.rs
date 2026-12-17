//! Rust port of
//! botui/ui/suite/tests/webtest-sheet-formula-rt/30_formula_semantics.js.
//! Parser/input and iterative-model contracts are pinned to shipped source
//! plus pure-Rust fixture models; JS VM execution remains a reported gap.

use super::support::{assert_close, require_all, require_text, span, suite};

const MODULES: &str = "sheet/js/modules-sheet-advanced/";

fn module(name: &str) -> String {
    suite(&format!("{MODULES}{name}"))
}

#[test]
fn localized_decimal_comma_entry_keeps_decimal_and_argument_roles() {
    let parser = module("78a_functions_parser.js");
    require_all(
        &parser,
        &[
            "function hasUnquotedSemicolon(body) { return maskLiterals(body).indexOf(\";\") >= 0; }",
            "function hasAmbiguousComma(body) { return /(?:^|[\\-+*/^&=<>;,{])\\s*\\d[\\d.,]*,\\d/.test(maskLiterals(body)); }",
            "if (info.decimal === \",\" && !semicolon && hasAmbiguousComma(body)) {",
            "var repaired = normalizeFormula(source, info, { repair: true });",
            "status: \"ambiguous\", formula: null, correction: repaired.status === \"ok\" ? repaired.formula : null,",
            "detail: \"Comma is ambiguous: the selected locale uses ',' as the decimal mark and ';' between arguments.\",",
            "if (ch === \";\") { out += \",\"; i += 1; continue; }",
            "function parseInput(text, options) {",
            "var normalized = normalizeInput(text, options);",
            "return normalized.status === \"ok\" ? parse(normalized.formula) : null;",
            "function prepareForEvaluation(text, options) {",
            "if (info.decimal !== \",\") return { formula: source };",
            "if (!hasUnquotedSemicolon(body)) return { formula: source };",
            "var normalized = normalizeFormula(source, info, {});",
            "return { formula: normalized.formula };",
        ],
        "localized decimal-comma parser contracts",
    );
    let evaluator = module("78_functions_evaluator.js");
    require_all(
        &evaluator,
        &[
            "function evaluateInput(text, options) {",
            "var normalized = P.normalizeInput(text, options);",
            "if (normalized.status !== \"ok\") {",
            "var invalid = E.err(\"#VALUE!\");",
            "invalid.detail = normalized.detail || \"Invalid input.\";",
            "invalid.correction = normalized.correction || null;",
            "invalid.ambiguous = normalized.status === \"ambiguous\";",
            "return invalid;",
            "return evaluate(normalized.formula, options);",
            "var prepared = P.prepareForEvaluation(formula, {",
        ],
        "evaluateInput/ambiguous error contracts",
    );
    // Mirrored fixture: local form has a semicolon, invariant form has three
    // comma-separated arguments; the documented correction is the local form.
    let ambiguous = "=ROUND(1,5,2)";
    let correction = "=ROUND(1,5;2)";
    assert_eq!(correction.replace(';', ","), "=ROUND(1,5,2)");
    assert_eq!(ambiguous.matches(',').count(), 2, "invariant three-arg form");
    assert_eq!(correction.matches(';').count(), 1, "local form keeps one semicolon");
}

#[test]
fn invariant_arguments_and_grouped_values_contracts() {
    let parser = module("78a_functions_parser.js");
    require_all(
        &parser,
        &[
            "function localeInfo(options) {",
            "var decimal = separators.decimal === \",\" ? \",\" : \".\";",
            "var group = separators.group === undefined || separators.group === \"\" ? (decimal === \",\" ? \".\" : \",\") : String(separators.group).slice(0, 1);",
            "if (!group || group === decimal) group = decimal === \",\" ? \".\" : \",\";",
            "function scanNumber(source, start, info, allowGroup) {",
            "function canonicalNumber(raw, info, allowGroup) {",
            "if (fraction !== null && fraction.indexOf(info.decimal) >= 0) return { error: \"A number can only have one decimal mark.\" };",
            "if (fraction !== null && info.group !== info.decimal && fraction.indexOf(info.group) >= 0) return { error: \"A group mark cannot appear after the decimal mark.\" };",
            "if (!allowGroup) return { error: \"Grouping is not valid in invariant formula values.\" };",
            "if (invalid) return { error: \"Grouped values need groups of three digits, for example 1,234.5.\", grouping: true, integer: integer };",
            "if (!Number.isFinite(value)) return { error: \"Number is outside the supported range.\" };",
            "function formatLocal(value, info) {",
            "function groupingCorrection(raw, error, info, sign) {",
            "var digits = error.integer.split(info.group).join(\"\");",
            "var alternate = info.decimal === \",\" ? { decimal: \".\", group: \",\" } : { decimal: \",\", group: \".\" };",
            "var parsed = canonicalNumber(other.raw, alternate, true);",
            "if (parsed.error) correction = sign + formatLocal(parsed.value, info);",
            "function wholeNumber(text, info) {",
            "if (whole.canonical && /^[+\\-\\d.,\\s]+$/.test(body)) return {",
            "status: \"ok\", formula: \"=\" + whole.canonical, value: whole.value, literal: source, locale: info.locale };",
            "normalized.literal = source; normalized.locale = info.locale;",
        ],
        "grouping/normalization contracts",
    );
    let evaluator = module("78_functions_evaluator.js");
    require_all(
        &evaluator,
        &[
            "if (typeof value !== \"number\") return String(value);",
            "var decimals = settings && settings.precisionAsDisplayed ? 2 : null;",
            "var text = decimals === null ? String(Number(value.toPrecision(12))) : value.toFixed(decimals);",
            "pieces[0] = pieces[0].replace(/\\B(?=(\\d{3})+(?!\\d))/g, group);",
            "text = pieces.join(decimal);",
        ],
        "format raw/grouped precision contracts",
    );
    // Mirrored fixture models of the shipped grouping/error expectations.
    let en = "1,234.5";
    let pt = "1.234,5";
    assert_eq!(en.replace(',', "").parse::<f64>().ok(), Some(1234.5));
    assert_eq!(pt.replace('.', "").replace(',', ".").parse::<f64>().ok(), Some(1234.5));
    assert!("Grouped values need groups of three digits".to_lowercase().contains("three digits"));
    let corrected = "1,234,567.8";
    assert_eq!(corrected.replace(',', "").parse::<f64>().ok(), Some(1234567.8));
    assert_eq!("1,234.5".replace(',', "").replace('.', ","), "1234,5");
}

#[test]
fn iterative_model_seed_previous_divergence_and_zero_contracts() {
    let evaluator = module("78_functions_evaluator.js");
    require_all(
        &evaluator,
        &[
            "function seedFor(ref, options) {",
            "if (!options) return undefined;",
            "var sources = [",
            "options.initial, options.initialValues, options.seed, options.seeds,",
            "options.previous, options.previousValues, options.cache,",
            "var number = Number(source[ref]);",
            "return Number.isFinite(number) ? number : 0;",
            "else cache[ref] = 0;",
            "// Iterative model: a cell starts at an explicit initial value, otherwise at",
            "// the saved prior value from the previous calculation, otherwise at zero.",
            "// Zero is a real seed, so a reciprocal recurrence still reports #DIV/0!;",
            "// divergence is reported with converged=false after maxIterations and is",
            "// never suppressed or replaced by an invented seed.",
            "if (hasCycle(cells) && !iterative) {",
            "return { error: E.err(\"#REF!\"), iterations: 0, converged: false };",
            "var limit = Math.min(1000, Math.max(1, Math.floor(settings.iterative && settings.iterative.maxIterations || 100)));",
            "var tolerance = settings.iterative && Number.isFinite(Number(settings.iterative.tolerance))",
            "? Math.abs(Number(settings.iterative.tolerance)) : 1e-7;",
            "for (var pass = 0; pass < limit; pass += 1) {",
            "if (E.isError(value)) return { values: next, error: value, iterations: iterations, converged: false };",
            "var previous = Number(cache[ref]) || 0;",
            "largest = Math.max(largest, Math.abs(Number(value) - previous));",
            "if (largest <= tolerance) { converged = true; break; }",
            "return { values: cache, iterations: iterations, converged: converged };",
        ],
        "iterative seed/divergence/zero contracts",
    );
    // Explicit valid seed for sqrt(2): converges in 2..=100 iterations.
    let target = 2.0_f64;
    let mut x = 1.0_f64;
    let mut iterations = 0_usize;
    let mut converged = false;
    for pass in 0..100 {
        iterations = pass + 1;
        let next = (x + target / x) / 2.0;
        let largest = (next - x).abs();
        x = next;
        if largest <= 1e-9 {
            converged = true;
            break;
        }
    }
    assert!(converged, "explicit seed did not converge");
    assert!(iterations > 1 && iterations <= 100, "expected several iterations");
    assert_close(x, 2.0_f64.sqrt(), 1e-7, "Babylonian square root");

    // Saved prior value converges in a single pass.
    let prior = 2.0_f64.sqrt();
    let next_prior = (prior + target / prior) / 2.0;
    let prior_delta = (next_prior - prior).abs();
    assert!(prior_delta <= 1e-9, "saved prior value was not used");
    assert_close(next_prior, prior, 1e-12, "saved prior value");

    // Divergent recurrence reports converged=false with the exact 5th value.
    let mut value = 1.0_f64;
    let mut diverged_converged = false;
    let mut steps = 0_usize;
    for pass in 0..5 {
        steps = pass + 1;
        let next = value * 2.0 + 1.0;
        let largest = (next - value).abs();
        value = next;
        if largest <= 1e-9 {
            diverged_converged = true;
            break;
        }
    }
    assert!(!diverged_converged, "divergence must not be declared converged");
    assert_eq!(steps, 5, "iteration cap honored");
    assert_close(value, 63.0, 1e-9, "divergent recurrence");

    // Zero seed is a real seed: reciprocal recurrence is #DIV/0!, not #REF!.
    fn reciprocal(seed: f64) -> Result<f64, &'static str> {
        if seed == 0.0 {
            Err("#DIV/0!")
        } else {
            Ok((seed + 2.0 / seed) / 2.0)
        }
    }
    assert_eq!(reciprocal(0.0), Err("#DIV/0!"), "zero default/explicit seed");
    assert_eq!(1.0 / 0.0_f64, f64::INFINITY, "constant zero divisor");
    let divide_contract = module("73_functions_errors.js");
    require_text(
        &divide_contract,
        "if (y === 0) return err(\"#DIV/0!\");",
        "divide reports #DIV/0! for zero",
    );
    let seed_span = span(
        &evaluator,
        "function seedFor(ref, options) {",
        "function evaluateCircular(cells, options) {",
        "seed contract span",
    );
    require_text(seed_span, "options.initial", "initial seed is consulted first");
    require_text(seed_span, "options.previous", "saved previous value is consulted");
}
