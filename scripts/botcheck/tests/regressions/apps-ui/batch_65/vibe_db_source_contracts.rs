use super::support::{matches, read, require_text};
use super::vibe_db_csv::parse_csv;
use super::vibe_db_model::{draft_key, CellInput, DbModel, TableInfo};
use serde_json::json;

fn table(name: &str, row_count: i64) -> TableInfo {
    TableInfo {
        name: name.to_string(),
        row_count,
    }
}

fn load_payload(name: &str, id: i64) -> serde_json::Value {
    json!({
        "columns": ["id", "name"],
        "rows": [{ "id": id, "name": name }],
        "total_rows": 1,
        "pk_column": "id"
    })
}

#[test]
fn vibe_db_source_contracts() {
    let context = read("botui/ui/suite/vibe/dialog-db/01_context.js");
    for needle in [
        "function cellValue(",
        "function csvText(",
        "function csvQuote(",
        "function buildCsv(",
        "function draftKey(",
        "M.defaultState = defaultState;",
    ] {
        require_text(&context, needle, "vibe db context helper");
    }
    let edit = read("botui/ui/suite/vibe/dialog-db/04_grid_edit.js");
    for needle in [
        "function renderTableList()",
        "function saveCell(input)",
        "async function deleteRow(row)",
        "async function insertRow()",
        "function updateMutationControls()",
        "/api/database/table/",
    ] {
        require_text(&edit, needle, "vibe db grid edit contract");
    }
    let grid = read("botui/ui/suite/vibe/dialog-db/05_grid.js");
    for needle in [
        "function activeLoad(req)",
        "function activeQuery(req)",
        "function renderGrid()",
        "function loadTableData()",
        "function runQuery()",
        "function exportCsv(scope)",
        "Query error: {detail}",
        "Query returned no rows.",
        "{count} rows affected",
    ] {
        require_text(&grid, needle, "vibe db grid contract");
    }
    let pt_br = read("botlib/locales/pt-BR/suite-vibe.ftl");
    require_text(
        &pt_br,
        "vibe-db-export-page = Exportar página atual",
        "pt-BR page export label",
    );
}

#[test]
fn stale_table_responses_and_failures_are_ignored() {
    let mut db = DbModel::new();
    db.env = "production".to_string();
    db.tables = vec![table("apples", 1), table("pears", 1)];
    db.mode = "table".to_string();
    db.table = Some(table("apples", 1));
    db.page = 1;
    db.load_table_data();
    assert!(db.requests[0].endpoint.contains("/table/apples/data"), "loads apples");
    db.table = Some(table("pears", 1));
    db.page = 1;
    db.load_table_data();
    assert!(db.requests[1].endpoint.contains("/table/pears/data"), "loads pears");
    db.resolve_request(1, &load_payload("pear", 2));
    assert_eq!(db.label, "pears — 2 cols", "pears label paints");
    assert!(db.grid.contains("pear"), "pears row paints");
    db.resolve_request(0, &load_payload("apple", 1));
    assert_eq!(db.label, "pears — 2 cols", "stale apples success keeps pears label");
    assert!(!db.grid.contains("apple"), "stale apples row never paints under pears");
    assert!(db.grid.contains("pear"), "pears row survives stale response");

    db.table = Some(table("apples", 1));
    db.load_table_data();
    db.table = Some(table("pears", 1));
    db.load_table_data();
    db.table = Some(table("apples", 1));
    db.load_table_data();
    db.resolve_request(4, &load_payload("fresh-apple", 10));
    db.resolve_request(3, &load_payload("stale-pear", 20));
    db.resolve_request(2, &load_payload("stale-apple", 30));
    assert!(db.grid.contains("fresh-apple"), "A -> B -> A keeps newest A response");
    assert!(!db.grid.contains("stale-"), "older A and B responses are ignored");

    db.table = Some(table("pears", 1));
    db.load_table_data();
    db.table = Some(table("apples", 1));
    db.load_table_data();
    db.resolve_request(6, &load_payload("usable", 1));
    db.resolve_error(5, "slow failure");
    assert!(db.grid.contains("usable"), "a stale failure keeps the usable grid");
    assert!(!db.grid.contains("Load error"), "a stale failure does not paint Load error");
}

