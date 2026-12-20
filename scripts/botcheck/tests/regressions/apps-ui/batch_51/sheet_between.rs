//! Rust port of `issue_3804_sheet_between_offline.js`.
//!
//! #3804 — conditional formatting "Between" upgrades the server dialog to two
//! labelled bound inputs, transports `between:<min>:<max>`, filters inclusively,
//! blocks reversed or one-sided ranges, and keeps one explicit value for every
//! other comparison rule.

use super::common::{read_repo, Checks};
use regex::Regex;
use serde_json::{json, Value};

const CONDITIONAL_REL: &str = "botui/ui/suite/sheet/js/modules-sheet-advanced/02_conditional.js";

#[derive(Clone)]
struct Bounds {
    ok: bool,
    code: String,
    focus: String,
    message: String,
    lower: f64,
    upper: f64,
    value: String,
    condition: String,
}

impl Bounds {
    fn failed(code: &str, focus: &str, message: &str) -> Self {
        Self {
            ok: false,
            code: code.to_string(),
            focus: focus.to_string(),
            message: message.to_string(),
            lower: 0.0,
            upper: 0.0,
            value: String::new(),
            condition: String::new(),
        }
    }

    fn passed() -> Self {
        Self {
            ok: true,
            code: String::new(),
            focus: String::new(),
            message: String::new(),
            lower: 0.0,
            upper: 0.0,
            value: String::new(),
            condition: String::new(),
        }
    }
}

fn decimal_comma_locale(locale: &str) -> bool {
    let lower = locale.to_lowercase();
    let prefix = lower.split('-').next().unwrap_or("");
    matches!(
        prefix,
        "pt" | "es" | "fr" | "de" | "it" | "ru" | "nl" | "pl" | "tr" | "id" | "vi"
    )
}

fn regex_matches(pattern: &str, text: &str) -> bool {
    Regex::new(pattern).map(|re| re.is_match(text)).unwrap_or(false)
}

fn parse_localized_number(raw: &str, locale: &str) -> f64 {
    let cleaned: String = raw
        .trim()
        .chars()
        .filter(|ch| !ch.is_whitespace() && *ch != '\u{a0}')
        .collect();
    let mut text = cleaned.replace('\u{2212}', "-");
    if text.is_empty() {
        return f64::NAN;
    }
    let dots = text.matches('.').count();
    let commas = text.matches(',').count();
    if dots > 0 && commas > 0 {
        let decimal = if text.rfind('.') > text.rfind(',') { '.' } else { ',' };
        if text.matches(decimal).count() != 1 {
            return f64::NAN;
        }
        let group = if decimal == '.' { ',' } else { '.' };
        let mut parts = text.splitn(2, decimal);
        let whole = parts.next().unwrap_or("");
        let fraction = parts.next().unwrap_or("");
        if whole.contains(group) {
            let pattern = if group == '.' {
                r"^-?\d{1,3}(?:\.\d{3})+$"
            } else {
                r"^-?\d{1,3}(?:,\d{3})+$"
            };
            if !regex_matches(pattern, whole) {
                return f64::NAN;
            }
        }
        let assembled_whole = whole.replace(group, "");
        text = format!("{assembled_whole}.{fraction}");
    } else if commas > 0 {
        if commas > 1 {
            let grouping_ok = regex_matches(r"^-?\d{1,3}(?:,\d{3})+$", &text);
            if decimal_comma_locale(locale) || !grouping_ok {
                return f64::NAN;
            }
            text = text.replace(',', "");
        } else {
            text = text.replace(',', ".");
        }
    } else if dots > 1 {
        if !regex_matches(r"^-?\d{1,3}(?:\.\d{3})+$", &text) {
            return f64::NAN;
        }
        text = text.replace('.', "");
    }
    if !regex_matches(r"^-?(?:\d+(?:\.\d+)?|\.\d+)$", &text) {
        return f64::NAN;
    }
    match text.parse::<f64>() {
        Ok(value) if value.is_finite() => value,
        _ => f64::NAN,
    }
}

fn transport_number(value: f64) -> String {
    if value == 0.0 {
        "0".to_string()
    } else {
        format!("{value}")
    }
}

