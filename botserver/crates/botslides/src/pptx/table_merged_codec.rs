//! Compact, dependency-free text codec for the shared merged-row planner.
//! The native server and the browser Web Worker exchange the same bounded
//! `gb-table-merged-v1` lines, so parity tests compare identical bytes.

use super::table_merged::{
    plan_merged_row_insert, GridOwner, MergedRowInsertPlan, MergedRowInsertRefusal, TableSpanCell,
};

const HEADER: &str = "gb-table-merged-v1";

fn escape_field(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '%' => out.push_str("%25"),
            '\t' => out.push_str("%09"),
            '\n' => out.push_str("%0A"),
            '\r' => out.push_str("%0D"),
            _ => out.push(ch),
        }
    }
    out
}

fn unescape_field(value: &str) -> Result<String, String> {
    let mut bytes: Vec<u8> = Vec::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(ch) = chars.next() {
        if ch != '%' {
            let mut buffer = [0u8; 4];
            bytes.extend_from_slice(ch.encode_utf8(&mut buffer).as_bytes());
            continue;
        }
        let missing = || "invalid escape".to_string();
        let high = u8::try_from(chars.next().ok_or_else(missing)?).map_err(|_| missing())?;
        let low = u8::try_from(chars.next().ok_or_else(missing)?).map_err(|_| missing())?;
        let pair = [high, low];
        let text = std::str::from_utf8(&pair).map_err(|_| missing())?;
        bytes.push(u8::from_str_radix(text, 16).map_err(|_| missing())?);
    }
    String::from_utf8(bytes).map_err(|_| "invalid escaped text".to_string())
}

/// Encodes a planner request as bounded `gb-table-merged-v1` text.
pub fn encode_table_merged_request(
    rows: usize,
    cols: usize,
    before: usize,
    row_ids: &[String],
    cells: &[TableSpanCell],
) -> String {
    let mut out = String::new();
    out.push_str(HEADER);
    out.push('\n');
    out.push_str(&format!("G\t{rows}\t{cols}\t{before}\n"));
    out.push_str(&format!("R\t{}", row_ids.len()));
    for id in row_ids {
        out.push('\t');
        out.push_str(&escape_field(id));
    }
    out.push('\n');
    for cell in cells {
        out.push_str(&format!(
            "C\t{}\t{}\t{}\t{}\t{}\t{}\n",
            cell.row,
            cell.col,
            cell.grid_span,
            cell.row_span,
            if cell.h_merge { 1 } else { 0 },
            if cell.v_merge { 1 } else { 0 }
        ));
    }
    out
}

/// Decodes a request produced by [`encode_table_merged_request`].
pub fn decode_table_merged_request(
    text: &str,
) -> Result<(usize, usize, usize, Vec<String>, Vec<TableSpanCell>), String> {
    let mut lines = text.lines();
    if lines.next() != Some(HEADER) {
        return Err("unsupported table merged protocol".to_string());
    }
    let mut grid: Option<(usize, usize, usize)> = None;
    let mut row_ids: Option<Vec<String>> = None;
    let mut cells = Vec::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        match fields.first().copied() {
            Some("G") => {
                if fields.len() != 4 || grid.is_some() {
                    return Err("malformed grid row".to_string());
                }
                let rows = fields[1]
                    .parse::<usize>()
                    .map_err(|_| "invalid row count".to_string())?;
                let cols = fields[2]
                    .parse::<usize>()
                    .map_err(|_| "invalid column count".to_string())?;
                let before = fields[3]
                    .parse::<usize>()
                    .map_err(|_| "invalid boundary".to_string())?;
                grid = Some((rows, cols, before));
            }
            Some("R") => {
                if fields.len() < 2 || row_ids.is_some() {
                    return Err("malformed row id row".to_string());
                }
                let count = fields[1]
                    .parse::<usize>()
                    .map_err(|_| "invalid row id count".to_string())?;
                if fields.len() != count + 2 {
                    return Err("row id count does not match".to_string());
                }
                let mut ids = Vec::with_capacity(count);
                for field in &fields[2..] {
                    ids.push(unescape_field(field)?);
                }
                row_ids = Some(ids);
            }
            Some("C") => {
                if fields.len() != 7 {
                    return Err("malformed cell row".to_string());
                }
                let parse = |value: &str| {
                    value
                        .parse::<usize>()
                        .map_err(|_| "invalid cell field".to_string())
                };
                let flag = |value: &str| match value {
                    "0" => Ok(false),
                    "1" => Ok(true),
                    _ => Err("invalid merge flag".to_string()),
                };
                cells.push(TableSpanCell {
                    row: parse(fields[1])?,
                    col: parse(fields[2])?,
                    grid_span: parse(fields[3])?,
                    row_span: parse(fields[4])?,
                    h_merge: flag(fields[5])?,
                    v_merge: flag(fields[6])?,
                });
            }
            _ => return Err("unknown table merged row".to_string()),
        }
    }
    let Some((rows, cols, before)) = grid else {
        return Err("missing grid row".to_string());
    };
    let Some(row_ids) = row_ids else {
        return Err("missing row id row".to_string());
    };
    Ok((rows, cols, before, row_ids, cells))
}

fn encode_owner_rows(prefix: &str, rows: usize, cols: usize, owners: &[GridOwner]) -> String {
    let mut out = String::new();
    for row in 0..rows {
        out.push_str(prefix);
        out.push('\t');
        out.push_str(&row.to_string());
        for col in 0..cols {
            let owner = owners[row * cols + col];
            let index = owner.row * cols + owner.col;
            out.push('\t');
            out.push_str(&index.to_string());
            if owner.origin {
                out.push('*');
            }
        }
        out.push('\n');
    }
    out
}

/// Encodes a successful plan canonically (same bytes from native and worker).
pub fn encode_table_merged_plan(plan: &MergedRowInsertPlan) -> String {
    let new_rows = plan.source_rows.saturating_add(1);
    let mut out = String::new();
    out.push_str("ok\n");
    out.push_str(&format!(
        "P\t{}\t{}\t{}\t{}\t{}\n",
        plan.source_rows, plan.columns, plan.before, plan.template_row, new_rows
    ));
    out.push_str(&format!("R\t{}", plan.row_ids.len()));
    for id in &plan.row_ids {
        out.push('\t');
        out.push_str(&escape_field(id));
    }
    out.push('\n');
    out.push_str(&encode_owner_rows(
        "B",
        plan.source_rows,
        plan.columns,
        &plan.owners_before,
    ));
    out.push_str(&encode_owner_rows(
        "A",
        new_rows,
        plan.columns,
        &plan.owners_after,
    ));
    out
}

/// Encodes a refusal canonically.
pub fn encode_table_merged_refusal(refusal: MergedRowInsertRefusal) -> String {
    format!("refused\t{}\n", refusal.code())
}

/// Runs the shared planner over encoded text.
pub fn plan_merged_row_insert_text(text: &str) -> String {
    let Ok((rows, cols, before, row_ids, cells)) = decode_table_merged_request(text) else {
        return "refused\tmalformed-encoding\n".to_string();
    };
    match plan_merged_row_insert(rows, cols, &cells, before, &row_ids) {
        Ok(plan) => encode_table_merged_plan(&plan),
        Err(refusal) => encode_table_merged_refusal(refusal),
    }
}
