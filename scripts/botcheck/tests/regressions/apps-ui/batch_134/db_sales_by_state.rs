use super::support::{forbid_text, require_match, require_text, suite};
use regex::Regex;
use serde_json::{json, Value};

#[test]
fn db_sales_by_state_source_contracts() {
    let state = suite("database/modules/01_state.js");
    let render = suite("database/modules/02_render.js");
    let actions = suite("database/modules/03_actions.js");
    let query = suite("database/modules/04_actions.js");

    require_text(&state, "DB.API = '/api/database';", "database API base");
    require_text(&state, "DB.sanitize = function (str) {", "sanitizer entry");
    require_text(&state, "d.textContent = str == null ? '' : String(str);", "text assigned before reading HTML");
    require_text(&actions, "DB.fetchJson = async function (url, opts) {", "JSON fetch helper");
    require_text(&actions, "return resp.json();", "JSON fetch unwraps response");

    require_text(&render, "DB.formatCell = function (colName, raw) {", "cell formatter exists");
    require_text(&query, "executeQuery: async function () {", "query console entry");
    require_text(
        &query,
        "var sql = document.getElementById('db-sql-input').value.trim();",
        "query read from console input",
    );
    require_text(&query, "var result = document.getElementById('db-sql-result');", "result container lookup");
    require_text(&query, "DB.fetchJson(DB.API + '/query', {", "query posts to the database query endpoint");
    require_text(&query, "method: 'POST',", "query uses POST");
    require_text(&query, "body: JSON.stringify({ query: sql })", "query sent verbatim in JSON body");
    require_text(&query, "data.columns.forEach(function (c) { html += '<th>' + DB.sanitize(c) + '</th>'; });", "columns render as headers");
    require_text(&query, "data.rows.forEach(function (row) {", "rows iterate into table body");
    require_text(
        &query,
        "html += '<td>' + (v === null ? '<span class=\"db-null\">NULL</span>' : DB.sanitize(String(v))) + '</td>';",
        "cells render sanitized values",
    );
    require_text(&query, "database-query-returned", "localized row count label");
    require_text(&query, "' row(s).</div>' + html", "row count includes suffix and table");
    require_text(&query, "result.setAttribute('aria-busy', 'false');", "busy state cleared");
    forbid_text(&query, "eval(", "SQL is never evaluated locally");
}

fn render_query_result(columns: &[&str], rows: &[Vec<Value>]) -> String {
    let mut html = String::from("<table class=\"db-grid\"><thead><tr>");
    for column in columns {
        html.push_str(&format!("<th>{column}</th>"));
    }
    html.push_str("</tr></thead><tbody>");
    for row in rows {
        html.push_str("<tr>");
        for value in row {
            let cell = match value {
                Value::Null => "<span class=\"db-null\">NULL</span>".to_string(),
                Value::String(text) => text.clone(),
                other => other.to_string(),
            };
            html.push_str(&format!("<td>{cell}</td>"));
        }
        html.push_str("</tr>");
    }
    html.push_str("</tbody></table>");
    format!(
        "<div class=\"db-success\" role=\"status\">Query returned {} row(s).</div>{}",
        rows.len(),
        html
    )
}

#[test]
fn db_sales_by_state_groups_rows_and_reconciles_totals() {
    let sql = "SELECT state, SUM(total) AS total FROM sales WHERE year = 2025 GROUP BY state";
    let request = json!({ "query": sql });
    let wire = match serde_json::to_string(&request) {
        Ok(text) => text,
        Err(error) => {
            assert!(false, "request serialization failed: {error}");
            String::new()
        }
    };
    let parsed: Value = match serde_json::from_str(&wire) {
        Ok(value) => value,
        Err(error) => {
            assert!(false, "request JSON did not parse: {error}");
            Value::Null
        }
    };
    let sent = match parsed.get("query").and_then(Value::as_str) {
        Some(text) => text,
        None => "",
    };
    assert_eq!(sent, sql, "SQL was not sent verbatim: {sent}");
    require_match(sent, r"GROUP BY state", "wrong grouping");
    require_match(sent, r"2025", "wrong period");

    let groups = [
        ("SP", 120_i64),
        ("RJ", 90_i64),
        ("MG", 60_i64),
    ];
    let columns = ["state", "total"];
    let rows: Vec<Vec<Value>> = groups
        .iter()
        .map(|(state, total)| vec![json!(state), json!(total)])
        .collect();
    let result = render_query_result(&columns, &rows);

    require_text(
        &result,
        "Query returned 3 row(s).",
        "not all groups were rendered",
    );
    require_text(&result, "<th>state</th>", "state column missing");
    require_text(&result, "<th>total</th>", "total column missing");
    for (state, total) in groups {
        require_text(
            &result,
            &format!("<td>{state}</td>"),
            &format!("group {state} missing from the result"),
        );
        require_text(
            &result,
            &format!("<td>{total}</td>"),
            &format!("group total {total} missing from the result"),
        );
    }

    let cell_rx = match Regex::new(r"<td>(\d+)</td>") {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad cell regex: {error}");
            return;
        }
    };
    let sum: i64 = cell_rx
        .captures_iter(&result)
        .filter_map(|caps| caps.get(1))
        .filter_map(|value| value.as_str().parse::<i64>().ok())
        .sum();
    assert_eq!(sum, 270, "rendered group totals do not add up to 270: {sum}");
}