#[test]
fn query_results_are_read_only_and_guard_stale_queries() {
    let mut db = DbModel::new();
    db.run_query("SELECT id, name FROM apples");
    assert_eq!(db.requests[0].endpoint, "/api/database/query");
    assert!(db.mode == "query" && db.table.is_none(), "query clears table write target");
    db.resolve_request(
        0,
        &json!({
            "columns": ["id", "name"],
            "rows": [{ "id": 23, "name": "Pear" }]
        }),
    );
    assert!(
        matches(&db.label, r"^Query result — 2 cols · \d+ ms$"),
        "query heading carries count and duration"
    );
    assert!(db.grid.contains("Pear"), "query row renders");
    assert!(!db.grid.contains("vibe-cell"), "query cells are not editable");
    assert!(!db.grid.contains("vibe-del-btn"), "query rows have no delete control");
    assert!(db.insert_disabled, "Insert is disabled for query results");
    assert!(!db.export_disabled, "query results keep export available");
    assert!(db.export_page_disabled, "page-only export is disabled for query results");

    let before_mutations = db.requests.len();
    db.delete_row(&json!({ "id": 23, "name": "Pear" }));
    db.insert_row();
    let stale_cell = CellInput {
        table: "apples".to_string(),
        env: "production".to_string(),
        project: "project-1".to_string(),
        col: "name".to_string(),
        pk: "23".to_string(),
        orig: "Pear".to_string(),
        orig_null: false,
        mode: None,
        page: None,
        value: "Apricot".to_string(),
    };
    db.save_cell(&stale_cell);
    assert_eq!(db.requests.len(), before_mutations, "no table write from query result");
    let key = draft_key("apples", "production", "project-1", "23", "name");
    assert_eq!(db.drafts.get(&key).map(String::as_str), Some("Apricot"), "query edit kept as draft");

    db.run_query("SELECT id FROM apples WHERE false");
    let empty_index = db.requests.len() - 1;
    db.resolve_request(empty_index, &json!({ "columns": ["id"], "rows": [] }));
    assert!(db.grid.contains("Query returned no rows."), "empty query message");

    db.run_query("SELECT broken");
    let broken_index = db.requests.len() - 1;
    db.resolve_request(broken_index, &json!({ "error": "syntax error" }));
    assert!(db.grid.contains("Query error: syntax error"), "failed query message");
    assert!(db.label.contains("failed"), "failed query heading says failed");

    db.run_query("SELECT a");
    let query_a = db.requests.len() - 1;
    db.run_query("SELECT b");
    let query_b = db.requests.len() - 1;
    db.resolve_request(
        query_b,
        &json!({ "columns": ["name"], "rows": [{ "name": "bee" }] }),
    );
    db.resolve_request(
        query_a,
        &json!({ "columns": ["name"], "rows": [{ "name": "ay" }] }),
    );
    assert!(db.grid.contains("bee") && !db.grid.contains("ay"), "stale query ignored");

    db.run_query("UPDATE apples SET name='x'");
    let affected_index = db.requests.len() - 1;
    db.resolve_request(affected_index, &json!({ "affected_rows": 3 }));
    assert!(db.grid.contains("3 rows affected"), "affected-row command shows its count");
}

#[test]
fn table_selection_and_stale_cell_drafts() {
    let mut db = DbModel::new();
    db.tables = vec![table("apples", 1), table("pears", 1)];
    db.render_table_list();
    let apple_row = db
        .table_list_rows
        .iter()
        .position(|row| row.html.contains("apples"));
    assert!(apple_row.is_some(), "the table list rendered an apples row");
    let apple_index = match apple_row {
        Some(index) => index,
        None => return,
    };
    let request_before = db.requests.len();
    db.click_table_row(apple_index);
    let return_index = db.requests.len().saturating_sub(1);
    assert!(return_index >= request_before, "clicking a table starts a load");
    assert!(db.mode == "table" && !db.ready, "table mode waits for loaded data");
    assert!(db.insert_disabled, "mutations stay disabled until table is ready");
    db.resolve_request(return_index, &load_payload("apple", 1));
    assert!(db.ready && db.grid.contains("vibe-cell"), "table cells editable after load");
    assert!(!db.insert_disabled, "Insert is enabled for a ready table");

    let before_stale = db.requests.len();
    let stale = CellInput {
        table: "pears".to_string(),
        env: "production".to_string(),
        project: "project-1".to_string(),
        col: "name".to_string(),
        pk: "1".to_string(),
        orig: "pear".to_string(),
        orig_null: false,
        mode: None,
        page: None,
        value: "Pear2".to_string(),
    };
    db.save_cell(&stale);
    assert_eq!(db.requests.len(), before_stale, "stale cell edit sends no update");
    let key = draft_key("pears", "production", "project-1", "1", "name");
    assert_eq!(db.drafts.get(&key).map(String::as_str), Some("Pear2"), "stale draft preserved");
}

