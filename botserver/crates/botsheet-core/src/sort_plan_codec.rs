//! Text protocol for the shared row-sort planner (#4835).
//!
//! The native handler and the WASM Web Worker exchange the same deterministic
//! `gb-sheet-sort-v1` request and `gb-sheet-sort-response-v1` response. Fields
//! are tab-separated with backslash escaping so formulas and quoted sheet names
//! survive unchanged without a JSON dependency in the leaf WASM build.

use super::sort_plan::{
    plan_row_sort, FormulaCell, RowMove, SortEdit, SortMode, SortPlan, SortPlanRequest, SortRefusal,
    SortRowInput,
};

pub const REQUEST_HEADER: &str = "gb-sheet-sort-v1";
pub const RESPONSE_HEADER: &str = "gb-sheet-sort-response-v1";

#[derive(Clone, Debug, PartialEq)]
pub enum SortPlanOutcome {
    Plan(SortPlan),
    Refused { code: String, detail: String },
}

pub fn plan_row_sort_text(input: &str) -> Result<String, String> {
    let request = decode_sort_plan_request(input)?;
    let encoded = match plan_row_sort(&request) {
        Ok(plan) => encode_sort_plan_response(Ok(&plan)),
        Err(refusal) => encode_sort_plan_response(Err(&refusal)),
    };
    Ok(encoded)
}

pub fn encode_sort_plan_request(request: &SortPlanRequest) -> String {
    let mut out = String::new();
    out.push_str(REQUEST_HEADER);
    out.push('\n');
    out.push_str("META\t");
    out.push_str(&escape_field(&request.sheet_id));
    out.push('\t');
    out.push_str(&escape_field(&request.sheet_name));
    out.push('\t');
    out.push_str(&request.start_row.to_string());
    out.push('\t');
    out.push_str(&request.start_col.to_string());
    out.push('\t');
    out.push_str(&request.end_row.to_string());
    out.push('\t');
    out.push_str(&request.end_col.to_string());
    out.push('\t');
    out.push_str(&request.sort_col.to_string());
    out.push('\t');
    out.push_str(if request.ascending { "asc" } else { "desc" });
    out.push('\t');
    out.push_str(request.mode.as_str());
    out.push('\n');
    for row in &request.rows {
        out.push_str("ROW\t");
        out.push_str(&row.row.to_string());
        out.push('\t');
        match row.typed_number.filter(|value| value.is_finite()) {
            Some(number) => out.push_str(&number.to_string()),
            None => out.push('-'),
        }
        out.push('\t');
        out.push_str(&escape_field(&row.text));
        out.push('\n');
    }
    for formula in &request.formulas {
        out.push_str("FORMULA\t");
        out.push_str(&escape_field(&formula.sheet));
        out.push('\t');
        out.push_str(&formula.row.to_string());
        out.push('\t');
        out.push_str(&formula.col.to_string());
        out.push('\t');
        out.push_str(&escape_field(&formula.formula));
        out.push('\n');
    }
    out
}

pub fn decode_sort_plan_request(input: &str) -> Result<SortPlanRequest, String> {
    let mut lines = input.lines();
    let header = lines.next().ok_or_else(|| "malformed-encoding".to_string())?;
    if header != REQUEST_HEADER {
        return Err("malformed-encoding".to_string());
    }
    let mut meta: Option<SortPlanRequest> = None;
    let mut rows: Vec<SortRowInput> = Vec::new();
    let mut formulas: Vec<FormulaCell> = Vec::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        match fields.first().copied() {
            Some("META") => {
                if fields.len() != 10 || meta.is_some() {
                    return Err("malformed-encoding".to_string());
                }
                let ascending = match fields[8] {
                    "asc" => true,
                    "desc" => false,
                    _ => return Err("malformed-encoding".to_string()),
                };
                let mode = SortMode::parse(fields[9])
                    .ok_or_else(|| "malformed-encoding".to_string())?;
                meta = Some(SortPlanRequest {
                    sheet_id: unescape_field(fields[1])?,
                    sheet_name: unescape_field(fields[2])?,
                    start_row: parse_u32(fields[3])?,
                    start_col: parse_u32(fields[4])?,
                    end_row: parse_u32(fields[5])?,
                    end_col: parse_u32(fields[6])?,
                    sort_col: parse_u32(fields[7])?,
                    ascending,
                    mode,
                    rows: Vec::new(),
                    formulas: Vec::new(),
                });
            }
            Some("ROW") => {
                if fields.len() != 4 {
                    return Err("malformed-encoding".to_string());
                }
                let typed_number = match fields[2] {
                    "-" => None,
                    raw => {
                        let value = raw
                            .parse::<f64>()
                            .map_err(|_| "malformed-encoding".to_string())?;
                        if !value.is_finite() {
                            return Err("malformed-encoding".to_string());
                        }
                        Some(value)
                    }
                };
                rows.push(SortRowInput {
                    row: parse_u32(fields[1])?,
                    typed_number,
                    text: unescape_field(fields[3])?,
                });
            }
            Some("FORMULA") => {
                if fields.len() != 5 {
                    return Err("malformed-encoding".to_string());
                }
                formulas.push(FormulaCell {
                    sheet: unescape_field(fields[1])?,
                    row: parse_u32(fields[2])?,
                    col: parse_u32(fields[3])?,
                    formula: unescape_field(fields[4])?,
                });
            }
            _ => return Err("malformed-encoding".to_string()),
        }
    }
    let mut request = meta.ok_or_else(|| "malformed-encoding".to_string())?;
    request.rows = rows;
    request.formulas = formulas;
    Ok(request)
}

