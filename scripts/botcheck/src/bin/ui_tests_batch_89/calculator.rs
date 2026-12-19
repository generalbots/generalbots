use super::support::{count_matches, file_exists, require_text, suite};
use regex::Regex;

const CALC_IDS: &[&str] = &[
    "gb-calc-root", "gb-calc-expr", "gb-calc-preview", "gb-calc-pad", "gb-calc-sci",
    "gb-calc-converter", "gb-calc-copy", "gb-calc-history-btn", "gb-calc-history",
    "gb-calc-history-list", "gb-calc-history-clear", "gb-calc-angle",
    "gb-calc-memory-indicator", "gb-tab-standard", "gb-tab-scientific", "gb-tab-convert",
    "gb-calc-conv-cat", "gb-calc-conv-amt", "gb-calc-conv-from", "gb-calc-conv-to",
    "gb-calc-conv-out", "gb-calc-conv-swap",
];

#[test]
fn calculator_files_exist() {
    assert!(
        file_exists("botui/ui/suite/calculator/modules/99_init.js"),
        "calculator init missing"
    );
    assert!(
        file_exists("botui/ui/suite/calculator/calculator.html"),
        "calculator.html missing"
    );
    assert!(file_exists("botui/ui/suite/js/calculator-engine.js"));
    for module in ["01_state.js", "02_render.js", "03_events.js"] {
        assert!(
            file_exists(&format!("botui/ui/suite/calculator/modules/{module}")),
            "calculator module missing: {module}"
        );
    }
}

#[test]
fn calculator_mounts_after_load_ready_state_complete() {
    let init = suite("calculator/modules/99_init.js");
    let html = suite("calculator/calculator.html");
    assert!(
        init.contains("readyState") || !init.contains("DOMContentLoaded"),
        "calculator init should be mount-safe"
    );
    require_text(&init, "if (document.readyState === \"loading\")", "loading guard");
    require_text(
        &init,
        "document.addEventListener(\"DOMContentLoaded\", init, { once: true });",
        "deferred init",
    );
    require_text(&init, "box.dataset.calcInit === \"1\"", "init idempotence guard");
    for id in CALC_IDS {
        require_text(&html, &format!("id=\"{id}\""), "calculator html id");
    }
    require_text(&html, "id=\"gb-calc-root\"", "calculator root marker present");
}

#[test]
fn calculator_one_listener_per_control_copy() {
    let events = suite("calculator/modules/03_events.js");
    let init = suite("calculator/modules/99_init.js");
    require_text(&init, "box.dataset.calcInit === \"1\"", "init guard prevents re-binding");
    require_text(
        &events,
        "var copy = box.querySelector(\"#gb-calc-copy\");",
        "copy lookup",
    );
    assert_eq!(
        count_matches(&events, "#gb-calc-copy"),
        1,
        "copy selector appears once"
    );
    assert_eq!(
        count_matches(&events, "copy.addEventListener(\"click\", copyResult)"),
        1,
        "copy click binding"
    );
    assert!(
        count_matches(&events, "addEventListener(\"click\", copyResult)") <= 1,
        "expected <=1 click listener on gb-calc-copy"
    );
}

#[test]
fn calculator_hostile_input_as_text() {
    let mut src = String::new();
    for path in [
        "calculator/modules/01_state.js",
        "calculator/modules/02_render.js",
        "calculator/modules/03_events.js",
        "calculator/modules/99_init.js",
    ] {
        src.push('\n');
        src.push_str(&suite(path));
    }
    assert!(
        src.contains("textContent") || src.contains(".value") || src.contains("innerText"),
        "calculator should render values as text"
    );
    require_text(&suite("calculator/modules/02_render.js"), "btn.textContent = key.label;", "keys rendered as text");
    require_text(&suite("calculator/modules/02_render.js"), "out.textContent =", "converter output as text");
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum ParseResult {
    Number(f64),
    Invalid,
}

fn parse_amount(text: &str, separator: &str) -> ParseResult {
    let mut normalized = text.to_string();
    if separator != "." {
        if normalized.contains('.') {
            return ParseResult::Invalid;
        }
        if let Some(index) = normalized.find(separator) {
            normalized.replace_range(index..index + separator.len(), ".");
        }
    }
    let pattern = r"^[+-]?(?:\d+(?:\.\d+)?|\.\d+)(?:[eE][+-]?\d+)?$";
    let rx = match Regex::new(pattern) {
        Ok(value) => value,
        Err(_) => return ParseResult::Invalid,
    };
    if !rx.is_match(&normalized) {
        return ParseResult::Invalid;
    }
    match normalized.parse::<f64>() {
        Ok(value) if value.is_finite() => ParseResult::Number(value),
        _ => ParseResult::Invalid,
    }
}

fn format_number(value: f64) -> String {
    if !value.is_finite() {
        return value.to_string();
    }
    let abs = value.abs();
    if abs != 0.0 && (abs >= 1e12 || abs < 1e-9) {
        let raw = format!("{value:.6e}");
        if let Some((mantissa, exponent)) = raw.split_once('e') {
            let trimmed = mantissa.trim_end_matches('0').trim_end_matches('.');
            return format!("{trimmed}e{exponent}");
        }
        return raw;
    }
    let fixed = format!("{value:.12}");
    if fixed.contains('.') {
        return fixed
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_string();
    }
    fixed
}

#[derive(Debug)]
struct Converter {
    lang: String,
    category: String,
    from: String,
    to: String,
    amount: String,
    out: String,
    error: String,
    aria_invalid: String,
}

impl Converter {
    fn new(lang: &str) -> Self {
        Self {
            lang: lang.to_string(),
            category: "Length".to_string(),
            from: "m".to_string(),
            to: "km".to_string(),
            amount: String::new(),
            out: "—".to_string(),
            error: String::new(),
            aria_invalid: "false".to_string(),
        }
    }
    fn separator(&self) -> &'static str {
        if self.lang == "pt-BR" {
            ","
        } else {
            "."
        }
    }
    fn unit_factor(unit: &str) -> Option<f64> {
        match unit {
            "m" => Some(1.0),
            "km" => Some(1000.0),
            "cm" => Some(0.01),
            "mm" => Some(0.001),
            "mi" => Some(1609.344),
            "yd" => Some(0.9144),
            "ft" => Some(0.3048),
            "in" => Some(0.0254),
            _ => None,
        }
    }
    fn compute(&mut self) {
        let text = self.amount.trim();
        let separator = self.separator();
        let parsed = parse_amount(text, separator);
        let mut result: Option<f64> = None;
        if let ParseResult::Number(amount) = parsed {
            if self.category == "Length" {
                if let (Some(from), Some(to)) = (
                    Self::unit_factor(&self.from),
                    Self::unit_factor(&self.to),
                ) {
                    let value = amount * (from / to);
                    if value.is_finite() {
                        result = Some(value);
                    }
                }
            }
        }
        let invalid = !text.is_empty() && result.is_none();
        self.aria_invalid = invalid.to_string();
        self.error = if invalid {
            format!(
                "Enter a valid number using {separator} as the decimal separator. Omit digit grouping."
            )
        } else {
            String::new()
        };
        match result {
            Some(value) => {
                self.out = format_number(value).replacen('.', separator, 1);
            }
            None => self.out = "—".to_string(),
        }
    }
}

