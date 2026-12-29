//! Bounded text codec for the shared cell-validation evaluator (#4834).
//!
//! Native tests and the browser Web Worker use the same
//! `gb-sheet-validation-v1` lines so parity checks compare identical bytes.

use super::validation::{
    evaluate_cell_rule, NormalizedRule, RuleKind, RuleOperator, RuleOutcome, RuleValue,
};

pub const VALIDATION_PROTOCOL_HEADER: &str = "gb-sheet-validation-v1";
const FIELD_SEP: char = '\t';
const VALUE_SEP: char = '\u{1e}';

/// One evaluation request: an address for diagnostics plus the normalized
/// rule, blank policy and typed proposed value.
#[derive(Debug, Clone, PartialEq)]
pub struct ValidationRequest {
    pub address: String,
    pub allow_blank: bool,
    pub rule: NormalizedRule,
    pub value: RuleValue,
}

/// One evaluation response paired with its input address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationResponse {
    pub address: String,
    pub outcome: RuleOutcome,
}

pub fn escape_field(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '%' => out.push_str("%25"),
            '\t' => out.push_str("%09"),
            '\n' => out.push_str("%0A"),
            '\r' => out.push_str("%0D"),
            '\u{1e}' => out.push_str("%1E"),
            _ => out.push(ch),
        }
    }
    out
}

pub fn unescape_field(value: &str) -> Result<String, String> {
    let mut bytes: Vec<u8> = Vec::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(ch) = chars.next() {
        if ch != '%' {
            let mut buffer = [0u8; 4];
            bytes.extend_from_slice(ch.encode_utf8(&mut buffer).as_bytes());
            continue;
        }
        let high = chars.next().ok_or_else(|| "truncated escape".to_string())?;
        let low = chars.next().ok_or_else(|| "truncated escape".to_string())?;
        let text: String = [high, low].iter().collect();
        let byte = u8::from_str_radix(&text, 16).map_err(|_| "invalid escape".to_string())?;
        bytes.push(byte);
    }
    String::from_utf8(bytes).map_err(|_| "invalid escaped text".to_string())
}

fn encode_operator(operator: RuleOperator) -> &'static str {
    match operator {
        RuleOperator::Any => "any",
        RuleOperator::Between => "between",
        RuleOperator::NotBetween => "not_between",
        RuleOperator::GreaterThan => ">",
        RuleOperator::GreaterThanOrEqual => ">=",
        RuleOperator::LessThan => "<",
        RuleOperator::LessThanOrEqual => "<=",
        RuleOperator::Equal => "=",
        RuleOperator::NotEqual => "<>",
        RuleOperator::Unsupported => "unsupported",
    }
}

fn decode_operator(text: &str) -> Result<RuleOperator, String> {
    match text {
        "any" => Ok(RuleOperator::Any),
        "between" => Ok(RuleOperator::Between),
        "not_between" => Ok(RuleOperator::NotBetween),
        ">" => Ok(RuleOperator::GreaterThan),
        ">=" => Ok(RuleOperator::GreaterThanOrEqual),
        "<" => Ok(RuleOperator::LessThan),
        "<=" => Ok(RuleOperator::LessThanOrEqual),
        "=" => Ok(RuleOperator::Equal),
        "<>" => Ok(RuleOperator::NotEqual),
        "unsupported" => Ok(RuleOperator::Unsupported),
        _ => Err("unknown operator token".to_string()),
    }
}

fn encode_value(value: &RuleValue) -> (&'static str, String) {
    match value {
        RuleValue::Empty => ("empty", String::new()),
        RuleValue::Number(number) => ("number", format!("{:016x}", number.to_bits())),
        RuleValue::Text(text) => ("text", escape_field(text)),
        RuleValue::Bool(flag) => ("bool", if *flag { "1" } else { "0" }.to_string()),
        RuleValue::Error(error) => ("error", escape_field(error)),
    }
}

