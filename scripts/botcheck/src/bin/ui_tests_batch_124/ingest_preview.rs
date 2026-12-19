use super::ingest_model::{
    cell_at, cell_key, cell_label, col_name, column_types, effective_value, formula_blocked,
    is_low_cell, is_resolved, is_unreadable, reviewable_cells, FIXED_ISO, Override, Parse,
    Preview, PreviewCell, PreviewRow, State,
};
use std::collections::HashMap;

#[derive(Clone, Debug)]
pub struct ProfileColumns {
    pub date: i32,
    pub description: i32,
    pub debit: i32,
    pub credit: i32,
    pub balance: i32,
}

#[derive(Clone, Debug)]
pub struct Profile {
    pub kind: String,
    pub columns: ProfileColumns,
}

#[derive(Clone, Debug)]
pub struct BalanceRow {
    pub row: usize,
    pub blocked: bool,
    pub expected: Option<f64>,
    pub stated: Option<f64>,
}

#[derive(Clone, Debug)]
pub struct RunningBalance {
    pub kind: String,
    pub rows: Vec<BalanceRow>,
    pub mismatch: usize,
    pub blocked: usize,
    pub available: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Status {
    pub message: String,
    pub is_error: bool,
}

pub struct CorrectionOutcome {
    pub recorded: bool,
    pub picker_options: usize,
    pub input_after: String,
    pub rerenders: usize,
    pub statuses: Vec<Status>,
}

pub fn detect_profile(parse: Option<&Parse>) -> Profile {
    let generic = Profile {
        kind: "generic".to_string(),
        columns: ProfileColumns {
            date: -1,
            description: -1,
            debit: -1,
            credit: -1,
            balance: -1,
        },
    };
    let parse = match parse {
        Some(item) => item,
        None => return generic,
    };
    let names: Vec<String> = parse
        .columns
        .iter()
        .map(|column| column.header.to_lowercase())
        .collect();
    let find = |patterns: &[&str]| -> i32 {
        for pattern in patterns {
            for (index, name) in names.iter().enumerate() {
                if name.contains(pattern) {
                    return index as i32;
                }
            }
        }
        -1
    };
    let columns = ProfileColumns {
        date: find(&["date", "data"]),
        description: find(&["description", "detail", "descri"]),
        debit: find(&["debit", "withdraw", "saida"]),
        credit: find(&["credit", "deposit", "entrada"]),
        balance: find(&["balance", "saldo"]),
    };
    let kind = if columns.date >= 0
        && columns.description >= 0
        && columns.balance >= 0
        && (columns.debit >= 0 || columns.credit >= 0)
    {
        "bank"
    } else {
        "generic"
    };
    Profile {
        kind: kind.to_string(),
        columns,
    }
}

pub fn is_data_row(parse: Option<&Parse>, row: usize) -> bool {
    let parse = match parse {
        Some(item) if row != 0 && item.rows.get(row).is_some() => item,
        _ => return false,
    };
    for item in &parse.structures {
        if item.row == row && matches!(item.kind, "subtotal" | "repeated-header") {
            return false;
        }
    }
    true
}

pub fn running_balance(state: &State, file_id: &str) -> RunningBalance {
    let parse_opt = state.parses.get(file_id);
    let profile = detect_profile(parse_opt);
    let mut out = RunningBalance {
        kind: profile.kind.clone(),
        rows: Vec::new(),
        mismatch: 0,
        blocked: 0,
        available: 0,
    };
    let parse = match parse_opt {
        Some(item) => item,
        None => return out,
    };
    if profile.kind != "bank" || profile.columns.balance < 0 {
        return out;
    }
    let balance_col = profile.columns.balance;
    let debit_col = profile.columns.debit;
    let credit_col = profile.columns.credit;
    let mut running = 0.0_f64;
    let mut seeded = false;
    for row in 1..parse.rows.len() {
        if !is_data_row(Some(parse), row) {
            continue;
        }
        let mut cols = Vec::new();
        for col in [balance_col, debit_col, credit_col] {
            if col >= 0 {
                cols.push(col as usize);
            }
        }
        let blocked = cols
            .iter()
            .any(|col| formula_blocked(state, file_id, row, *col));
        let stated = super::ingest_model::to_number(&effective_value(
            state,
            file_id,
            row,
            balance_col as usize,
        ));
        let debit = if debit_col >= 0 {
            super::ingest_model::to_number(&effective_value(
                state,
                file_id,
                row,
                debit_col as usize,
            ))
        } else {
            None
        };
        let credit = if credit_col >= 0 {
            super::ingest_model::to_number(&effective_value(
                state,
                file_id,
                row,
                credit_col as usize,
            ))
        } else {
            None
        };
        let stated_present = stated.is_some();
        if stated_present && !seeded {
            if let Some(value) = stated {
                running = value;
            }
            seeded = true;
        } else if seeded {
            let credit_value = match credit {
                Some(value) => value,
                None => 0.0,
            };
            let debit_value = match debit {
                Some(value) => value,
                None => 0.0,
            };
            running += credit_value - debit_value;
        }
        if !seeded {
            continue;
        }
        if stated_present || debit.is_some() || credit.is_some() {
            out.available += 1;
        }
        if blocked {
            out.blocked += 1;
            out.rows.push(BalanceRow {
                row,
                blocked: true,
                expected: None,
                stated,
            });
        } else if let Some(stated_value) = stated {
            if (stated_value - running).abs() > 0.01 {
                out.mismatch += 1;
                out.rows.push(BalanceRow {
                    row,
                    blocked: false,
                    expected: Some(running),
                    stated: Some(stated_value),
                });
            }
        }
    }
    out
}

pub fn build_preview(state: &State, file_id: &str) -> Preview {
    let parse_opt = state.parses.get(file_id);
    let profile = detect_profile(parse_opt);
    let result = running_balance(state, file_id);
    let mut mismatch_rows: HashMap<usize, BalanceRow> = HashMap::new();
    for item in result.rows {
        mismatch_rows.insert(item.row, item);
    }
    let types = column_types(state, file_id);
    let mut inputs = Vec::new();
    for col in [profile.columns.balance, profile.columns.debit, profile.columns.credit] {
        if col >= 0 {
            inputs.push(col);
        }
    }
    let mut preview_rows = Vec::new();
    let parse = match parse_opt {
        Some(item) => item,
        None => {
            return Preview {
                file_id: file_id.to_string(),
                rows: preview_rows,
                created_at: FIXED_ISO.to_string(),
            }
        }
    };
    for row in 1..parse.rows.len() {
        if !is_data_row(Some(parse), row) {
            continue;
        }
        let mut cells = Vec::new();
        for col in 0..parse.columns.len() {
            let raw = cell_at(Some(parse), row, col);
            let unconfirmed = is_low_cell(raw) && !is_resolved(state, file_id, row, col);
            let blocked = unconfirmed
                || (inputs.contains(&(col as i32)) && formula_blocked(state, file_id, row, col));
            let flag = mismatch_rows.get(&row);
            let is_balance = profile.kind == "bank" && col as i32 == profile.columns.balance;
            let formula = if !blocked && is_balance {
                if row == 1 {
                    format!("={}{}", col_name(col as i64), row + 1)
                } else {
                    let credit_part = if profile.columns.credit >= 0 {
                        format!("{}{}", col_name(profile.columns.credit as i64), row + 1)
                    } else {
                        "0".to_string()
                    };
                    let debit_part = if profile.columns.debit >= 0 {
                        format!("{}{}", col_name(profile.columns.debit as i64), row + 1)
                    } else {
                        "0".to_string()
                    };
                    format!("={}{}+{}-{}", col_name(col as i64), row, credit_part, debit_part)
                }
            } else {
                String::new()
            };
            let status = if blocked {
                "blocked"
            } else if is_balance {
                match flag {
                    Some(item) if !item.blocked => "mismatch",
                    _ => "ok",
                }
            } else {
                "ok"
            };
            let value = if blocked {
                String::new()
            } else {
                effective_value(state, file_id, row, col)
            };
            cells.push(PreviewCell {
                label: cell_label(Some(parse), row, col),
                value,
                format: match types.get(col) {
                    Some(item) => item.clone(),
                    None => String::new(),
                },
                formula,
                status: status.to_string(),
            });
        }
        preview_rows.push(PreviewRow { row, cells });
    }
    Preview {
        file_id: file_id.to_string(),
        rows: preview_rows,
        created_at: FIXED_ISO.to_string(),
    }
}

pub fn record_correction(state: &mut State, picker: &str, input: &str) -> CorrectionOutcome {
    let file_id = state.active_file_id.clone();
    let parse_opt = state.parses.get(&file_id).cloned();
    let parse = match parse_opt {
        Some(item) => item,
        None => {
            return CorrectionOutcome {
                recorded: false,
                picker_options: 0,
                input_after: input.to_string(),
                rerenders: 0,
                statuses: vec![Status {
                    message: "No files in the batch.".to_string(),
                    is_error: false,
                }],
            }
        }
    };
    let options = reviewable_cells(Some(&parse)).len();
    let parts: Vec<&str> = picker.split(':').collect();
    if parts.len() != 2 {
        return CorrectionOutcome {
            recorded: false,
            picker_options: options,
            input_after: input.to_string(),
            rerenders: 0,
            statuses: Vec::new(),
        };
    }
    let row = match parts[0].parse::<usize>() {
        Ok(value) => value,
        Err(_) => 0,
    };
    let col = match parts[1].parse::<usize>() {
        Ok(value) => value,
        Err(_) => 0,
    };
    let corrected = input.trim();
    if corrected.is_empty() {
        return CorrectionOutcome {
            recorded: false,
            picker_options: options,
            input_after: input.to_string(),
            rerenders: 0,
            statuses: vec![Status {
                message: "Enter a corrected value.".to_string(),
                is_error: true,
            }],
        };
    }
    let original_cell = cell_at(Some(&parse), row, col);
    let original = if is_unreadable(original_cell) {
        String::new()
    } else {
        match original_cell {
            Some(item) => item.value.clone(),
            None => String::new(),
        }
    };
    let label = cell_label(Some(&parse), row, col);
    let key = cell_key(&file_id, row, col);
    state.overrides.push(Override {
        key,
        file_id,
        row,
        col,
        cell: label.clone(),
        original,
        corrected: corrected.chars().take(200).collect(),
        author: "Local reviewer".to_string(),
        timestamp: FIXED_ISO.to_string(),
    });
    CorrectionOutcome {
        recorded: true,
        picker_options: options,
        input_after: String::new(),
        rerenders: 1,
        statuses: vec![Status {
            message: format!("Correction recorded for {label}."),
            is_error: false,
        }],
    }
}

pub fn provenance_line(item: &Override) -> String {
    let original = if item.original.is_empty() {
        "No value read (left empty)".to_string()
    } else {
        item.original.clone()
    };
    format!(
        "{}: {} \u{2192} {} by {} at {}",
        item.cell, original, item.corrected, item.author, item.timestamp
    )
}
