//! Response decoder for the shared typed pivot-cache protocol (#4838).
//!
//! Kept beside the codec so native parity tests can round-trip the exact
//! bytes emitted by the WASM/JS workers without bloating the encoder module.

use super::pivot_cache_codec::{
    decode_plan_body, parse_columns, unescape_field, PIVOT_RESPONSE_HEADER,
};
use crate::types::pivot_cache::PivotCachePlan;

/// Decoded response: either a concrete plan, a validation acknowledgement or
/// an explicit refusal carrying a stable code.
#[derive(Debug, Clone, PartialEq)]
pub enum PivotOutcome {
    Plan(PivotCachePlan),
    Validated,
    Refused { code: String, detail: String },
}

/// Decodes a response produced by `process_pivot_text` or the WASM/JS
/// workers. Used by parity tests and the browser-side fixture checks.
pub fn decode_pivot_response(input: &str) -> Result<PivotOutcome, String> {
    let mut lines = input.lines();
    if lines.next() != Some(PIVOT_RESPONSE_HEADER) {
        return Err("malformed-encoding".to_string());
    }
    let status = lines.next().ok_or_else(|| "malformed-encoding".to_string())?;
    let tokens: Vec<&str> = status.split('\t').collect();
    match tokens.as_slice() {
        ["STATUS", "refused", code, detail] => Ok(PivotOutcome::Refused {
            code: (*code).to_string(),
            detail: unescape_field(detail)?,
        }),
        ["STATUS", "ok"] => {
            let rest: Vec<&str> = lines.filter(|line| !line.is_empty()).collect();
            if rest.is_empty() {
                return Ok(PivotOutcome::Validated);
            }
            let mut columns: Option<usize> = None;
            let mut body: Vec<&str> = Vec::new();
            for line in rest {
                let fields: Vec<&str> = line.split('\t').collect();
                if fields.first().copied() == Some("COLS") {
                    if fields.len() != 2 || columns.is_some() {
                        return Err("malformed-encoding".to_string());
                    }
                    columns = Some(parse_columns(fields[1])?);
                } else {
                    body.push(line);
                }
            }
            let columns = columns.ok_or_else(|| "malformed-encoding".to_string())?;
            let plan = decode_plan_body(body.into_iter(), columns)?;
            Ok(PivotOutcome::Plan(plan))
        }
        _ => Err("malformed-encoding".to_string()),
    }
}

