//! Response codec for the shared rectangular-paste protocol (#4836).

use crate::paste_plan::{
    FieldPlan, PasteMode, PastePlan, PasteRefusal, MAX_PASTE_CELLS, MAX_PASTE_DIMENSION,
};
use crate::paste_text::DecodedGrid;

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

pub(crate) fn parse_u32(text: &str) -> Result<u32, String> {
    text.parse::<u32>()
        .map_err(|_| "malformed-encoding".to_string())
}

pub(crate) fn write_refusal(out: &mut String, code: &str, detail: &str) {
    out.push_str(RESPONSE_HEADER);
    out.push_str("\nSTATUS\trefused\t");
    out.push_str(&escape_field(code));
    out.push('\t');
    out.push_str(&escape_field(detail));
    out.push('\n');
}

fn encode_field_plan(out: &mut String, plan: &FieldPlan<String>) {
    out.push_str(plan.action());
    out.push('\t');
    if let FieldPlan::Replace(value) = plan {
        out.push_str(&escape_field(value));
    }
}

pub fn encode_plan_response(result: Result<&PastePlan, &PasteRefusal>) -> String {
    let mut out = String::new();
    match result {
        Ok(plan) => {
            out.push_str(RESPONSE_HEADER);
            out.push_str("\nSTATUS\tok\nDIMS\t");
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
                encode_field_plan(&mut out, &cell.value);
                out.push('\t');
                encode_field_plan(&mut out, &cell.formula);
                out.push('\t');
                encode_field_plan(&mut out, &cell.style);
                out.push('\n');
            }
        }
        Err(refusal) => write_refusal(&mut out, refusal.code(), &refusal.detail()),
    }
    out
}

fn decode_field_plan(action: &str, value: &str) -> Result<FieldPlan<String>, String> {
    match action {
        "keep" => Ok(FieldPlan::Keep),
        "clear" => Ok(FieldPlan::Clear),
        "replace" => Ok(FieldPlan::Replace(unescape_field(value)?)),
        _ => Err("malformed-encoding".to_string()),
    }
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

pub fn encode_decode_response(result: Result<&DecodedGrid, &PasteRefusal>) -> String {
    let mut out = String::new();
    match result {
        Ok(grid) => {
            out.push_str(RESPONSE_HEADER);
            out.push_str("\nSTATUS\tok\nGRID\t");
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