#[test]
fn csv_exports_cover_quotes_positional_fields_and_paging() {
    let mut db = DbModel::new();
    db.mode = "table".to_string();
    db.table = Some(table("apples", 2));
    db.cols = vec!["id".to_string(), "name".to_string()];
    db.rows = vec![
        json!({ "id": 7, "name": "Café \"do Sul\"" }),
        json!({ "id": 8, "name": "Pear, sweet" }),
    ];
    db.pk = Some("id".to_string());
    db.total = 2;
    db.ready = true;
    db.export_csv("all");
    assert!(db.downloads.len() == 1 && db.downloads[0].filename == "apples.csv", "table export name");
    let rows = parse_csv(&db.downloads[0].text);
    assert_eq!(rows[0].join("|"), "id|name", "CSV headers quoted cleanly");
    assert!(rows[1][0] == "7" && rows[1][1] == "Café \"do Sul\"", "quotes survive");
    assert!(rows[2][0] == "8" && rows[2][1] == "Pear, sweet", "commas survive");

    db.cols = vec![
        "id".to_string(),
        "active".to_string(),
        "score".to_string(),
        "note".to_string(),
    ];
    db.rows = vec![json!({ "id": 0, "active": false, "score": 0, "note": null })];
    db.total = 1;
    db.clear_downloads();
    db.export_csv("all");
    let rows = parse_csv(&db.downloads[0].text);
    assert_eq!(rows[1].join("|"), "0|false|0|", "zero, false and null preserved");

    db.mode = "query".to_string();
    db.cols = vec!["id".to_string(), "name".to_string()];
    db.rows = vec![
        json!({ "c1": 7, "c2": "Café \"do Sul\"" }),
        json!({ "c1": 8, "c2": "Line\nTwo" }),
    ];
    db.clear_downloads();
    db.export_csv("all");
    let rows = parse_csv(&db.downloads[0].text);
    assert!(rows[1][0] == "7" && rows[1][1] == "Café \"do Sul\"", "positional query fields");
    assert!(rows[2][0] == "8" && rows[2][1] == "Line\nTwo", "multiline survives CSV quoting");

    db.cols = vec!["c1".to_string(), "name".to_string()];
    db.rows = vec![json!({ "c1": "named-c1", "name": "x" })];
    db.clear_downloads();
    db.export_csv("all");
    let rows = parse_csv(&db.downloads[0].text);
    assert_eq!(rows[1][0], "named-c1", "real column named c1 prefers named value");

    let many_rows = (1..=201)
        .map(|index| json!({ "id": index, "name": format!("row-{index}") }))
        .collect::<Vec<_>>();
    db.mode = "table".to_string();
    db.table = Some(table("tickets", 201));
    db.cols = vec!["id".to_string(), "name".to_string()];
    db.rows = many_rows[..100].to_vec();
    db.total = 201;
    db.page = 1;
    db.page_size = 100;
    db.pk = Some("id".to_string());
    db.ready = true;
    db.clear_downloads();
    db.export_csv("all");
    let all_index = db.requests.len() - 1;
    assert!(
        db.requests[all_index]
            .endpoint
            .contains("/table/tickets/data?page=1&page_size=1000"),
        "all-table export asks for the whole table"
    );
    db.resolve_request(
        all_index,
        &json!({
            "columns": ["id", "name"],
            "rows": many_rows,
            "total_rows": 201,
            "pk_column": "id"
        }),
    );
    let rows = parse_csv(&db.downloads[0].text);
    assert_eq!(rows.len(), 202, "all-table export has 201 data rows plus header");
    assert_eq!(rows[201][0], "201", "last row of the whole table is present");

    db.clear_downloads();
    db.export_csv("page");
    let page_download = match db.downloads.last() {
        Some(download) => download,
        None => return,
    };
    let rows = parse_csv(&page_download.text);
    assert_eq!(rows.len(), 101, "page export has exactly 100 rows plus header");
    assert_eq!(page_download.filename, "tickets-page-1.csv", "page export names page");

    db.table = Some(table("pears", 1));
    db.cols = vec!["id".to_string(), "name".to_string()];
    db.rows = vec![json!({ "id": 1, "name": "Pear" })];
    db.total = 1;
    db.pk = Some("id".to_string());
    db.ready = true;
    let editable = CellInput {
        table: "pears".to_string(),
        env: "production".to_string(),
        project: "project-1".to_string(),
        col: "name".to_string(),
        pk: "1".to_string(),
        orig: "Pear".to_string(),
        orig_null: false,
        mode: None,
        page: None,
        value: "Apricot".to_string(),
    };
    db.save_cell(&editable);
    let put_index = db.requests.len() - 1;
    assert!(
        db.requests[put_index].method == "PUT"
            && db.requests[put_index].endpoint.contains("/table/pears/row/1"),
        "edit targets rendered table and key"
    );
    db.resolve_request(put_index, &json!({ "success": true }));
    db.clear_downloads();
    db.export_csv("all");
    let rows = parse_csv(&db.downloads[0].text);
    assert_eq!(rows[1][1], "Apricot", "second export includes acknowledged edit");
}