fn decode_value(kind: &str, payload: &str) -> Result<RuleValue, String> {
    match kind {
        "empty" => Ok(RuleValue::Empty),
        "number" => {
            let bits = u64::from_str_radix(payload, 16).map_err(|_| "invalid number".to_string())?;
            Ok(RuleValue::Number(f64::from_bits(bits)))
        }
        "text" => Ok(RuleValue::Text(unescape_field(payload)?)),
        "bool" => match payload {
            "1" => Ok(RuleValue::Bool(true)),
            "0" => Ok(RuleValue::Bool(false)),
            _ => Err("invalid boolean".to_string()),
        },
        "error" => Ok(RuleValue::Error(unescape_field(payload)?)),
        _ => Err("unknown value kind".to_string()),
    }
}

fn encode_optional(value: &Option<String>) -> String {
    value.as_deref().map(escape_field).unwrap_or_default()
}

fn decode_optional(field: &str) -> Result<Option<String>, String> {
    if field.is_empty() {
        Ok(None)
    } else {
        unescape_field(field).map(Some)
    }
}

fn encode_kind(kind: &RuleKind, separator: char) -> (String, String, String, String) {
    match kind {
        RuleKind::Any => ("any".to_string(), String::new(), String::new(), String::new()),
        RuleKind::Number => ("number".to_string(), String::new(), String::new(), String::new()),
        RuleKind::Integer => ("integer".to_string(), String::new(), String::new(), String::new()),
        RuleKind::Date => ("date".to_string(), String::new(), String::new(), String::new()),
        RuleKind::TextLength => (
            "text_length".to_string(),
            String::new(),
            String::new(),
            String::new(),
        ),
        RuleKind::Unresolved { code, detail } => (
            "unresolved".to_string(),
            escape_field(code),
            escape_field(detail),
            String::new(),
        ),
        RuleKind::List { allowed } => (
            "list".to_string(),
            String::new(),
            String::new(),
            allowed
                .iter()
                .map(|item| escape_field(item))
                .collect::<Vec<_>>()
                .join(&separator.to_string()),
        ),
    }
}

pub fn encode_validation_request(request: &ValidationRequest) -> String {
    let (kind, code, detail, allowed) = encode_kind(&request.rule.kind, VALUE_SEP);
    let (value_kind, value_payload) = encode_value(&request.value);
    let fields = [
        "E".to_string(),
        escape_field(&request.address),
        if request.allow_blank { "1" } else { "0" }.to_string(),
        if request.rule.advisory { "1" } else { "0" }.to_string(),
        kind,
        code,
        detail,
        encode_operator(request.rule.operator).to_string(),
        encode_optional(&request.rule.value1),
        encode_optional(&request.rule.value2),
        encode_optional(&request.rule.error_message),
        allowed,
        value_kind.to_string(),
        value_payload,
    ];
    fields.join(&FIELD_SEP.to_string())
}

pub fn decode_validation_request(line: &str) -> Result<ValidationRequest, String> {
    let fields: Vec<&str> = line.split(FIELD_SEP).collect();
    if fields.len() != 14 || fields[0] != "E" {
        return Err("malformed validation request".to_string());
    }
    let address = unescape_field(fields[1])?;
    let allow_blank = fields[2] == "1";
    let advisory = fields[3] == "1";
    let kind = match fields[4] {
        "any" => RuleKind::Any,
        "number" => RuleKind::Number,
        "integer" => RuleKind::Integer,
        "date" => RuleKind::Date,
        "text_length" => RuleKind::TextLength,
        "list" => {
            let allowed = if fields[11].is_empty() {
                Vec::new()
            } else {
                fields[11]
                    .split(VALUE_SEP)
                    .map(unescape_field)
                    .collect::<Result<Vec<_>, _>>()?
            };
            RuleKind::List { allowed }
        }
        "unresolved" => {
            let code = unescape_field(fields[5])?;
            let detail = unescape_field(fields[6])?;
            let code: &'static str = match code.as_str() {
                "list_unresolved" => "list_unresolved",
                "unsupported_rule_kind" => "unsupported_rule_kind",
                _ => "unsupported_rule_kind",
            };
            let detail: &'static str = match detail.as_str() {
                "dynamic list source requires native evaluation" => {
                    "dynamic list source requires native evaluation"
                }
                "list rule has no literal values" => "list rule has no literal values",
                _ => "unsupported validation rule type",
            };
            RuleKind::Unresolved { code, detail }
        }
        _ => return Err("unknown rule kind token".to_string()),
    };
    let operator = decode_operator(fields[7])?;
    let rule = NormalizedRule {
        kind,
        operator,
        value1: decode_optional(fields[8])?,
        value2: decode_optional(fields[9])?,
        advisory,
        error_message: decode_optional(fields[10])?,
    };
    let value = decode_value(fields[12], fields[13])?;
    Ok(ValidationRequest {
        address,
        allow_blank,
        rule,
        value,
    })
}

