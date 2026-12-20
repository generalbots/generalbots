use super::support::{read, require_match, require_text, suite};

#[test]
fn edge_3870_docs_insert_table_validates_dimensions() {
    let authoring = suite("docs/modules/09_authoring.js");
    let locale = read("botlib/locales/en/docs-tables.ftl");

    require_text(&authoring, "var TABLE_ROWS_MIN = 1;", "row minimum");
    require_text(&authoring, "var TABLE_ROWS_MAX = 12;", "row maximum");
    require_text(&authoring, "var TABLE_COLS_MIN = 1;", "column minimum");
    require_text(&authoring, "var TABLE_COLS_MAX = 8;", "column maximum");
    require_text(&authoring, "if (!/^\\d+$/.test(text)) return null;", "whole-number input only");
    require_text(&authoring, "if (!Number.isSafeInteger(value) || value < min || value > max) return null;", "bounds enforced");
    require_text(&authoring, "function tableValidation(rawRows, rawCols) {", "shared validation");
    require_text(&authoring, "var field = rowsBad ? \"rows\" : \"columns\";", "first invalid field wins");
    require_text(&authoring, "\"docs-table-error-required\", \"Enter a whole number for both rows and columns.\"", "empty message");
    require_text(&authoring, "\"docs-table-error-both\", \"Rows must be 1–12 and columns 1–8, as whole numbers.\"", "both-invalid message");
    require_text(&authoring, "\"docs-table-error-rows\", \"Rows must be a whole number from 1 to 12.\"", "rows message");
    require_text(&authoring, "\"docs-table-error-columns\", \"Columns must be a whole number from 1 to 8.\"", "columns message");
    require_text(&authoring, "box.removeAttribute(\"hidden\");", "error shown");
    require_text(&authoring, "if (rows) rows.setAttribute(\"aria-invalid\", result.field === \"rows\" ? \"true\" : \"false\");", "rows aria-invalid");
    require_text(&authoring, "if (cols) cols.setAttribute(\"aria-invalid\", result.field === \"columns\" ? \"true\" : \"false\");", "cols aria-invalid");
    require_text(&authoring, "var target = result.field === \"columns\" ? cols : rows;", "focus target matches first bad field");
    require_text(&authoring, "if (target && typeof target.focus === \"function\") target.focus();", "bad field focused");
    require_text(&authoring, "box.textContent = \"\";", "error cleared");
    require_text(&authoring, "box.setAttribute(\"hidden\", \"\");", "error hidden again");
    require_text(&authoring, "if (rowCount === null || colCount === null) return false;", "insertTable refuses invalid dimensions directly");
    require_text(&authoring, "return insertNodeAtCaret(buildTable(rowCount, colCount));", "buildTable receives validated counts");
    require_text(&authoring, "function buildTable(rows, cols) {", "table builder");
    require_text(&authoring, "var thead = document.createElement(\"thead\");", "header section");
    require_text(&authoring, "for (var c = 0; c < cols; c++) {", "header cells equal columns");
    require_text(&authoring, "var tbody = document.createElement(\"tbody\");", "body section");
    require_text(&authoring, "for (var r = 0; r < rows; r++) {", "body rows equal rows");
    require_text(&authoring, "for (var c2 = 0; c2 < cols; c2++) {", "body cells equal columns");
    require_text(&authoring, "var result = tableValidation(rowsInput.value, colsInput.value);", "apply validates inputs");
    require_match(&authoring, r#"if \(result\.message\) \{\s*setTableError\(result\);\s*return;\s*\}"#, "invalid submit stays open");
    require_text(&authoring, "setTableError(null);", "valid submit clears prior error");
    require_text(&authoring, "closeTableDialog();", "valid submit closes dialog");
    require_text(&authoring, "insertTable(result.rows, result.cols);", "valid submit inserts validated table");
    require_text(&authoring, "min=\"1\" max=\"12\" value=\"3\"", "row input bounds and default");
    require_text(&authoring, "min=\"1\" max=\"8\" value=\"3\"", "column input bounds and default");
    require_text(&authoring, "docs-table-bounds\", \"Body rows 1–12 (a header row is added automatically) · Columns 1–8\"", "visible bounds copy");
    require_text(&authoring, "insertTable: insertTable, openTableModal: openTableModal", "core exports insertTable and modal");
    require_text(&locale, "docs-table-bounds = Body rows 1–12 (a header row is added automatically) · Columns 1–8", "English bounds catalog");
    require_text(&locale, "docs-table-error-required = Enter a whole number for both rows and columns.", "English required catalog");
    require_text(&locale, "docs-table-error-both = Rows must be 1–12 and columns 1–8, as whole numbers.", "English both catalog");
    require_text(&locale, "docs-table-error-rows = Rows must be a whole number from 1 to 12.", "English rows catalog");
    require_text(&locale, "docs-table-error-columns = Columns must be a whole number from 1 to 8.", "English columns catalog");

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Field {
        Rows,
        Columns,
    }
    const ROWS_MIN: u32 = 1;
    const ROWS_MAX: u32 = 12;
    const COLS_MIN: u32 = 1;
    const COLS_MAX: u32 = 8;
    fn table_dimension(raw: &str, min: u32, max: u32) -> Option<u32> {
        let text = raw.trim();
        if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        match text.parse::<u32>() {
            Ok(value) if value >= min && value <= max => Some(value),
            _ => None,
        }
    }
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct Validation {
        field: Option<Field>,
        key: &'static str,
        rows: Option<u32>,
        cols: Option<u32>,
    }
    fn table_validation(raw_rows: &str, raw_cols: &str) -> Validation {
        let rows = table_dimension(raw_rows, ROWS_MIN, ROWS_MAX);
        let cols = table_dimension(raw_cols, COLS_MIN, COLS_MAX);
        if let (Some(rows), Some(cols)) = (rows, cols) {
            return Validation {
                field: None,
                key: "",
                rows: Some(rows),
                cols: Some(cols),
            };
        }
        let rows_bad = rows.is_none();
        let cols_bad = cols.is_none();
        let rows_empty = raw_rows.trim().is_empty();
        let cols_empty = raw_cols.trim().is_empty();
        let key = if rows_empty && cols_empty {
            "docs-table-error-required"
        } else if rows_bad && cols_bad {
            "docs-table-error-both"
        } else if rows_bad {
            "docs-table-error-rows"
        } else {
            "docs-table-error-columns"
        };
        Validation {
            field: Some(if rows_bad {
                Field::Rows
            } else {
                Field::Columns
            }),
            key,
            rows,
            cols,
        }
    }
    fn fallback_for(key: &str) -> &'static str {
        match key {
            "docs-table-error-required" => "Enter a whole number for both rows and columns.",
            "docs-table-error-both" => "Rows must be 1–12 and columns 1–8, as whole numbers.",
            "docs-table-error-rows" => "Rows must be a whole number from 1 to 12.",
            "docs-table-error-columns" => "Columns must be a whole number from 1 to 8.",
            _ => "",
        }
    }
    assert_eq!(table_dimension("3", ROWS_MIN, ROWS_MAX), Some(3));
    assert_eq!(table_dimension(" 12 ", ROWS_MIN, ROWS_MAX), Some(12));
    assert_eq!(table_dimension("03", ROWS_MIN, ROWS_MAX), Some(3));
    assert_eq!(table_dimension("1", COLS_MIN, COLS_MAX), Some(1));
    assert_eq!(table_dimension("8", COLS_MIN, COLS_MAX), Some(8));
    assert_eq!(table_dimension("0", ROWS_MIN, ROWS_MAX), None);
    assert_eq!(table_dimension("13", ROWS_MIN, ROWS_MAX), None);
    assert_eq!(table_dimension("2.0", COLS_MIN, COLS_MAX), None);
    assert_eq!(table_dimension("-1", ROWS_MIN, ROWS_MAX), None);
    assert_eq!(table_dimension("abc", ROWS_MIN, ROWS_MAX), None);
    assert_eq!(table_dimension("", ROWS_MIN, ROWS_MAX), None);
    assert_eq!(table_dimension("9", COLS_MIN, COLS_MAX), None);

    let invalid_cases = [
        ("0", "0", Field::Rows, "docs-table-error-both"),
        ("13", "9", Field::Rows, "docs-table-error-both"),
        ("2.5", "1.5", Field::Rows, "docs-table-error-both"),
        ("", "", Field::Rows, "docs-table-error-required"),
        ("-1", "3", Field::Rows, "docs-table-error-rows"),
        ("abc", "3", Field::Rows, "docs-table-error-rows"),
        ("3", "2.0", Field::Columns, "docs-table-error-columns"),
        ("3", "9", Field::Columns, "docs-table-error-columns"),
    ];
    #[derive(Clone, Debug, PartialEq)]
    struct Table {
        header_cols: usize,
        body_rows: usize,
        row_widths: Vec<usize>,
    }
    fn build_table(rows: u32, cols: u32) -> Table {
        Table {
            header_cols: cols as usize,
            body_rows: rows as usize,
            row_widths: vec![cols as usize; rows as usize],
        }
    }
    struct Authoring {
        modal_open: bool,
        rows: String,
        cols: String,
        error_visible: bool,
        error_key: &'static str,
        error_message: String,
        focus: &'static str,
        rows_invalid: bool,
        cols_invalid: bool,
        article: Vec<Table>,
        saves: usize,
    }
    impl Authoring {
        fn open() -> Self {
            Self {
                modal_open: true,
                rows: "3".to_string(),
                cols: "3".to_string(),
                error_visible: false,
                error_key: "",
                error_message: String::new(),
                focus: "tbl-rows",
                rows_invalid: false,
                cols_invalid: false,
                article: Vec::new(),
                saves: 0,
            }
        }
        fn set_error(&mut self, result: Option<Validation>) {
            match result {
                Some(result) => {
                    self.error_visible = true;
                    self.error_key = result.key;
                    self.error_message = fallback_for(result.key).to_string();
                    self.rows_invalid = result.field == Some(Field::Rows);
                    self.cols_invalid = result.field == Some(Field::Columns);
                    self.focus = if result.field == Some(Field::Columns) {
                        "tbl-cols"
                    } else {
                        "tbl-rows"
                    };
                }
                None => {
                    self.error_visible = false;
                    self.error_key = "";
                    self.error_message.clear();
                    self.rows_invalid = false;
                    self.cols_invalid = false;
                }
            }
        }
        fn insert_validated(&mut self, rows: u32, cols: u32) {
            self.article.push(build_table(rows, cols));
            self.saves += 1;
        }
        fn submit(&mut self) -> bool {
            let result = table_validation(&self.rows, &self.cols);
            if !result.key.is_empty() {
                self.set_error(Some(result));
                return false;
            }
            self.set_error(None);
            self.modal_open = false;
            if let (Some(rows), Some(cols)) = (result.rows, result.cols) {
                self.insert_validated(rows, cols);
            }
            true
        }
    }
    fn direct_insert(raw_rows: &str, raw_cols: &str) -> Option<Table> {
        let rows = table_dimension(raw_rows, ROWS_MIN, ROWS_MAX)?;
        let cols = table_dimension(raw_cols, COLS_MIN, COLS_MAX)?;
        Some(build_table(rows, cols))
    }

    for (rows, cols, field, key) in invalid_cases {
        let mut app = Authoring::open();
        app.rows = rows.to_string();
        app.cols = cols.to_string();
        assert!(!app.submit(), "{rows}x{cols} rejected");
        assert!(app.article.is_empty(), "{rows}x{cols} inserts no table");
        assert_eq!(app.saves, 0, "{rows}x{cols} schedules no save");
        assert!(app.modal_open, "{rows}x{cols} keeps dialog open");
        assert!(app.error_visible && !app.error_message.trim().is_empty());
        assert_eq!(app.error_key, key);
        assert_eq!(app.rows, rows);
        assert_eq!(app.cols, cols);
        assert_eq!(app.focus, if field == Field::Columns { "tbl-cols" } else { "tbl-rows" });
        assert_eq!(app.rows_invalid, field == Field::Rows);
        assert_eq!(app.cols_invalid, field == Field::Columns);
    }

    let bounds = fallback_for("docs-table-error-both");
    assert!(bounds.contains("1–12"));
    assert!(bounds.contains("1–8"));
    let visible_bounds = "Body rows 1–12 (a header row is added automatically) · Columns 1–8";
    assert!(visible_bounds.contains("header"));
    assert_eq!(table_dimension("1", ROWS_MIN, ROWS_MAX), Some(1));
    assert_eq!(table_dimension("12", ROWS_MIN, ROWS_MAX), Some(12));
    assert_eq!(table_dimension("1", COLS_MIN, COLS_MAX), Some(1));
    assert_eq!(table_dimension("8", COLS_MIN, COLS_MAX), Some(8));

    for (rows, cols) in [("3", "4"), ("1", "1"), ("12", "8")] {
        let mut app = Authoring::open();
        app.rows = rows.to_string();
        app.cols = cols.to_string();
        assert!(app.submit());
        assert_eq!(app.article.len(), 1);
        assert!(!app.modal_open);
        assert_eq!(app.saves, 1);
        let table = &app.article[0];
        let expected_cols = match cols.parse::<usize>() {
            Ok(value) => value,
            Err(_) => 0,
        };
        let expected_rows = match rows.parse::<usize>() {
            Ok(value) => value,
            Err(_) => 0,
        };
        assert_eq!(table.header_cols, expected_cols);
        assert_eq!(table.body_rows, expected_rows);
        assert_eq!(table.row_widths.len(), table.body_rows);
        assert!(table
            .row_widths
            .iter()
            .all(|width| *width == table.header_cols));
    }

    for (rows, cols) in [
        ("0", "0"),
        ("13", "9"),
        ("2.5", "1.5"),
        ("", ""),
        ("-1", "3"),
        ("3", "x"),
    ] {
        assert!(direct_insert(rows, cols).is_none(), "direct insert refuses {rows}x{cols}");
    }
    assert_eq!(direct_insert("3", "4").map(|table| table.body_rows), Some(3));
    assert_eq!(direct_insert("3", "4").map(|table| table.header_cols), Some(4));

    let mut later = Authoring::open();
    later.rows = "0".to_string();
    later.cols = "3".to_string();
    assert!(!later.submit());
    assert!(later.error_visible);
    assert!(later.article.is_empty());
    later.rows = "3".to_string();
    later.cols = "4".to_string();
    assert!(later.submit());
    assert_eq!(later.article.len(), 1);
    assert_eq!(later.saves, 1);
    assert!(!later.error_visible);
    assert_eq!(later.error_message, "");
    assert!(!later.rows_invalid && !later.cols_invalid);
}
