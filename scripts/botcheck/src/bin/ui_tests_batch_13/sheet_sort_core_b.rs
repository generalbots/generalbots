fn relocate_formula(formula: &str, dr: i32) -> String {
    let re = match Regex::new(r"(\$?)([A-Z]+)(\$?)(\d+)") {
        Ok(r) => r,
        Err(_) => return formula.to_string(),
    };
    re.replace_all(formula, |caps: &regex::Captures| {
        let c1 = &caps[1];
        let letters = &caps[2];
        let c2 = &caps[3];
        if c1 == "$" {
            return caps[0].to_string();
        }
        let digits: i32 = caps[4].parse().unwrap_or(1);
        let row = (digits + dr).max(1);
        format!("{letters}{c2}{row}")
    })
    .to_string()
}

#[derive(Clone)]
struct SortRow {
    values: Vec<Option<Cell>>,
    source_row: i32,
}

fn apply_sort_to_cells(cells: &Cells, payload: &SortRequest) -> Cells {
    let mut rows = Vec::new();
    for r in payload.start_row..=payload.end_row {
        let values = (payload.start_col..=payload.end_col)
            .map(|c| cells.get(&key(r, c)).cloned())
            .collect::<Vec<_>>();
        rows.push(SortRow { values, source_row: r });
    }
    let sort_index = (payload.sort_col - payload.start_col) as usize;
    sort_by_cell(
        &mut rows,
        |row| row.values.get(sort_index).and_then(|cell| cell.as_ref()),
        sort_index,
        payload.ascending,
    );
    let mut out = cells.clone();
    for (offset, row) in rows.iter().enumerate() {
        let target_row = payload.start_row + offset as i32;
        let dr = target_row - row.source_row;
        for (col_offset, cell) in row.values.iter().enumerate() {
            let key = key(target_row, payload.start_col + col_offset as i32);
            match cell {
                None => {
                    out.remove(&key);
                }
                Some(cell) => {
                    let mut moved = cell.clone();
                    if let Some(formula) = &moved.formula {
                        moved.formula = Some(relocate_formula(formula, dr));
                    }
                    out.insert(key, moved);
                }
            }
        }
    }
    out
}

