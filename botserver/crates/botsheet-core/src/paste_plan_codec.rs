//! Request codec and dispatch for the shared rectangular-paste protocol
//! (#4836). Response encoding/decoding lives in `paste_plan_response.rs` to
//! keep each module focused and bounded.

use crate::paste_plan::{
    plan_rectangular_paste, PasteCell, PasteMode, PastePlanRequest, PasteRefusal,
};
use crate::paste_plan_response::{parse_u32, unescape_field, write_refusal, REQUEST_HEADER};
use crate::paste_text::decode_tabular_text;

pub use crate::paste_plan_response::{
    decode_decode_response, decode_plan_response, encode_decode_response, encode_plan_response,
    escape_field, DecodeOutcome, PlanOutcome, RESPONSE_HEADER,
};

pub fn encode_decode_request(text: &str) -> String {
    let mut out = String::new();
    out.push_str(REQUEST_HEADER);
    out.push_str("\nOP\tdecode\nTEXT\t");
    out.push_str(&escape_field(text));
    out.push('\n');
    out
}

pub fn encode_plan_request(request: &PastePlanRequest) -> String {
    let mut out = String::new();
    out.push_str(REQUEST_HEADER);
    out.push_str("\nOP\tplan\nMETA\t");
    out.push_str(request.mode.as_str());
    out.push('\t');
    out.push_str(&request.source_start_row.to_string());
    out.push('\t');
    out.push_str(&request.source_start_col.to_string());
    out.push('\t');
    out.push_str(&request.dest_start_row.to_string());
    out.push('\t');
    out.push_str(&request.dest_start_col.to_string());
    out.push('\t');
    out.push_str(&request.rows.to_string());
    out.push('\t');
    out.push_str(&request.cols.to_string());
    out.push('\n');
    for cell in &request.cells {
        out.push_str("CELL\t");
        out.push_str(&cell.row_offset.to_string());
        out.push('\t');
        out.push_str(&cell.col_offset.to_string());
        out.push('\t');
        out.push_str(&escape_field(&cell.value));
        out.push('\t');
        if let Some(formula) = &cell.formula {
            out.push_str(&escape_field(formula));
        }
        out.push('\t');
        if let Some(style) = &cell.style {
            out.push_str(&escape_field(style));
        }
        out.push('\n');
    }
    out
}

fn decode_plan_request_with_mode(
    input: &str,
) -> Result<Result<PastePlanRequest, PasteRefusal>, String> {
    let mut lines = input.lines();
    let header = lines.next().ok_or_else(|| "malformed-encoding".to_string())?;
    if header != REQUEST_HEADER {
        return Err("malformed-encoding".to_string());
    }
    let op = lines.next().ok_or_else(|| "malformed-encoding".to_string())?;
    if op != "OP\tplan" {
        return Err("malformed-encoding".to_string());
    }
    let mut mode: Option<Result<PasteMode, PasteRefusal>> = None;
    let mut meta: Option<(u32, u32, u32, u32, u32, u32)> = None;
    let mut cells: Vec<PasteCell> = Vec::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        match fields.first().copied() {
            Some("META") => {
                if fields.len() != 8 || meta.is_some() || mode.is_some() {
                    return Err("malformed-encoding".to_string());
                }
                mode = Some(PasteMode::parse(fields[1]));
                meta = Some((
                    parse_u32(fields[2])?,
                    parse_u32(fields[3])?,
                    parse_u32(fields[4])?,
                    parse_u32(fields[5])?,
                    parse_u32(fields[6])?,
                    parse_u32(fields[7])?,
                ));
            }
            Some("CELL") => {
                if fields.len() != 6 {
                    return Err("malformed-encoding".to_string());
                }
                cells.push(PasteCell {
                    row_offset: parse_u32(fields[1])?,
                    col_offset: parse_u32(fields[2])?,
                    value: unescape_field(fields[3])?,
                    formula: if fields[4].is_empty() {
                        None
                    } else {
                        Some(unescape_field(fields[4])?)
                    },
                    style: if fields[5].is_empty() {
                        None
                    } else {
                        Some(unescape_field(fields[5])?)
                    },
                });
            }
            _ => return Err("malformed-encoding".to_string()),
        }
    }
    let mode = mode.ok_or_else(|| "malformed-encoding".to_string())?;
    let (source_row, source_col, dest_row, dest_col, rows, cols) =
        meta.ok_or_else(|| "malformed-encoding".to_string())?;
    match mode {
        Err(refusal) => Ok(Err(refusal)),
        Ok(mode) => Ok(Ok(PastePlanRequest {
            mode,
            source_start_row: source_row,
            source_start_col: source_col,
            dest_start_row: dest_row,
            dest_start_col: dest_col,
            rows,
            cols,
            cells,
        })),
    }
}

pub fn decode_plan_request(input: &str) -> Result<PastePlanRequest, String> {
    match decode_plan_request_with_mode(input)? {
        Ok(request) => Ok(request),
        Err(refusal) => Err(refusal.code().to_string()),
    }
}

/// Dispatches one bounded `gb-sheet-paste-v1` request line block.
pub fn process_paste_text(input: &str) -> Result<String, String> {
    let first_line = input.lines().next().unwrap_or("");
    if first_line != REQUEST_HEADER {
        return Err("malformed-encoding".to_string());
    }
    if input.lines().nth(1) == Some("OP\tdecode") {
        let text_line = input
            .lines()
            .skip(2)
            .find(|line| !line.is_empty())
            .ok_or_else(|| "malformed-encoding".to_string())?;
        let fields: Vec<&str> = text_line.split('\t').collect();
        if fields.len() != 2 || fields.first().copied() != Some("TEXT") {
            return Err("malformed-encoding".to_string());
        }
        let text = unescape_field(fields.get(1).copied().unwrap_or(""))?;
        let response = match decode_tabular_text(&text) {
            Ok(grid) => encode_decode_response(Ok(&grid)),
            Err(refusal) => encode_decode_response(Err(&refusal)),
        };
        return Ok(response);
    }
    if input.lines().nth(1) == Some("OP\tplan") {
        return match decode_plan_request_with_mode(input)? {
            Err(refusal) => {
                let mut out = String::new();
                write_refusal(&mut out, refusal.code(), &refusal.detail());
                Ok(out)
            }
            Ok(request) => {
                let response = match plan_rectangular_paste(&request) {
                    Ok(plan) => encode_plan_response(Ok(&plan)),
                    Err(refusal) => encode_plan_response(Err(&refusal)),
                };
                Ok(response)
            }
        };
    }
    Err("malformed-encoding".to_string())
}
