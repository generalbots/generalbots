use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub struct Field {
    pub id: String,
    pub col: usize,
    pub name: String,
    pub display_name: String,
    pub field_type: String,
    pub blank_header: bool,
    pub duplicate: bool,
}

#[derive(Clone, Debug)]
pub struct Worksheet {
    pub data: BTreeMap<String, String>,
    pub tables: Vec<Table>,
}

#[derive(Clone, Debug)]
pub struct Table {
    pub name: String,
    pub start_row: usize,
    pub start_col: usize,
    pub end_row: usize,
    pub end_col: usize,
}

impl Worksheet {
    pub fn from_rows(rows: &[Vec<String>]) -> Self {
        let mut data = BTreeMap::new();
        for (r, row) in rows.iter().enumerate() {
            for (c, value) in row.iter().enumerate() {
                if !value.is_empty() {
                    data.insert(format!("{r},{c}"), value.clone());
                }
            }
        }
        Self { data, tables: Vec::new() }
    }

    pub fn cell(&self, row: usize, col: usize) -> String {
        self.data.get(&format!("{row},{col}")).cloned().unwrap_or_default()
    }
}

pub fn shared_rows() -> Vec<Vec<String>> {
    vec![
        vec!["Region".into(), "Sales".into(), "Cost".into(), "OrderID".into()],
        vec!["East".into(), "-40".into(), "5".into(), "X1".into()],
        vec!["West".into(), "80".into(), "12".into(), "X2".into()],
        vec!["East".into(), "50".into(), "4".into(), "X3".into()],
    ]
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub r1: usize,
    pub c1: usize,
    pub r2: usize,
    pub c2: usize,
}

fn col_name(index: usize) -> String {
    let mut n = index + 1;
    let mut out = String::new();
    while n > 0 {
        let rem = (n - 1) % 26;
        out.insert(0, char::from_u32(65 + rem as u32).unwrap_or('A'));
        n = (n - 1) / 26;
    }
    out
}

fn range_a1(range: Bounds) -> String {
    format!("{}{}:{}{}", col_name(range.c1), range.r1 + 1, col_name(range.c2), range.r2 + 1)
}

fn parse_ref(text: &str) -> Option<(usize, usize)> {
    let cleaned: String = text.trim().chars().filter(|ch| *ch != '$').collect();
    let split = cleaned.find(|ch: char| ch.is_ascii_digit())?;
    let (letters, digits) = cleaned.split_at(split);
    if letters.is_empty() || letters.len() > 3 || !letters.chars().all(|ch| ch.is_ascii_alphabetic()) {
        return None;
    }
    let mut col = 0usize;
    for byte in letters.to_uppercase().bytes() {
        col = col * 26 + (byte as usize - 64);
    }
    let row: usize = digits.parse().ok()?;
    if row < 1 || row > 1_048_576 || col > 16384 {
        return None;
    }
    Some((row - 1, col - 1))
}

pub fn parse_range(text: &str) -> Option<Bounds> {
    let raw = text.trim();
    if raw.is_empty() {
        return None;
    }
    let without_sheet = match raw.rfind('!') {
        Some(bang) => raw[bang + 1..].trim_matches(|ch| ch == '\'' || ch == '"'),
        None => raw,
    };
    let cleaned = without_sheet.replace('$', "");
    let parts: Vec<&str> = cleaned.split(':').collect();
    if parts.len() > 2 || parts.is_empty() {
        return None;
    }
    let a = parse_ref(parts[0])?;
    let b = parse_ref(parts.get(1).copied().unwrap_or(parts[0]))?;
    Some(Bounds {
        r1: a.0.min(b.0),
        c1: a.1.min(b.1),
        r2: a.0.max(b.0),
        c2: a.1.max(b.1),
    })
}

fn field_type(ws: &Worksheet, range: Bounds, col: usize) -> String {
    let mut number = 0;
    let mut text = 0;
    for r in (range.r1 + 1)..=range.r2.min(range.r1 + 60) {
        let raw = ws.cell(r, col);
        if raw.is_empty() {
            continue;
        }
        if raw.parse::<f64>().is_ok() {
            number += 1;
        } else {
            text += 1;
        }
    }
    if number > 0 {
        "number".to_string()
    } else if text > 0 {
        "text".to_string()
    } else {
        "empty".to_string()
    }
}

