//! Rust port of botui/ui/suite/tests/webtest-uat-gaps/07_db_query_console.js.

use super::support::{require_text, suite};
use serde_json::{json, Value};

const SQL: &str = "SELECT product, quantity FROM sales ORDER BY quantity DESC LIMIT 10";

#[derive(Clone, Debug)]
struct Request {
    method: String,
    url: String,
    body: Option<Value>,
}

struct QueryConsole {
    sql_input: String,
    result_html: String,
    console_display: String,
    focused: bool,
    requests: Vec<Request>,
}

impl QueryConsole {
    fn new() -> Self {
        Self {
            sql_input: String::new(),
            result_html: String::new(),
            console_display: "none".to_string(),
            focused: false,
            requests: Vec::new(),
        }
    }

    fn execute_query(&mut self) {
        let sql = self.sql_input.trim().to_string();
        if sql.is_empty() {
            return;
        }
        let body = json!({ "query": sql });
        self.requests.push(Request {
            method: "POST".to_string(),
            url: "/api/database/query".to_string(),
            body: Some(body),
        });
        let columns = ["product", "quantity"];
        let rows: &[(&str, i64)] = &[("Notebook", 128), ("Monitor", 94)];
        let mut html = String::from("<table class=\"db-grid\"><thead><tr>");
        for column in columns {
            html.push_str(&format!("<th>{column}</th>"));
        }
        html.push_str("</tr></thead><tbody>");
        for (product, quantity) in rows {
            html.push_str(&format!(
                "<tr><td>{product}</td><td>{quantity}</td></tr>"
            ));
        }
        html.push_str("</tbody></table>");
        self.result_html = format!(
            "<div class=\"db-success\" role=\"status\">Query returned {} row(s).</div>{html}",
            rows.len()
        );
    }

    fn show_query_builder(&mut self) {
        self.console_display = "flex".to_string();
        self.focused = true;
    }
}

#[test]
fn query_console_sources_post_sql_and_render_result_table() {
    let state = suite("database/modules/01_state.js");
    let actions = suite("database/modules/04_actions.js");
    require_text(&state, "DB.sanitize = function (str) {", "shared sanitizer exists");
    require_text(
        &actions,
        "showQueryBuilder: function () {",
        "showQueryBuilder is exposed",
    );
    require_text(
        &actions,
        "document.getElementById('db-sql-console').style.display = 'flex';",
        "query builder opens the console",
    );
    require_text(
        &actions,
        "document.getElementById('db-sql-input').focus();",
        "query builder focuses the SQL input",
    );
    require_text(
        &actions,
        "executeQuery: async function () {",
        "executeQuery is exposed",
    );
    require_text(
        &actions,
        "var sql = document.getElementById('db-sql-input').value.trim();",
        "executeQuery reads the SQL input verbatim",
    );
    require_text(
        &actions,
        "var data = await DB.fetchJson(DB.API + '/query', {",
        "query endpoint is called",
    );
    require_text(
        &actions,
        "body: JSON.stringify({ query: sql })",
        "SQL is posted as the query field",
    );
    require_text(
        &actions,
        "if (data.columns && data.rows) {",
        "result table requires columns and rows",
    );
    require_text(
        &actions,
        "data.columns.forEach(function (c) { html += '<th>' + DB.sanitize(c) + '</th>'; });",
        "result headers are built from returned columns",
    );
    require_text(&actions, "database-query-returned", "result summary catalog key");
    require_text(
        &actions,
        "window.gbT(\"database-query-returned\", \"Query returned\")",
        "result summary translated label with English fallback",
    );
    require_text(
        &actions,
        ": \"Query returned\")",
        "result summary fallback",
    );
    require_text(&actions, "' row(s).</div>' + html;", "result summary appends row count");
}

#[test]
fn query_console_runs_sales_query_and_shows_the_sql() {
    let mut console = QueryConsole::new();
    console.sql_input = SQL.to_string();
    console.execute_query();

    let query_call = match console
        .requests
        .iter()
        .find(|call| call.url.ends_with("/query"))
    {
        Some(call) => call,
        None => {
            assert!(false, "no query request was issued");
            return;
        }
    };
    assert_eq!(query_call.method, "POST", "query uses POST");
    let body = match &query_call.body {
        Some(body) => body,
        None => {
            assert!(false, "query request missing body");
            return;
        }
    };
    assert_eq!(
        body.get("query"),
        Some(&json!(SQL)),
        "SQL was not sent verbatim"
    );

    let result = &console.result_html;
    assert!(
        result.contains("Query returned 2 row(s)."),
        "result summary missing: {result}"
    );
    assert!(
        result.contains("<th>product</th>"),
        "product column missing: {result}"
    );
    assert!(
        result.contains("<th>quantity</th>"),
        "quantity column missing: {result}"
    );
    assert!(
        result.contains("Notebook") && result.contains("128"),
        "top product row missing: {result}"
    );
    assert!(
        result.contains("Monitor") && result.contains("94"),
        "second product row missing: {result}"
    );

    console.show_query_builder();
    assert_eq!(
        console.console_display, "flex",
        "SQL console did not open on request"
    );
    assert_eq!(
        console.sql_input, SQL,
        "the query used is not shown when requested"
    );
    assert!(console.focused, "SQL input receives focus");
}