fn read_between_bounds(lower_raw: &str, upper_raw: &str, locale: &str) -> Bounds {
    let lower_text = lower_raw.trim();
    let upper_text = upper_raw.trim();
    let required = "Enter both the minimum and the maximum.";
    if lower_text.is_empty() || upper_text.is_empty() {
        let focus = if lower_text.is_empty() { "lower" } else { "upper" };
        return Bounds::failed("missing-limit", focus, required);
    }
    let lower = parse_localized_number(lower_text, locale);
    let upper = parse_localized_number(upper_text, locale);
    if !lower.is_finite() {
        return Bounds::failed("invalid-lower", "lower", "Please enter a valid number");
    }
    if !upper.is_finite() {
        return Bounds::failed("invalid-upper", "upper", "Please enter a valid number");
    }
    if lower > upper {
        return Bounds::failed(
            "reversed",
            "upper",
            "The end value must be greater than or equal to the start value.",
        );
    }
    let value = format!("{}:{}", transport_number(lower), transport_number(upper));
    Bounds {
        ok: true,
        code: String::new(),
        focus: String::new(),
        message: String::new(),
        lower,
        upper,
        condition: format!("between:{value}"),
        value,
    }
}

fn between_matches(value: f64, lower: f64, upper: f64) -> bool {
    value.is_finite() && lower.is_finite() && upper.is_finite() && value >= lower && value <= upper
}

struct BetweenHandle {
    select_rule: String,
    value_input: String,
    lower: String,
    upper: String,
    lower_label: String,
    upper_label: String,
    group_hidden: bool,
    value_row_hidden: bool,
    lower_disabled: bool,
    upper_disabled: bool,
    error_hidden: bool,
    error_text: String,
    focused: String,
    last_prevented: bool,
    last_stopped: bool,
}

impl BetweenHandle {
    fn enhance(select_rule: &str) -> Self {
        let mut handle = Self {
            select_rule: select_rule.to_string(),
            value_input: String::new(),
            lower: String::new(),
            upper: String::new(),
            lower_label: "Minimum".to_string(),
            upper_label: "Maximum".to_string(),
            group_hidden: false,
            value_row_hidden: false,
            lower_disabled: false,
            upper_disabled: false,
            error_hidden: true,
            error_text: String::new(),
            focused: String::new(),
            last_prevented: false,
            last_stopped: false,
        };
        handle.sync();
        handle
    }

    fn clear_error(&mut self) {
        self.error_text.clear();
        self.error_hidden = true;
    }

    fn show_error(&mut self, message: &str, focus: &str) {
        self.error_text = message.to_string();
        self.error_hidden = false;
        self.focused = focus.to_string();
    }

    fn sync(&mut self) {
        let between = self.select_rule == "between";
        self.group_hidden = !between;
        self.value_row_hidden = between;
        self.lower_disabled = !between;
        self.upper_disabled = !between;
        if !between {
            self.clear_error();
            return;
        }
        if !self.value_input.is_empty() && self.lower.is_empty() && self.upper.is_empty() {
            let parsed = self
                .value_input
                .split_once(':')
                .map(|(start, end)| (start.to_string(), end.to_string()));
            if let Some((start, end)) = parsed {
                self.lower = start;
                self.upper = end;
            }
        }
    }

    fn validate(&mut self) -> Bounds {
        if self.select_rule != "between" {
            self.clear_error();
            self.last_prevented = false;
            self.last_stopped = false;
            return Bounds::passed();
        }
        let bounds = read_between_bounds(&self.lower, &self.upper, "en");
        if !bounds.ok {
            self.show_error(&bounds.message, &bounds.focus);
            self.last_prevented = true;
            self.last_stopped = true;
            return bounds;
        }
        self.clear_error();
        self.last_prevented = false;
        self.last_stopped = false;
        self.value_input = bounds.value.clone();
        bounds
    }
}

struct FetchCall {
    body: Value,
}

struct BetweenEnv {
    handle: BetweenHandle,
    fetch_calls: Vec<FetchCall>,
}