pub fn extract_fields(ws: &Worksheet, range: Bounds) -> Vec<Field> {
    let mut fields = Vec::new();
    let mut totals: BTreeMap<String, usize> = BTreeMap::new();
    for c in range.c1..=range.c2 {
        let raw = ws.cell(range.r1, c);
        let name = if raw.is_empty() { format!("Column {}", col_name(c)) } else { raw };
        *totals.entry(name.clone()).or_insert(0) += 1;
        fields.push(Field {
            id: format!("col:{c}"),
            col: c,
            name: name.clone(),
            display_name: name,
            field_type: field_type(ws, range, c),
            blank_header: ws.cell(range.r1, c).is_empty(),
            duplicate: false,
        });
    }
    for field in &mut fields {
        let duplicate = totals.get(&field.name).copied().unwrap_or(0) > 1;
        field.duplicate = duplicate;
        if duplicate || field.blank_header {
            field.display_name = format!("{} ({})", field.name, col_name(field.col));
        }
    }
    fields
}

pub fn find_field<'a>(fields: &'a [Field], id_or_name: &str) -> Option<&'a Field> {
    if let Some(found) = fields.iter().find(|field| field.id == id_or_name) {
        return Some(found);
    }
    let matches: Vec<&Field> = fields
        .iter()
        .filter(|field| field.name == id_or_name || field.display_name == id_or_name)
        .collect();
    if matches.len() == 1 {
        Some(matches[0])
    } else {
        fields.iter().find(|field| field.id == id_or_name || field.name == id_or_name)
    }
}

