//! Bounded text protocol for the shared rectangular-paste decoder/planner
//! (#4836).
//!
//! Native tests and the browser Web Worker exchange deterministic
//! `gb-sheet-paste-v1` requests and `gb-sheet-paste-response-v1` replies. Both
//! `decode` (raw tabular text) and `plan` (typed cells) operations return typed
//! refusals instead of panicking, and never report a saved write.

use crate::paste_plan::{
    plan_rectangular_paste, FieldPlan, PasteCell, PasteMode, PastePlan, PastePlanRequest,
    PasteRefusal, MAX_PASTE_CELLS, MAX_PASTE_DIMENSION,
};
use crate::paste_text::{decode_tabular_text, DecodedGrid};

pub const REQUEST_HEADER: &str = "gb-sheet-paste-v1";
pub const RESPONSE_HEADER: &str = "gb-sheet-paste-response-v1";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlanOutcome {
    Plan(PastePlan),
    Refused { code: String, detail: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DecodeOutcome {
    Grid(DecodedGrid),
    Refused { code: String, detail: String },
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

fn parse_u32(text: &str) -> Result<u32, String> {
    text.parse::<u32>()
        .map_err(|_| "malformed-encoding".to_string())
}

fn write_refusal(out: &mut String, code: &str, detail: &str) {
    out.push_str(RESPONSE_HEADER);
    out.push_str("\nSTATUS\trefused\t");
    out.push_str(&escape_field(code));
    out.push('\t');
    out.push_str(&escape_field(detail));
    out.push('\n');
}

fn encode_plan_ok(out: &mut String, plan: &PastePlan) {
    out.push_str("DIMS\t");
    out.push_str(plan.mode.as_str());
    out.push('\t');
    out.push_str(&plan.rows.to_string());
    out.push('\t');
    out.push_str(&plan.cols.to_string());
    out.push('\t');
    out.push_str(&plan.dest_start_row.to_string());
    out.push('\t');
    out.push_str(&plan.dest_start_col.to_string());
    out.push('\t');
    out.push_str(&plan.dest_end_row.to_string());
    out.push('\t');
    out.push_str(&plan.dest_end_col.to_string());
    out.push('\n');
    for cell in &plan.cells {
        out.push_str("CELL\t");
        out.push_str(&cell.dest_row.to_string());
        out.push('\t');
        out.push_str(&cell.dest_col.to_string());
        out.push('\t');
        out.push_str(&escape_field(&cell.address));
        out.push('\t');
        encode_field_plan(out, &cell.value);
        out.push('\t');
        encode_field_plan(out, &cell.formula);
        out.push('\t');
        encode_field_plan(out, &cell.style);
        out.push('\n');
    }
}

fn encode_field_plan(out: &mut String, plan: &FieldPlan<String>) {
    out.push_str(plan.action());
    out.push('\t');
    if let FieldPlan::Replace(value) = plan {
        out.push_str(&escape_field(value));
    }
}

fn encode_decode_ok(out: &mut String, grid: &DecodedGrid) {
    out.push_str("GRID\t");
    out.push_str(&grid.row_count().to_string());
    out.push('\t');
    out.push_str(&grid.col_count().to_string());
    out.push('\n');
    for row in &grid.rows {
        out.push_str("ROW\t");
        out.push_str(&row.len().to_string());
        for value in row {
            out.push('\t');
            out.push_str(&escape_field(value));
        }
        out.push('\n');
    }
}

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

pub fn encode_plan_response(result: Result<&PastePlan, &PasteRefusal>) -> String {
    let mut out = String::new();
    match result {
        Ok(plan) => {
            out.push_str(RESPONSE_HEADER);
            out.push_str("\nSTATUS\tok\n");
            encode_plan_ok(&mut out, plan);
        }
        Err(refusal) => write_refusal(&mut out, refusal.code(), &refusal.detail()),
    }
    out
}

pub fn decode_plan_response(input: &str) -> Result<PlanOutcome, String> {
    let mut lines = input.lines();
    let header = lines.next().ok_or_else(|| "malformed-encoding".to_string())?;
    if header != RESPONSE_HEADER {
        return Err("malformed-encoding".to_string());
    }
    let status = lines.next().ok_or_else(|| "malformed-encoding".to_string())?;
    let status_fields: Vec<&str> = status.split('\t').collect();
    match status_fields.as_slice() {
        ["STATUS", "refused", code, detail] => Ok(PlanOutcome::Refused {
            code: unescape_field(code)?,
            detail: unescape_field(detail)?,
        }),
        ["STATUS", "ok"] => {
            let mut dims: Option<(PasteMode, u32, u32, u32, u32, u32, u32)> = None;
            let mut cells: Vec<crate::paste_plan::PlannedCell> = Vec::new();
            for line in lines {
                if line.is_empty() {
                    continue;
                }
                let fields: Vec<&str> = line.split('\t').collect();
                match fields.first().copied() {
                    Some("DIMS") => {
                        if fields.len() != 8 || dims.is_some() {
                            return Err("malformed-encoding".to_string());
                        }
                        let mode = PasteMode::parse(fields[1])
                            .map_err(|_| "malformed-encoding".to_string())?;
                        dims = Some((
                            mode,
                            parse_u32(fields[2])?,
                            parse_u32(fields[3])?,
                            parse_u32(fields[4])?,
                            parse_u32(fields[5])?,
                            parse_u32(fields[6])?,
                            parse_u32(fields[7])?,
                        ));
                    }
                    Some("CELL") => {
                        if fields.len() != 10 || cells.len() >= MAX_PASTE_CELLS {
                            return Err("malformed-encoding".to_string());
                        }
                        cells.push(crate::paste_plan::PlannedCell {
                            dest_row: parse_u32(fields[1])?,
                            dest_col: parse_u32(fields[2])?,
                            address: unescape_field(fields[3])?,
                            value: decode_field_plan(fields[4], fields[5])?,
                            formula: decode_field_plan(fields[6], fields[7])?,
                            style: decode_field_plan(fields[8], fields[9])?,
                        });
                    }
                    _ => return Err("malformed-encoding".to_string()),
                }
            }
            let (mode, rows, cols, dest_start_row, dest_start_col, dest_end_row, dest_end_col) =
                dims.ok_or_else(|| "malformed-encoding".to_string())?;
            let expected = usize::try_from(rows)
                .ok()
                .and_then(|r| usize::try_from(cols).ok().and_then(|c| r.checked_mul(c)))
                .ok_or_else(|| "malformed-encoding".to_string())?;
            if expected > MAX_PASTE_CELLS || cells.len() != expected {
                return Err("malformed-encoding".to_string());
            }
            Ok(PlanOutcome::Plan(PastePlan {
                mode,
                rows,
                cols,
                dest_start_row,
                dest_start_col,
                dest_end_row,
                dest_end_col,
                cells,
            }))
        }
        _ => Err("malformed-encoding".to_string()),
    }
}

fn decode_field_plan(action: &str, value: &str) -> Result<FieldPlan<String>, String> {
    match action {
        "keep" => Ok(FieldPlan::Keep),
        "clear" => Ok(FieldPlan::Clear),
        "replace" => Ok(FieldPlan::Replace(unescape_field(value)?)),
        _ => Err("malformed-encoding".to_string()),
    }
}

pub fn encode_decode_response(result: Result<&DecodedGrid, &PasteRefusal>) -> String {
    let mut out = String::new();
    match result {
        Ok(grid) => {
            out.push_str(RESPONSE_HEADER);
            out.push_str("\nSTATUS\tok\n");
            encode_decode_ok(&mut out, grid);
        }
        Err(refusal) => write_refusal(&mut out, refusal.code(), &refusal.detail()),
    }
    out
}

pub fn decode_decode_response(input: &str) -> Result<DecodeOutcome, String> {
    let mut lines = input.lines();
    let header = lines.next().ok_or_else(|| "malformed-encoding".to_string())?;
    if header != RESPONSE_HEADER {
        return Err("malformed-encoding".to_string());
    }
    let status = lines.next().ok_or_else(|| "malformed-encoding".to_string())?;
    let status_fields: Vec<&str> = status.split('\t').collect();
    match status_fields.as_slice() {
        ["STATUS", "refused", code, detail] => Ok(DecodeOutcome::Refused {
            code: unescape_field(code)?,
            detail: unescape_field(detail)?,
        }),
        ["STATUS", "ok"] => {
            let mut rows: Vec<Vec<String>> = Vec::new();
            let mut total_cells = 0usize;
            for line in lines {
                if line.is_empty() {
                    continue;
                }
                let fields: Vec<&str> = line.split('\t').collect();
                match fields.first().copied() {
                    Some("GRID") => {
                        if fields.len() != 3 {
                            return Err("malformed-encoding".to_string());
                        }
                        let expected_rows = parse_u32(fields[1])?;
                        let expected_cols = parse_u32(fields[2])?;
                        if expected_rows > MAX_PASTE_DIMENSION || expected_cols > MAX_PASTE_DIMENSION {
                            return Err("malformed-encoding".to_string());
                        }
                    }
                    Some("ROW") => {
                        if fields.len() < 2 || rows.len() >= MAX_PASTE_DIMENSION as usize {
                            return Err("malformed-encoding".to_string());
                        }
                        let width = parse_u32(fields[1])? as usize;
                        if width > MAX_PASTE_DIMENSION as usize || fields.len() != width + 2 {
                            return Err("malformed-encoding".to_string());
                        }
                        total_cells = total_cells
                            .checked_add(width)
                            .ok_or_else(|| "malformed-encoding".to_string())?;
                        if total_cells > MAX_PASTE_CELLS {
                            return Err("malformed-encoding".to_string());
                        }
                        let mut row = Vec::with_capacity(width);
                        for value in &fields[2..] {
                            row.push(unescape_field(value)?);
                        }
                        rows.push(row);
                    }
                    _ => return Err("malformed-encoding".to_string()),
                }
            }
            Ok(DecodeOutcome::Grid(DecodedGrid { rows }))
        }
        _ => Err("malformed-encoding".to_string()),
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