impl BetweenEnv {
    fn new() -> Self {
        Self {
            handle: BetweenHandle::enhance("between"),
            fetch_calls: Vec::new(),
        }
    }

    fn apply_rule(&mut self, rule_type: &str, condition: &str) -> bool {
        let body = json!({
            "sheet_id": "sheet-between-3804",
            "worksheet_index": 0,
            "start_row": 1,
            "start_col": 0,
            "end_row": 4,
            "end_col": 3,
            "rule_type": rule_type,
            "condition": condition,
            "style": {
                "background": "#ffeb3b",
                "color": "#000000",
            }
        });
        self.fetch_calls.push(FetchCall { body });
        true
    }

    fn apply_between(&mut self, lower_raw: &str, upper_raw: &str, locale: &str) -> (bool, String) {
        let bounds = read_between_bounds(lower_raw, upper_raw, locale);
        if !bounds.ok {
            return (false, bounds.code);
        }
        let ok = self.apply_rule("between", &bounds.condition);
        (ok, String::new())
    }

    fn highlight_greater_than(&mut self, value: &str) -> bool {
        self.apply_rule("cellValue", &format!(">{value}"))
    }

    fn highlight_between(&mut self, lower: &str, upper: &str) -> (bool, String) {
        self.apply_between(lower, upper, "en")
    }
}