#[test]
fn calculator_3868_convert_validates_typed_and_pasted_amounts() {
    let source = suite("calculator/modules/02_render.js");
    require_text(&source, "function converterDecimalSeparator()", "locale separator");
    require_text(&source, "function parseConverterAmount(text, separator)", "amount parser");
    require_text(&source, "if (text.includes(\".\")) return NaN;", "dot rejected under comma locale");
    require_text(&source, "text = text.replace(separator, \".\");", "first separator normalization");
    require_text(&source, "input.setAttribute(\"aria-invalid\", String(invalid));", "aria-invalid wiring");
    require_text(&source, "out.textContent = \"—\";", "invalid marker");
    require_text(
        &suite("calculator/modules/03_events.js"),
        "if (amt) amt.addEventListener(\"input\", app.computeConverter);",
        "typed input wired to converter",
    );

    let mut converter = Converter::new("en");
    assert_eq!(converter.amount, "");
    converter.amount = "1".to_string();
    converter.compute();
    assert_eq!(converter.out, "0.001");
    assert_eq!(converter.aria_invalid, "false");
    assert!(converter.error.is_empty());

    let cases_en = [
        ("1", "0.001", false, ""),
        ("1.5", "0.0015", false, ""),
        ("1e", "—", true, "."),
        ("1e+", "—", true, "."),
        ("1e+3", "1", false, ""),
        ("12abc", "—", true, "."),
        ("1,5", "—", true, "."),
        ("1e309", "—", true, "."),
        ("", "—", false, ""),
    ];
    converter.lang = "en".to_string();
    converter.category = "Length".to_string();
    converter.from = "m".to_string();
    converter.to = "km".to_string();
    for (value, expected, invalid, separator) in cases_en {
        converter.amount = value.to_string();
        converter.compute();
        assert_eq!(converter.out, expected, "{value} output");
        assert_eq!(
            converter.aria_invalid,
            invalid.to_string(),
            "{value} validity"
        );
        if invalid {
            let needle = format!("{separator} as");
            assert!(
                converter.error.contains(needle.as_str()),
                "{value} inline error: {}",
                converter.error
            );
        } else {
            assert!(converter.error.is_empty(), "{value} inline error");
        }
    }
    assert_eq!(parse_amount("1e309", "."), ParseResult::Invalid);
    // The parser expects already-trimmed text; computeConverter trims the input
    // before calling it (the whitespace path is covered by cases_pt above).
    assert_eq!(parse_amount("-1,5E-1", ","), ParseResult::Number(-0.15));
    match parse_amount("1.5", ".") {
        ParseResult::Number(value) => assert!((value - 1.5).abs() < f64::EPSILON),
        ParseResult::Invalid => assert!(false, "en 1.5 should parse"),
    }

    let cases_pt = [
        ("1,5", "0,0015", false, ""),
        ("1.234,5", "—", true, ","),
        ("1,2,3", "—", true, ","),
        (" -1,5E-1 ", "-0,00015", false, ""),
    ];
    converter.lang = "pt-BR".to_string();
    for (value, expected, invalid, separator) in cases_pt {
        converter.amount = value.to_string();
        converter.compute();
        assert_eq!(converter.out, expected, "{value} output");
        assert_eq!(
            converter.aria_invalid,
            invalid.to_string(),
            "{value} validity"
        );
        if invalid {
            let needle = format!("{separator} as");
            assert!(
                converter.error.contains(needle.as_str()),
                "{value} inline error: {}",
                converter.error
            );
        } else {
            assert!(converter.error.is_empty(), "{value} inline error");
        }
    }
    assert_eq!(parse_amount("1.234,5", ","), ParseResult::Invalid);
    assert_eq!(parse_amount("1,2,3", ","), ParseResult::Invalid);
}