pub fn encode_sort_plan_response(
    result: Result<&SortPlan, &SortRefusal>,
) -> String {
    let mut out = String::new();
    out.push_str(RESPONSE_HEADER);
    out.push('\n');
    match result {
        Ok(plan) => {
            out.push_str("STATUS\tok\n");
            for row in &plan.permutation {
                encode_move(&mut out, row);
            }
            for edit in &plan.edits {
                out.push_str("EDIT\t");
                out.push_str(&escape_field(&edit.sheet));
                out.push('\t');
                out.push_str(&edit.row.to_string());
                out.push('\t');
                out.push_str(&edit.col.to_string());
                out.push('\t');
                out.push_str(&escape_field(&edit.formula));
                out.push('\n');
            }
        }
        Err(refusal) => {
            out.push_str("STATUS\trefused\t");
            out.push_str(refusal.code());
            out.push('\t');
            out.push_str(&escape_field(&refusal.detail()));
            out.push('\n');
        }
    }
    out
}

fn encode_move(out: &mut String, row: &RowMove) {
    out.push_str("PERM\t");
    out.push_str(&row.source_row.to_string());
    out.push('\t');
    out.push_str(&row.dest_row.to_string());
    out.push('\n');
}

pub fn decode_sort_plan_response(input: &str) -> Result<SortPlanOutcome, String> {
    let mut lines = input.lines();
    let header = lines.next().ok_or_else(|| "malformed-encoding".to_string())?;
    if header != RESPONSE_HEADER {
        return Err("malformed-encoding".to_string());
    }
    let mut outcome: Option<SortPlanOutcome> = None;
    let mut permutation: Vec<RowMove> = Vec::new();
    let mut edits: Vec<SortEdit> = Vec::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        match fields.first().copied() {
            Some("STATUS") => {
                if outcome.is_some() {
                    return Err("malformed-encoding".to_string());
                }
                match fields.get(1).copied() {
                    Some("ok") if fields.len() == 2 => {
                        outcome = Some(SortPlanOutcome::Plan(SortPlan {
                            permutation: Vec::new(),
                            edits: Vec::new(),
                        }));
                    }
                    Some("refused") if fields.len() == 4 => {
                        outcome = Some(SortPlanOutcome::Refused {
                            code: fields[2].to_string(),
                            detail: unescape_field(fields[3])?,
                        });
                    }
                    _ => return Err("malformed-encoding".to_string()),
                }
            }
            Some("PERM") => {
                if fields.len() != 3 {
                    return Err("malformed-encoding".to_string());
                }
                permutation.push(RowMove {
                    source_row: parse_u32(fields[1])?,
                    dest_row: parse_u32(fields[2])?,
                });
            }
            Some("EDIT") => {
                if fields.len() != 5 {
                    return Err("malformed-encoding".to_string());
                }
                edits.push(SortEdit {
                    sheet: unescape_field(fields[1])?,
                    row: parse_u32(fields[2])?,
                    col: parse_u32(fields[3])?,
                    formula: unescape_field(fields[4])?,
                });
            }
            _ => return Err("malformed-encoding".to_string()),
        }
    }
    match outcome {
        Some(SortPlanOutcome::Plan(_)) => Ok(SortPlanOutcome::Plan(SortPlan {
            permutation,
            edits,
        })),
        Some(refused @ SortPlanOutcome::Refused { .. }) => Ok(refused),
        None => Err("malformed-encoding".to_string()),
    }
}

fn parse_u32(raw: &str) -> Result<u32, String> {
    raw.parse::<u32>()
        .map_err(|_| "malformed-encoding".to_string())
}

pub fn escape_field(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            other => out.push(other),
        }
    }
    out
}

pub fn unescape_field(value: &str) -> Result<String, String> {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        match chars.next() {
            Some('\\') => out.push('\\'),
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            _ => return Err("malformed-encoding".to_string()),
        }
    }
    Ok(out)
}
