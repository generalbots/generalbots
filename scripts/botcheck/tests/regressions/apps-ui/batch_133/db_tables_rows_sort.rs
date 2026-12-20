//! Rust port of botui/ui/suite/tests/webtest-uat-gaps/06_db_tables_rows_sort.js.

use super::support::{find_index, require_text, suite};

#[derive(Clone, Debug)]
struct Request {
    url: String,
}

#[derive(Clone, Debug)]
struct Row {
    id: i64,
    email: String,
}

struct DatabaseApp {
    requests: Vec<Request>,
    table_list_html: String,
    grid_html: String,
    current_header: String,
    row_count_text: String,
    current_table: Option<String>,
    sort_column: Option<String>,
    sort_order: String,
    page: usize,
    page_size: usize,
    columns: Vec<String>,
    total: usize,
    rows: Vec<Row>,
}

impl DatabaseApp {
    fn new() -> Self {
        Self {
            requests: Vec::new(),
            table_list_html: String::new(),
            grid_html: String::new(),
            current_header: String::new(),
            row_count_text: String::new(),
            current_table: None,
            sort_column: None,
            sort_order: "asc".to_string(),
            page: 0,
            page_size: 50,
            columns: Vec::new(),
            total: 0,
            rows: Vec::new(),
        }
    }

    fn refresh_schema(&mut self) {
        self.requests.push(Request {
            url: "/api/database/schema".to_string(),
        });
        let tables: &[(&str, usize, u32)] = &[("customers", 2, 120), ("orders", 3, 42)];
        let mut html = String::new();
        for (name, cols, rows) in tables {
            html.push_str(&format!(
                "<div class=\"db-table-item\" data-table=\"{name}\">\
                 <span class=\"db-table-name\">{name}</span>\
                 <span class=\"db-table-meta\">{cols} cols &middot; {rows} rows</span></div>"
            ));
        }
        self.table_list_html = html;
    }

    fn select_table(&mut self, name: &str) {
        self.page = 0;
        self.sort_column = None;
        self.load_table_data(name);
    }

    fn sort_by(&mut self, col: &str) {
        let Some(current) = self.current_table.clone() else {
            return;
        };
        if self.sort_column.as_deref() == Some(col) {
            self.sort_order = if self.sort_order == "asc" {
                "desc".to_string()
            } else {
                "asc".to_string()
            };
        } else {
            self.sort_column = Some(col.to_string());
            self.sort_order = "asc".to_string();
        }
        self.page = 0;
        self.load_table_data(&current);
    }

    fn load_table_data(&mut self, table: &str) {
        self.current_table = Some(table.to_string());
        let mut url = format!(
            "/api/database/table/{table}/data?page={}&page_size={}",
            self.page + 1,
            self.page_size
        );
        if let Some(col) = &self.sort_column {
            url.push_str(&format!("&sort={col}&sort_order={}", self.sort_order));
        }
        self.requests.push(Request { url });
        self.current_header = table.to_string();
        self.columns = vec!["id".to_string(), "email".to_string()];
        self.total = 3;
        self.rows = vec![
            Row {
                id: 3,
                email: "carol@example.com".to_string(),
            },
            Row {
                id: 1,
                email: "alice@example.com".to_string(),
            },
            Row {
                id: 2,
                email: "bob@example.com".to_string(),
            },
        ];
        if self.sort_column.as_deref() == Some("email") {
            if self.sort_order == "desc" {
                self.rows.sort_by(|a, b| b.email.cmp(&a.email));
            } else {
                self.rows.sort_by(|a, b| a.email.cmp(&b.email));
            }
        }
        self.row_count_text = format!("{} rows", self.total);
        self.render_grid();
    }

    fn render_grid(&mut self) {
        let mut html = String::from(
            "<div class=\"db-grid-wrap\"><table class=\"db-grid\"><thead><tr>",
        );
        for col in &self.columns {
            let arrow = if self.sort_column.as_deref() == Some(col.as_str()) {
                if self.sort_order == "asc" {
                    "<span class=\"db-sort-arrow\">&#9650;</span>"
                } else {
                    "<span class=\"db-sort-arrow\">&#9660;</span>"
                }
            } else {
                ""
            };
            html.push_str(&format!(
                "<th data-col=\"{col}\"><span class=\"db-th-label\">{col}</span>{arrow}</th>"
            ));
        }
        html.push_str("</tr></thead><tbody>");
        for (index, row) in self.rows.iter().enumerate() {
            html.push_str(&format!(
                "<tr class=\"db-tr\" data-row=\"{index}\">\
                 <td data-col=\"id\">{}</td><td data-col=\"email\">{}</td></tr>",
                row.id, row.email
            ));
        }
        html.push_str("</tbody></table></div>");
        self.grid_html = html;
    }
}