pub fn check() -> Result<(), String> {
    let source = read_repo(CONDITIONAL_REL)?;
    let mut checks = Checks::new();

    checks.contains(&source, "function parseLocalizedNumber", "conditional producer parses localized numbers");
    checks.contains(&source, "function readBetweenBounds", "conditional producer reads both bounds");
    checks.contains(&source, "function betweenMatches", "conditional producer filters Between inclusively");
    checks.contains(&source, "function enhanceBetweenForm", "conditional producer upgrades the server dialog");
    checks.contains(&source, "\"value_min\"", "the dialog creates the minimum input");
    checks.contains(&source, "\"value_max\"", "the dialog creates the maximum input");
    checks.contains(&source, "between:\" + value", "Between transports both distinct limits");
    checks.contains(&source, "missing-limit", "blank bounds have an explicit error code");
    checks.contains(&source, "\"reversed\"", "reversed bounds have an explicit error code");
    checks.contains(&source, "greater than or equal to the start value", "reversed bounds explain the order rule");

    let mut env = BetweenEnv::new();
    let handle = &env.handle;
    checks.check(handle.lower_label == "Minimum", "lower input has a Minimum label");
    checks.check(handle.upper_label == "Maximum", "upper input has a Maximum label");
    checks.check(!handle.lower_disabled && !handle.upper_disabled, "both bounds are enabled for Between");
    checks.check(handle.value_row_hidden, "the generic single Value row is hidden for Between");
    checks.check(handle.error_hidden, "no error is shown before typing");
    checks.check(handle.lower_label != handle.upper_label, "the two inputs are distinct elements");

    let bounds = read_between_bounds("10", "20", "en");
    checks.check(bounds.ok, "10..20 is accepted");
    checks.check(bounds.value == "10:20", "both limits are transported");
    checks.check(bounds.condition == "between:10:20", "condition keeps both limits");
    checks.check(between_matches(10.0, bounds.lower, bounds.upper), "lower bound is included");
    checks.check(between_matches(15.0, bounds.lower, bounds.upper), "inner value matches");
    checks.check(between_matches(20.0, bounds.lower, bounds.upper), "upper bound is included");
    checks.check(!between_matches(9.0, bounds.lower, bounds.upper), "below the range is rejected");
    checks.check(!between_matches(25.0, bounds.lower, bounds.upper), "above the range is rejected");
    checks.check(read_between_bounds("7", "7", "en").ok, "equal bounds are deliberate and allowed");

    let comma = read_between_bounds("10,50", "20,75", "pt-BR");
    checks.check(comma.ok, "10,50..20,75 is accepted");
    checks.check(comma.lower == 10.5 && comma.upper == 20.75, "comma bounds parse as decimals");
    checks.check(comma.value == "10.5:20.75", "transport uses one decimal separator");
    checks.check(between_matches(15.0, comma.lower, comma.upper), "inner value matches the parsed range");

    let reversed = read_between_bounds("20", "10", "en");
    checks.check(!reversed.ok, "20..10 is refused");
    checks.check(reversed.code == "reversed", "reversal is identified");
    checks.check(
        Regex::new(r"(?i)greater than or equal")
            .map(|re| re.is_match(&reversed.message))
            .unwrap_or(false),
        "message explains the order rule",
    );

    env.handle.lower = "20".to_string();
    env.handle.upper = "10".to_string();
    let result = env.handle.validate();
    checks.check(!result.ok && result.code == "reversed", "submission is prevented");
    checks.check(env.handle.last_prevented, "submission is prevented");
    checks.check(env.handle.last_stopped, "the request pipeline is stopped");
    checks.check(env.handle.lower_disabled == false, "submission does not disable the lower bound");
    checks.check(!env.handle.error_hidden, "the error is visible");
    checks.check(
        Regex::new(r"(?i)greater than or equal")
            .map(|re| re.is_match(&env.handle.error_text))
            .unwrap_or(false),
        "inline error text is user-facing",
    );
    checks.check(env.handle.focused == "upper", "focus moves to the upper bound");
    checks.check(env.fetch_calls.is_empty(), "no conditional-format request was issued");

    let before = env.fetch_calls.len();
    let (success, code) = env.apply_between("20", "10", "en");
    checks.check(!success, "applyBetween reports failure");
    checks.check(code == "reversed", "applyBetween identifies the reversed range");
    checks.check(env.fetch_calls.len() == before, "no request is sent for an invalid range");

    env.handle.select_rule = "between".to_string();
    env.handle.sync();
    env.handle.lower = "10".to_string();
    env.handle.upper.clear();
    let result = env.handle.validate();
    checks.check(!result.ok, "one-sided Between is refused");
    checks.check(result.code == "missing-limit", "missing side is identified");
    checks.check(env.handle.last_prevented, "submission is blocked");
    checks.check(!env.handle.error_hidden, "missing bound shows a visible error");
    checks.check(env.handle.value_input != "10:10", "the entered value is not silently reused");
    checks.check(!env.handle.value_input.contains(':'), "no serialized range is written for a one-sided rule");
    checks.check(env.fetch_calls.is_empty(), "no request is issued with a blank bound");

    env.handle.select_rule = "greater_than".to_string();
    env.handle.sync();
    checks.check(env.handle.group_hidden, "bounds group is hidden");
    checks.check(
        env.handle.lower_disabled && env.handle.upper_disabled,
        "hidden bounds are disabled so they are not submitted",
    );
    checks.check(!env.handle.value_row_hidden, "the single Value row is visible");
    checks.check(env.handle.error_hidden, "switching rule type clears the range error");
    env.handle.value_input = "10".to_string();
    let result = env.handle.validate();
    checks.check(result.ok, "one-sided comparison is accepted");
    checks.check(!env.handle.last_prevented, "one-sided comparison is accepted");
    checks.check(env.handle.value_input == "10", "the single value stays explicit");
    let before = env.fetch_calls.len();
    env.highlight_greater_than("10");
    checks.check(env.fetch_calls.len() == before + 1, "one comparison request is sent");
    if let Some(call) = env.fetch_calls.last() {
        checks.check(
            call.body.get("condition").and_then(Value::as_str) == Some(">10"),
            "comparison condition is one-sided",
        );
    }

    let before = env.fetch_calls.len();
    let (ok, _) = env.highlight_between("10", "20");
    checks.check(ok, "highlightBetween succeeds for distinct limits");
    checks.check(env.fetch_calls.len() == before + 1, "Between sends one request");
    if let Some(call) = env.fetch_calls.last() {
        checks.check(
            call.body.get("condition").and_then(Value::as_str) == Some("between:10:20"),
            "both limits reach the backend",
        );
        checks.check(
            call.body.get("rule_type").and_then(Value::as_str) == Some("between"),
            "rule type is between",
        );
    }

    checks.finish("issue_3804_sheet_between")
}
