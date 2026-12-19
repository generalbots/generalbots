use super::support::{require_match, require_text, suite};
use regex::Regex;

fn toggle_sign_expression(expression: &str) -> String {
    let expr = expression.replace('−', "-");
    let wrapped = match Regex::new(r"(?i)\(-((?:\d+(?:\.\d*)?|\.\d+)(?:e[+-]?\d+)?)\)$") {
        Ok(re) => re,
        Err(_) => return expr,
    };
    if let Some(caps) = wrapped.captures(&expr) {
        let whole = match caps.get(0) {
            Some(value) => value,
            None => return expr,
        };
        let inner = match caps.get(1) {
            Some(value) => value.as_str().to_string(),
            None => String::new(),
        };
        return format!("{}{}", &expr[..whole.start()], inner);
    }
    let number_re = match Regex::new(r"(?i)(?:\d+(?:\.\d*)?|\.\d+)(?:e[+-]?\d+)?$") {
        Ok(re) => re,
        Err(_) => return expr,
    };
    let matched = match number_re.find(&expr) {
        Some(value) => value,
        None => return format!("{expr}(-"),
    };
    let number = matched.as_str();
    let before = &expr[..matched.start()];
    if before.ends_with("(-") {
        return format!("{}{}", &before[..before.len() - 2], number);
    }
    if before == "-" {
        return number.to_string();
    }
    if before.ends_with('-') {
        let truncated = &before[..before.len() - 1];
        let previous = truncated.chars().last();
        if before.len() == 1
            || matches!(previous, Some('+') | Some('*') | Some('/') | Some('%') | Some('^') | Some('(') | Some('-'))
        {
            return format!("{truncated}{number}");
        }
    }
    format!("{before}(-{number})")
}

#[test]
fn calculator_sign_toggle_matches_every_expression_case() {
    let source = suite("calculator/modules/03_events.js");
    require_match(
        &source,
        r"function toggleSignExpression\(expression\)",
        "calculator sign toggle helper exists",
    );
    require_text(
        &source,
        "app.toggleSignExpression = toggleSignExpression",
        "sign toggle helper is exported",
    );

    let cases = [
        ("12-3", "12-(-3)"),
        ("12+3", "12+(-3)"),
        ("3", "(-3)"),
        ("12-(-3)", "12-3"),
        ("(-3)", "3"),
        ("-3", "3"),
        ("12*-3", "12*3"),
        (".5", "(-.5)"),
    ];
    for (input, expected) in cases {
        let actual = toggle_sign_expression(input);
        assert_eq!(
            actual, expected,
            "{input} toggles to {expected}"
        );
    }
}