#[test]
fn database_sources_render_counts_and_sort_modifiers() {
    let state = suite("database/modules/01_state.js");
    let render = suite("database/modules/02_render.js");
    let actions = suite("database/modules/03_actions.js");
    let app = suite("database/modules/04_actions.js");

    require_text(&state, "DB.API = '/api/database';", "database API prefix");
    require_text(&state, "DB.sortOrder = 'asc';", "default sort order");
    require_text(&state, "DB.pageSize = 50;", "default page size");
    require_text(&render, "DB.renderTableList = function (list) {", "table list renderer");
    require_text(&render, "' cols &middot; ' + rows + ' rows", "table row count label");
    require_text(
        &render,
        "(DB.sortOrder === 'asc' ? '&#9650;' : '&#9660;')",
        "sort arrow markers",
    );
    require_text(
        &actions,
        "var data = await DB.fetchJson(DB.API + '/schema');",
        "schema fetch",
    );
    require_text(
        &actions,
        "DB.API + '/table/' + encodeURIComponent(tableName) + '/data?page='",
        "table data endpoint",
    );
    require_text(
        &actions,
        "if (DB.sortColumn) url += '&sort=' + encodeURIComponent(DB.sortColumn) + '&sort_order=' + DB.sortOrder;",
        "sort query parameters",
    );
    require_text(
        &actions,
        "count.textContent = DB.totalCount + ' rows';",
        "row count text updates",
    );
    require_text(
        &actions,
        "DBApp.sortBy(th.getAttribute('data-col'));",
        "header click sorts column",
    );
    require_text(&app, "refreshSchema: DB.loadSchema,", "refreshSchema exposed");
    require_text(&app, "selectTable: function (name) {", "selectTable exposed");
    require_text(&app, "DB.loadTableData(name);", "selectTable loads data");
    require_text(&app, "sortBy: function (col) {", "sortBy exposed");
    require_text(
        &app,
        "DB.sortOrder = (DB.sortOrder === 'asc') ? 'desc' : 'asc';",
        "repeat sort toggles order",
    );
    require_text(&app, "DB.sortColumn = col;", "new sort column records column");
}

#[test]
fn database_lists_tables_opens_rows_and_toggles_sort() {
    let mut app = DatabaseApp::new();
    app.refresh_schema();
    assert!(
        app.table_list_html.contains("customers"),
        "customers missing from table list: {}",
        app.table_list_html
    );
    assert!(
        app.table_list_html.contains("120 rows"),
        "customer row count missing: {}",
        app.table_list_html
    );
    assert!(
        app.table_list_html.contains("42 rows"),
        "order row count missing: {}",
        app.table_list_html
    );

    app.select_table("customers");
    assert_eq!(
        app.current_header, "customers",
        "selected table not shown in the header"
    );
    assert!(
        app.grid_html.contains("alice@example.com"),
        "first rows not rendered: {}",
        app.grid_html
    );
    assert_eq!(
        app.row_count_text, "3 rows",
        "row count not updated after opening the table"
    );

    app.sort_by("email");
    let asc_url = match app
        .requests
        .iter()
        .rev()
        .find(|call| call.url.contains("/table/customers/data"))
    {
        Some(call) => call.url.clone(),
        None => {
            assert!(false, "missing ascending data request");
            return;
        }
    };
    assert!(
        asc_url.contains("sort=email"),
        "sort column not sent: {asc_url}"
    );
    assert!(
        asc_url.contains("sort_order=asc"),
        "ascending order not requested: {asc_url}"
    );
    let alice_at = find_index(&app.grid_html, "alice@example.com", "ascending alice row");
    let bob_at = find_index(&app.grid_html, "bob@example.com", "ascending bob row");
    assert!(
        alice_at < bob_at,
        "ascending rows not reordered: {}",
        app.grid_html
    );
    assert!(
        app.grid_html.contains("&#9650;"),
        "ascending sort arrow missing"
    );

    app.sort_by("email");
    let desc_url = match app
        .requests
        .iter()
        .rev()
        .find(|call| call.url.contains("/table/customers/data"))
    {
        Some(call) => call.url.clone(),
        None => {
            assert!(false, "missing descending data request");
            return;
        }
    };
    assert!(
        desc_url.contains("sort_order=desc"),
        "descending order not requested: {desc_url}"
    );
    let carol_at = find_index(&app.grid_html, "carol@example.com", "descending carol row");
    let alice_desc_at = find_index(&app.grid_html, "alice@example.com", "descending alice row");
    assert!(
        carol_at < alice_desc_at,
        "descending rows not reordered: {}",
        app.grid_html
    );
    assert!(
        app.grid_html.contains("&#9660;"),
        "descending sort arrow missing"
    );
}