pub fn encode_validation_response(response: &ValidationResponse) -> String {
    let (status, reason, advisory, message) = match &response.outcome {
        RuleOutcome::Accepted => ("accepted", "", false, None),
        RuleOutcome::Rejected {
            reason,
            message,
            advisory,
        } => ("rejected", *reason, *advisory, message.clone()),
        RuleOutcome::Unresolved { reason, message } => {
            ("unresolved", *reason, false, Some(message.clone()))
        }
    };
    [
        escape_field(&response.address),
        status.to_string(),
        reason.to_string(),
        if advisory { "1" } else { "0" }.to_string(),
        escape_field(message.as_deref().unwrap_or("")),
    ]
    .join(&FIELD_SEP.to_string())
}

pub fn decode_validation_response(line: &str) -> Result<ValidationResponse, String> {
    let fields: Vec<&str> = line.split(FIELD_SEP).collect();
    if fields.len() != 5 {
        return Err("malformed validation response".to_string());
    }
    let address = unescape_field(fields[0])?;
    let reason = match fields[2] {
        "" => "invalid_value",
        "not_in_list" => "not_in_list",
        "not_a_number" => "not_a_number",
        "not_an_integer" => "not_an_integer",
        "not_a_date" => "not_a_date",
        "out_of_range" => "out_of_range",
        "blank_not_allowed" => "blank_not_allowed",
        "list_unresolved" => "list_unresolved",
        "unsupported_rule_kind" => "unsupported_rule_kind",
        "formula_requires_native" => "formula_requires_native",
        "invalid_operator" => "invalid_operator",
        "invalid_bound" => "invalid_bound",
        "missing_bound" => "missing_bound",
        _ => "invalid_value",
    };
    let message = unescape_field(fields[4])?;
    let message = if message.is_empty() {
        None
    } else {
        Some(message)
    };
    let outcome = match fields[1] {
        "accepted" => RuleOutcome::Accepted,
        "rejected" => RuleOutcome::Rejected {
            reason,
            message,
            advisory: fields[3] == "1",
        },
        "unresolved" => RuleOutcome::Unresolved {
            reason,
            message: message.unwrap_or_else(|| "Validation rule cannot be evaluated".to_string()),
        },
        _ => return Err("unknown validation status".to_string()),
    };
    Ok(ValidationResponse { address, outcome })
}

/// Encodes a bounded batch request (`header`, then one `E` line per cell).
pub fn encode_validation_batch(requests: &[ValidationRequest]) -> String {
    let mut out = String::from(VALIDATION_PROTOCOL_HEADER);
    out.push('\n');
    for request in requests {
        out.push_str(&encode_validation_request(request));
        out.push('\n');
    }
    out
}

/// Decodes and evaluates a bounded batch, returning the response batch text.
pub fn evaluate_validation_batch_text(input: &str) -> Result<String, String> {
    let mut lines = input.lines();
    if lines.next() != Some(VALIDATION_PROTOCOL_HEADER) {
        return Err("unsupported validation protocol".to_string());
    }
    let mut out = String::from(VALIDATION_PROTOCOL_HEADER);
    out.push('\n');
    let mut count = 0usize;
    for line in lines {
        if line.is_empty() {
            continue;
        }
        count += 1;
        if count > 10_000 {
            return Err("validation batch exceeds the limit".to_string());
        }
        let request = decode_validation_request(line)?;
        let outcome = evaluate_cell_rule(&request.rule, &request.value, request.allow_blank);
        let response = ValidationResponse {
            address: request.address,
            outcome,
        };
        out.push_str(&encode_validation_response(&response));
        out.push('\n');
    }
    Ok(out)
}
