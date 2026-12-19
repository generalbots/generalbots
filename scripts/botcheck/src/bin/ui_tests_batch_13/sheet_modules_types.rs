#[derive(Clone, Debug, PartialEq, Default)]
struct Cell {
    value: Option<String>,
    formula: Option<String>,
    style: Option<Value>,
    format: Option<String>,
    note: Option<String>,
}

impl Cell {
    fn val(v: &str) -> Self {
        Self {
            value: Some(v.to_string()),
            ..Self::default()
        }
    }

    fn formula(f: &str) -> Self {
        Self {
            value: Some(String::new()),
            formula: Some(f.to_string()),
            ..Self::default()
        }
    }
}

type Cells = HashMap<String, Cell>;

fn key(r: i32, c: i32) -> String {
    format!("{r},{c}")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Selection {
    start_row: i32,
    start_col: i32,
    end_row: i32,
    end_col: i32,
}

fn col_name(mut idx: i32) -> String {
    let mut n = idx + 1;
    let mut out = String::new();
    while n > 0 {
        let r = (n - 1) % 26;
        out.insert(0, char::from_u32(65 + r as u32).unwrap_or('A'));
        n = (n - 1) / 26;
    }
    out
}

fn col_idx(name: &str) -> i32 {
    let mut n = 0i32;
    for ch in name.to_uppercase().chars() {
        n = n * 26 + (ch as i32 - 64);
    }
    n - 1
}

fn adjust_formula(formula: &str, dr: i32, dc: i32) -> String {
    let re = match Regex::new(r"(\$?)([A-Z]+)(\$?)(\d+)") {
        Ok(r) => r,
        Err(_) => return formula.to_string(),
    };
    re.replace_all(formula, |caps: &regex::Captures| {
        let c1 = &caps[1];
        let letters = &caps[2];
        let c2 = &caps[3];
        let digits: i32 = caps[4].parse().unwrap_or(1);
        if c1 == "$" {
            return caps[0].to_string();
        }
        let ci = (col_idx(letters) + dc).max(0);
        let col = col_name(ci);
        let row = if c2 == "$" { digits } else { (digits + dr).max(1) };
        format!("{col}{row}")
    })
    .to_string()
}

fn js_number_string(n: f64) -> String {
    if n.fract() == 0.0 {
        format!("{}", n as i64)
    } else {
        format!("{n}")
    }
}

fn write_cell(g: &mut Cells, r: i32, c: i32, value: &str, is_formula: bool) -> Cell {
    let mut next = g.get(&key(r, c)).cloned().unwrap_or_default();
    next.value = Some(if is_formula {
        String::new()
    } else {
        value.to_string()
    });
    if is_formula {
        next.formula = Some(value.to_string());
    } else {
        next.formula = None;
    }
    g.insert(key(r, c), next.clone());
    next
}

fn mod_pos(n: i32, m: i32) -> i32 {
    ((n % m) + m) % m
}

fn compute_fill_cell(
    g: &Cells,
    sel: Selection,
    target_row: i32,
    target_col: i32,
    src_h: i32,
    src_w: i32,
) -> Option<(String, bool)> {
    let si = if src_h == 1 {
        0
    } else {
        mod_pos(target_row - sel.start_row, src_h)
    };
    let sj = if src_w == 1 {
        0
    } else {
        mod_pos(target_col - sel.start_col, src_w)
    };
    let src_r = sel.start_row + si;
    let src_c = sel.start_col + sj;
    let cell = g.get(&key(src_r, src_c))?;
    if let Some(formula) = &cell.formula {
        return Some((
            adjust_formula(formula, target_row - src_r, target_col - src_c),
            true,
        ));
    }
    if src_w == 1 && src_h >= 2 && target_row > sel.end_row {
        let a = g.get(&key(sel.start_row, sel.start_col));
        let b = g.get(&key(sel.start_row + 1, sel.start_col));
        if let (Some(a), Some(b)) = (a, b) {
            if let (Ok(av), Ok(bv)) = (
                a.value.clone().unwrap_or_default().parse::<f64>(),
                b.value.clone().unwrap_or_default().parse::<f64>(),
            ) {
                let step = bv - av;
                let count = target_row - sel.end_row;
                return Some((js_number_string(bv + step * count as f64), false));
            }
        }
    }
    if src_h == 1 && src_w >= 2 && target_col > sel.end_col {
        let a = g.get(&key(sel.start_row, sel.start_col));
        let b = g.get(&key(sel.start_row, sel.start_col + 1));
        if let (Some(a), Some(b)) = (a, b) {
            if let (Ok(av), Ok(bv)) = (
                a.value.clone().unwrap_or_default().parse::<f64>(),
                b.value.clone().unwrap_or_default().parse::<f64>(),
            ) {
                let step = bv - av;
                let count = target_col - sel.end_col;
                return Some((js_number_string(bv + step * count as f64), false));
            }
        }
    }
    Some((
        cell.value.clone().unwrap_or_default(),
        false,
    ))
}

struct FillPreview {
    sample: Vec<(String, String)>,
}

fn apply_fill(
    g: &mut Cells,
    sel: Selection,
    target_row: i32,
    target_col: i32,
) -> Option<FillPreview> {
    if target_row <= sel.end_row && target_col <= sel.end_col {
        return None;
    }
    let src_h = sel.end_row - sel.start_row + 1;
    let src_w = sel.end_col - sel.start_col + 1;
    let r_to = sel.end_row.max(target_row);
    let c_to = sel.end_col.max(target_col);
    let mut writes = Vec::new();
    for r in sel.start_row..=r_to {
        for c in sel.start_col..=c_to {
            if r <= sel.end_row && c <= sel.end_col {
                continue;
            }
            if let Some((value, is_formula)) =
                compute_fill_cell(g, sel, r, c, src_h, src_w)
            {
                writes.push((r, c, value, is_formula));
            }
        }
    }
    if writes.is_empty() {
        return None;
    }
    let sample = writes
        .iter()
        .take(6)
        .map(|(_, _, value, _)| (format!("{value}"), value.clone()))
        .collect();
    for (r, c, value, is_formula) in writes {
        write_cell(g, r, c, &value, is_formula);
    }
    Some(FillPreview { sample })
}

fn describe_fill_preview(plan: &FillPreview) -> String {
    let parts: Vec<String> = plan
        .sample
        .iter()
        .map(|(_, v)| {
            if v.chars().count() > 16 {
                let mut short: String = v.chars().take(16).collect();
                short.push('…');
                short
            } else {
                v.clone()
            }
        })
        .filter(|v| !v.is_empty())
        .collect();
    format!("Series · {}", parts.join(", "))
}

fn build_clipboard_tsv(g: &Cells, sel: Selection) -> String {
    let mut rows = Vec::new();
    for r in sel.start_row..=sel.end_row {
        let mut cols = Vec::new();
        for c in sel.start_col..=sel.end_col {
            let val = g
                .get(&key(r, c))
                .map(|cell| {
                    cell.value
                        .clone()
                        .filter(|_| cell.value.is_some())
                        .or_else(|| cell.formula.clone())
                        .unwrap_or_default()
                })
                .unwrap_or_default();
            if val.contains('\t') || val.contains('\n') {
                cols.push(format!("\"{}\"", val.replace('"', "\"\"")));
            } else {
                cols.push(val);
            }
        }
        rows.push(cols.join("\t"));
    }
    rows.join("\n")
}
