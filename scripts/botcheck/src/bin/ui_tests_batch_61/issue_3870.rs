use super::support::{require_match, require_text, suite};

const ROWS_MIN: usize = 1;
const ROWS_MAX: usize = 12;
const COLS_MIN: usize = 1;
const COLS_MAX: usize = 8;
const BOUNDS_TEXT: &str =
    "Body rows 1–12 (a header row is added automatically) · Columns 1–8";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Rows,
    Columns,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Validation {
    field: Option<Field>,
    message: String,
    rows: Option<usize>,
    cols: Option<usize>,
}

fn table_dimension(raw: &str, min: usize, max: usize) -> Option<usize> {
    let text = raw.trim();
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let value = match text.parse::<usize>() {
        Ok(value) => value,
        Err(_) => return None,
    };
    if value < min || value > max {
        None
    } else {
        Some(value)
    }
}

fn table_validation(raw_rows: &str, raw_cols: &str) -> Validation {
    let rows = table_dimension(raw_rows, ROWS_MIN, ROWS_MAX);
    let cols = table_dimension(raw_cols, COLS_MIN, COLS_MAX);
    if rows.is_some() && cols.is_some() {
        return Validation {
            field: None,
            message: String::new(),
            rows,
            cols,
        };
    }
    let rows_bad = rows.is_none();
    let cols_bad = cols.is_none();
    let rows_empty = raw_rows.trim().is_empty();
    let cols_empty = raw_cols.trim().is_empty();
    let field = if rows_bad { Field::Rows } else { Field::Columns };
    let message = if rows_empty && cols_empty {
        "docs-table-error-required"
    } else if rows_bad && cols_bad {
        "docs-table-error-both"
    } else if rows_bad {
        "docs-table-error-rows"
    } else {
        "docs-table-error-columns"
    };
    Validation {
        field: Some(field),
        message: message.to_string(),
        rows,
        cols,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Row {
    tag: &'static str,
    cells: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Table {
    tag: &'static str,
    header_tag: &'static str,
    header_cells: usize,
    body_tag: &'static str,
    body_rows: Vec<Row>,
}

struct ModalEnv {
    modal_host_children: usize,
    rows_value: String,
    cols_value: String,
    rows_invalid: &'static str,
    cols_invalid: &'static str,
    rows_min: &'static str,
    rows_max: &'static str,
    cols_min: &'static str,
    cols_max: &'static str,
    error_text: String,
    error_hidden: bool,
    active_focus: Option<Field>,
    bounds_text: &'static str,
    saves: usize,
    tables: Vec<Table>,
    article_children: usize,
}

impl ModalEnv {
    fn new() -> Self {
        Self {
            modal_host_children: 0,
            rows_value: String::new(),
            cols_value: String::new(),
            rows_invalid: "false",
            cols_invalid: "false",
            rows_min: "",
            rows_max: "",
            cols_min: "",
            cols_max: "",
            error_text: String::new(),
            error_hidden: true,
            active_focus: None,
            bounds_text: "",
            saves: 0,
            tables: Vec::new(),
            article_children: 0,
        }
    }

    fn open_modal(&mut self) {
        self.modal_host_children = 1;
        self.rows_value = "3".to_string();
        self.cols_value = "3".to_string();
        self.rows_invalid = "false";
        self.cols_invalid = "false";
        self.rows_min = "1";
        self.rows_max = "12";
        self.cols_min = "1";
        self.cols_max = "8";
        self.error_text.clear();
        self.error_hidden = true;
        self.active_focus = Some(Field::Rows);
        self.bounds_text = BOUNDS_TEXT;
    }

    fn set_error(&mut self, result: &Validation) {
        self.error_text = result.message.clone();
        self.error_hidden = false;
        match result.field {
            Some(Field::Rows) => {
                self.rows_invalid = "true";
                self.cols_invalid = "false";
                self.active_focus = Some(Field::Rows);
            }
            Some(Field::Columns) => {
                self.rows_invalid = "false";
                self.cols_invalid = "true";
                self.active_focus = Some(Field::Columns);
            }
            None => {
                self.rows_invalid = "false";
                self.cols_invalid = "false";
            }
        }
    }

    fn clear_error(&mut self) {
        self.error_text.clear();
        self.error_hidden = true;
        self.rows_invalid = "false";
        self.cols_invalid = "false";
    }

    fn insert_table_model(&mut self, rows: usize, cols: usize) {
        let body_rows = (0..rows)
            .map(|_| Row {
                tag: "TR",
                cells: cols,
            })
            .collect();
        self.tables.push(Table {
            tag: "TABLE",
            header_tag: "THEAD",
            header_cells: cols,
            body_tag: "TBODY",
            body_rows,
        });
        self.article_children = self.tables.len();
        self.saves += 1;
    }

    fn apply_click(&mut self) {
        let result = table_validation(&self.rows_value, &self.cols_value);
        if !result.message.is_empty() {
            self.set_error(&result);
            return;
        }
        self.clear_error();
        self.modal_host_children = 0;
        let rows = match result.rows {
            Some(value) => value,
            None => return,
        };
        let cols = match result.cols {
            Some(value) => value,
            None => return,
        };
        self.insert_table_model(rows, cols);
    }

    fn insert_table_direct(&mut self, rows: &str, cols: &str) -> bool {
        let row_count = match table_dimension(rows, ROWS_MIN, ROWS_MAX) {
            Some(value) => value,
            None => return false,
        };
        let col_count = match table_dimension(cols, COLS_MIN, COLS_MAX) {
            Some(value) => value,
            None => return false,
        };
        self.insert_table_model(row_count, col_count);
        true
    }

    fn assert_nothing_inserted(&self, label: &str) -> Result<(), String> {
        if !self.tables.is_empty() {
            return Err(format!("{label}: table inserted"));
        }
        if self.article_children != 0 {
            return Err(format!("{label}: article changed"));
        }
        if self.saves != 0 {
            return Err(format!("{label}: save scheduled"));
        }
        Ok(())
    }
}

#[test]
fn invalid_dimensions_keep_dialog_open_and_focus_first_bad_field() -> Result<(), String> {
    let cases = [
        ("0 × 0", "0", "0", Field::Rows),
        ("13 × 9 above both maxima", "13", "9", Field::Rows),
        ("2.5 × 1.5 non-integers", "2.5", "1.5", Field::Rows),
        ("both fields empty", "", "", Field::Rows),
        ("-1 × 3 negative rows", "-1", "3", Field::Rows),
        ("abc × 3 non-numeric rows", "abc", "3", Field::Rows),
        ("3 × 2.0 non-integer columns", "3", "2.0", Field::Columns),
        ("3 × 9 above column maximum", "3", "9", Field::Columns),
    ];
    for (name, rows, cols, field) in cases {
        let mut env = ModalEnv::new();
        env.open_modal();
        env.rows_value = rows.to_string();
        env.cols_value = cols.to_string();
        env.apply_click();
        env.assert_nothing_inserted(name)?;
        assert!(env.modal_host_children > 0, "{name}: dialog stays open");
        assert!(
            !env.error_text.trim().is_empty(),
            "{name}: inline message visible"
        );
        assert!(!env.error_hidden, "{name}: message not hidden");
        assert_eq!(env.rows_value, rows, "{name}: rows preserved");
        assert_eq!(env.cols_value, cols, "{name}: cols preserved");
        let (invalid_value, other_invalid) = match field {
            Field::Rows => (env.rows_invalid, env.cols_invalid),
            Field::Columns => (env.cols_invalid, env.rows_invalid),
        };
        assert_eq!(env.active_focus, Some(field), "{name}: focus invalid field");
        assert_eq!(invalid_value, "true", "{name}: invalid field marked");
        assert_eq!(other_invalid, "false", "{name}: valid field not marked");
    }
    Ok(())
}

#[test]
fn bounds_are_shown_and_valid_dimensions_insert_exact_table() -> Result<(), String> {
    let mut bounds_env = ModalEnv::new();
    bounds_env.open_modal();
    assert!(bounds_env.bounds_text.contains("1–12"));
    assert!(bounds_env.bounds_text.contains("1–8"));
    assert!(bounds_env.bounds_text.to_lowercase().contains("header"));
    assert_eq!(bounds_env.rows_min, "1");
    assert_eq!(bounds_env.rows_max, "12");
    assert_eq!(bounds_env.cols_min, "1");
    assert_eq!(bounds_env.cols_max, "8");

    for (rows, cols) in [(3_u32, 4_u32), (1, 1), (12, 8)] {
        let mut env = ModalEnv::new();
        env.open_modal();
        env.rows_value = rows.to_string();
        env.cols_value = cols.to_string();
        env.apply_click();
        assert_eq!(env.tables.len(), 1, "{rows}×{cols}: table inserted");
        assert_eq!(env.modal_host_children, 0, "{rows}×{cols}: dialog closes");
        assert_eq!(env.saves, 1, "{rows}×{cols}: insertion saved once");
        let table = match env.tables.first() {
            Some(table) => table,
            None => return Err(format!("{rows}×{cols}: table missing")),
        };
        assert_eq!(table.tag, "TABLE");
        assert_eq!(table.header_tag, "THEAD");
        assert_eq!(table.body_tag, "TBODY");
        assert_eq!(table.header_cells, cols as usize);
        assert_eq!(table.body_rows.len(), rows as usize);
        for row in &table.body_rows {
            assert_eq!(row.tag, "TR");
            assert_eq!(row.cells, cols as usize);
        }
    }
    Ok(())
}

#[test]
fn direct_insert_and_corrected_submission_follow_validation() -> Result<(), String> {
    let mut direct = ModalEnv::new();
    for (rows, cols) in [
        ("0", "0"),
        ("13", "9"),
        ("2.5", "1.5"),
        ("", ""),
        ("-1", "3"),
        ("3", "x"),
    ] {
        assert!(!direct.insert_table_direct(rows, cols), "{rows}×{cols} refused");
    }
    direct.assert_nothing_inserted("direct insertTable")?;

    let mut env = ModalEnv::new();
    env.open_modal();
    env.rows_value = "0".to_string();
    env.cols_value = "3".to_string();
    env.apply_click();
    env.assert_nothing_inserted("first invalid submission")?;
    assert!(!env.error_text.trim().is_empty());

    env.rows_value = "3".to_string();
    env.cols_value = "4".to_string();
    env.apply_click();
    assert_eq!(env.tables.len(), 1, "corrected submission inserts");
    assert_eq!(env.saves, 1, "only corrected submission saves");
    Ok(())
}

#[test]
fn docs_insert_table_validation_source_contracts() -> Result<(), String> {
    let source = suite("docs/modules/09_authoring.js")?;
    for needle in [
        "var TABLE_ROWS_MIN = 1;",
        "var TABLE_ROWS_MAX = 12;",
        "var TABLE_COLS_MIN = 1;",
        "var TABLE_COLS_MAX = 8;",
        "function tableDimension(raw, min, max)",
        "if (!/^\\d+$/.test(text)) return null;",
        "function tableValidation(rawRows, rawCols)",
        "docs-table-error-required",
        "docs-table-error-both",
        "docs-table-error-rows",
        "docs-table-error-columns",
        "function setTableError(result)",
        "box.removeAttribute(\"hidden\");",
        "rows.setAttribute(\"aria-invalid\", result.field === \"rows\" ? \"true\" : \"false\");",
        "cols.setAttribute(\"aria-invalid\", result.field === \"columns\" ? \"true\" : \"false\");",
        "var target = result.field === \"columns\" ? cols : rows;",
        "if (target && typeof target.focus === \"function\") target.focus();",
        "function insertTable(rows, cols)",
        "if (rowCount === null || colCount === null) return false;",
        BOUNDS_TEXT,
        "id=\"tbl-bounds\"",
        "insertTable: insertTable",
    ] {
        require_text(&source, needle, "docs authoring table validation")?;
    }
    require_match(
        &source,
        r#"min="1" max="12"[^>]*aria-describedby="tbl-bounds tbl-error" aria-invalid="false""#,
        "rows input min/max and aria contract",
    )?;
    require_match(
        &source,
        r#"min="1" max="8"[^>]*aria-describedby="tbl-bounds tbl-error" aria-invalid="false""#,
        "columns input min/max and aria contract",
    )
}