#[derive(Clone, Debug)]
pub struct FieldRef {
    pub field: String,
    pub field_id: String,
    pub area: String,
    pub label: String,
    pub agg: String,
    pub operator: String,
    pub values: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Def {
    pub rows: Vec<FieldRef>,
    pub cols: Vec<FieldRef>,
    pub values: Vec<FieldRef>,
    pub filters: Vec<FieldRef>,
}

pub fn normalize_ref(name: &str, area: &str, fields: &[Field]) -> FieldRef {
    let found = find_field(fields, name);
    FieldRef {
        field: found.map(|f| f.name.clone()).unwrap_or_else(|| name.to_string()),
        field_id: found.map(|f| f.id.clone()).unwrap_or_default(),
        area: area.to_string(),
        label: found.map(|f| f.display_name.clone()).unwrap_or_else(|| name.to_string()),
        agg: "SUM".to_string(),
        operator: "include".to_string(),
        values: Vec::new(),
    }
}

#[derive(Clone, Debug)]
struct Invalidated {
    label: String,
    reason: String,
}

fn reconcile(old: &Def, fields: &[Field]) -> (Def, Vec<Invalidated>) {
    let mut invalidated = Vec::new();
    let (rows, cols, values, filters) = {
        let mut remap = |items: &[FieldRef], area: &str| -> Vec<FieldRef> {
            let mut out = Vec::new();
            for item in items {
                let found = find_field(fields, &item.field_id).or_else(|| find_field(fields, &item.field));
                match found {
                    Some(found) => {
                        let mut next = item.clone();
                        next.field_id = found.id.clone();
                        next.field = found.name.clone();
                        next.label = found.display_name.clone();
                        next.area = area.to_string();
                        out.push(next);
                    }
                    None => invalidated.push(Invalidated {
                        label: if !item.label.is_empty() { item.label.clone() } else { item.field.clone() },
                        reason: "This field is no longer in the source range.".to_string(),
                    }),
                }
            }
            out
        };
        (
            remap(&old.rows, "rows"),
            remap(&old.cols, "cols"),
            remap(&old.values, "values"),
            remap(&old.filters, "filters"),
        )
    };
    (Def { rows, cols, values, filters }, invalidated)
}

fn infer_range(ws: &Worksheet, selection: Option<(usize, usize, usize, usize)>) -> (String, String, String) {
    if let Some((sr, sc, er, ec)) = selection {
        for table in &ws.tables {
            if sr <= table.end_row && er >= table.start_row && sc <= table.end_col && ec >= table.start_col {
                let bounds = Bounds {
                    r1: table.start_row,
                    c1: table.start_col,
                    r2: table.end_row,
                    c2: table.end_col,
                };
                return (range_a1(bounds), table.name.clone(), "table".to_string());
            }
        }
    }
    let mut min_r = usize::MAX;
    let mut min_c = usize::MAX;
    let mut max_r = 0usize;
    let mut max_c = 0usize;
    let mut count = 0usize;
    for key in ws.data.keys() {
        let parts: Vec<&str> = key.split(',').collect();
        if parts.len() != 2 {
            continue;
        }
        let r: usize = match parts[0].parse() {
            Ok(value) => value,
            Err(_) => continue,
        };
        let c: usize = match parts[1].parse() {
            Ok(value) => value,
            Err(_) => continue,
        };
        if ws.cell(r, c).is_empty() {
            continue;
        }
        count += 1;
        min_r = min_r.min(r);
        min_c = min_c.min(c);
        max_r = max_r.max(r);
        max_c = max_c.max(c);
    }
    if count == 0 {
        return (String::new(), String::new(), "none".to_string());
    }
    let bounds = Bounds { r1: min_r, c1: min_c, r2: max_r, c2: max_c };
    (range_a1(bounds), String::new(), "region".to_string())
}

#[test]
fn pivot_fields_inference_and_reconcile_model() {
    let headers = Worksheet::from_rows(&[
        vec!["City, State".into(), "Montant".into(), "Montant".into(), "".into()],
        vec!["Paris, FR".into(), "10".into(), "20".into(), "x".into()],
        vec!["Lyon, FR".into(), "30".into(), "40".into(), "y".into()],
    ]);
    let range = parse_range("A1:D3").unwrap_or(Bounds { r1: 0, c1: 0, r2: 0, c2: 0 });
    let fields = extract_fields(&headers, range);
    assert_eq!(fields.len(), 4, "one field per column");
    assert_eq!(fields[0].name, "City, State", "commas inside header not split");
    assert_eq!(fields[0].id, "col:0");
    assert_eq!(fields[1].id, "col:1");
    assert_eq!(fields[1].name, "Montant");
    assert_eq!(fields[2].name, "Montant");
    assert!(fields[1].duplicate && fields[2].duplicate);
    assert!(fields[1].display_name != fields[2].display_name, "duplicate headers distinct in UI");
    assert_eq!(fields[0].field_type, "text");
    assert_eq!(fields[1].field_type, "number");
    assert!(fields[3].blank_header && fields[3].id == "col:3");
    let row_ref = normalize_ref("City, State", "rows", &fields);
    let value_ref = normalize_ref("Montant", "values", &fields);
    assert_eq!(row_ref.field, "City, State");
    assert_eq!(row_ref.field_id, "col:0");
    assert_eq!(row_ref.area, "rows");
    assert_eq!(value_ref.field_id, "col:1");
    assert_eq!(value_ref.area, "values");

    let ws = Worksheet::from_rows(&[
        vec!["Region".into(), "Sales".into()],
        vec!["East".into(), "10".into()],
        vec!["West".into(), "20".into()],
    ]);
    let (inferred, name, kind) = infer_range(&ws, Some((18, 6, 18, 6)));
    assert_eq!(inferred, "A1:B3", "empty-cell selection infers surrounding region");
    assert_eq!(kind, "region");
    assert!(name.is_empty());
    let mut tabled = ws.clone();
    tabled.tables.push(Table {
        name: "SalesTable".into(),
        start_row: 0,
        start_col: 0,
        end_row: 2,
        end_col: 1,
    });
    let (table_range, table_name, table_kind) = infer_range(&tabled, Some((0, 0, 0, 0)));
    assert_eq!(table_kind, "table");
    assert_eq!(table_name, "SalesTable");
    assert_eq!(table_range, "A1:B3");

    let ws = Worksheet::from_rows(&shared_rows());
    let bounds = parse_range("A1:D4").unwrap_or(Bounds { r1: 0, c1: 0, r2: 0, c2: 0 });
    let fields = extract_fields(&ws, bounds);
    let old = Def {
        rows: vec![normalize_ref("Region", "rows", &fields)],
        cols: Vec::new(),
        values: vec![normalize_ref("Sales", "values", &fields), normalize_ref("Cost", "values", &fields)],
        filters: vec![FieldRef {
            field: "OrderID".into(),
            field_id: String::new(),
            area: "filters".into(),
            label: "OrderID".into(),
            agg: "SUM".into(),
            operator: "include".into(),
            values: vec!["X1".into()],
        }],
    };
    let (rec, invalidated) = reconcile(&old, &fields);
    assert_eq!(rec.rows[0].field_id, "col:0", "valid row field keeps stable ID");
    assert_eq!(rec.values[0].field_id, "col:1");
    assert_eq!(rec.values.len(), 2);
    assert_eq!(rec.filters[0].field_id, "col:3");
    assert!(invalidated.is_empty());
    let trimmed_bounds = parse_range("A1:B4").unwrap_or(Bounds { r1: 0, c1: 0, r2: 0, c2: 0 });
    let trimmed = extract_fields(&ws, trimmed_bounds);
    let (rec_trim, trimmed_invalid) = reconcile(&rec, &trimmed);
    assert_eq!(rec_trim.rows.len(), 1);
    assert_eq!(rec_trim.values.len(), 1);
    assert_eq!(trimmed_invalid.len(), 2, "removed fields reported invalidated");
    assert!(trimmed_invalid
        .iter()
        .any(|item| item.label == "Cost" && item.reason.contains("no longer")));
}
