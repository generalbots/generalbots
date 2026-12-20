//! Offline Rust botcheck regression for #4420.
//!
//! A single row edit must target one identified row, compare the reviewed
//! values inside the same locked transaction as the write, refuse composite
//! keys before any write, keep drafts on stale conflicts, and ignore late
//! responses after a table/editor switch. Source-only checks: no server,
//! browser, database, Node or Python.

use std::fs;
use std::path::PathBuf;

const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read(rel: &str) -> String {
    let path = root().join(rel);
    match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => panic!("read {}: {error}", path.display()),
    }
}

fn contains(source: &str, needle: &str, label: &str) {
    assert!(source.contains(needle), "{label}: missing `{needle}`");
}

fn excludes(source: &str, needle: &str, label: &str) {
    assert!(!source.contains(needle), "{label}: unexpected `{needle}`");
}

fn position(source: &str, needle: &str, label: &str) -> usize {
    source
        .find(needle)
        .unwrap_or_else(|| panic!("{label}: missing `{needle}`"))
}

fn between<'a>(source: &'a str, start: &str, end: &str) -> &'a str {
    let first = position(source, start, "block start");
    let rest = &source[first + start.len()..];
    match rest.find(end) {
        Some(last) => &rest[..last],
        None => rest,
    }
}

#[test]
fn row_update_route_is_wired_and_transactional() {
    let routes = read("botserver/crates/botdatabase/src/routes.rs");
    contains(
        &routes,
        ".route(\"/api/database/table/:name/row\", post(handlers::insert_row).put(handlers::update_row))",
        "row editor save route",
    );
    contains(
        &routes,
        ".route(\"/api/database/table/:name/row/:id\", delete(handlers::delete_row).put(handlers::update_row_by_pk))",
        "single-cell update route",
    );

    let row_update = read("botserver/crates/botdatabase/src/handlers/row_update.rs");
    assert_eq!(
        row_update.matches("conn.transaction::<(), RowUpdateError, _>").count(),
        2,
        "both update handlers run the write inside one transaction"
    );
    contains(
        &row_update,
        ".map_err(RowUpdateError::into_http)?;",
        "typed row update errors reach HTTP",
    );
    contains(
        &row_update,
        "conn.transaction::<(), RowUpdateError, _>(|tx| {\n        apply_row_update(",
        "route transaction delegates to apply_row_update",
    );
    let http = between(&row_update, "fn into_http(", "fn primary_key_columns(");
    contains(&http, "Self::BadRequest(code, message) => (", "typed bad request");
    contains(&http, "Self::Conflict(code, message) => (", "typed conflict");
    contains(&http, "StatusCode::CONFLICT", "conflicts use HTTP 409");
    contains(&http, "StatusCode::BAD_REQUEST", "invalid requests use HTTP 400");
    excludes(&row_update, "unwrap(", "production unwrap");
    excludes(&row_update, "expect(", "production expect");
    excludes(&row_update, "panic!", "production panic");
}

#[test]
fn composite_key_edit_is_refused_before_any_write() {
    let row_update = read("botserver/crates/botdatabase/src/handlers/row_update.rs");
    let pk_query = between(
        &row_update,
        "fn primary_key_columns(",
        "fn table_column_types(",
    );
    contains(&pk_query, "i.indisprimary", "primary key lookup uses the catalog");
    contains(&pk_query, "a.attnum = ANY(i.indkey)", "primary key lookup loads every key column");
    contains(&pk_query, "WHERE i.indisprimary AND a.attrelid = to_regclass($1)", "lookup is table-scoped");
    contains(&pk_query, ".bind::<diesel::sql_types::Text, _>(table)", "table name is bound, not interpolated");
    excludes(&row_update, "pk_info[0]", "composite keys are not collapsed to the first column");

    contains(&row_update, "if primary_keys.is_empty() {", "missing primary key refused");
    contains(&row_update, "\"no_primary_key\"", "missing primary key code");
    contains(&row_update, "if primary_keys.len() != 1 {", "composite key refused");
    contains(&row_update, "\"composite_key_unsupported\"", "composite key conflict code");
    contains(
        &row_update,
        "This table has a composite primary key; row editing is refused because the editor cannot identify exactly one row safely.",
        "composite key limitation explained",
    );
    contains(
        &row_update,
        "if pk_col.is_empty() || pk_col != pk.column_name {",
        "unsafe primary key identifier refused",
    );
    let composite = position(&row_update, "if primary_keys.len() != 1 {", "composite refusal");
    let lock = position(&row_update, "SELECT TRUE AS locked", "row lock");
    let update = position(&row_update, "UPDATE {table} AS t", "row update");
    assert!(composite < lock, "composite refusal happens before locking a row");
    assert!(composite < update, "composite refusal happens before updating a row");

    let js = read("botui/ui/suite/database/modules/05b_row_editor_save.js");
    let guard = position(&js, "if (!targetTable || pkColumns.length !== 1) {", "client composite guard");
    let put = position(
        &js,
        "await DB.fetchJson(DB.API + '/table/' + encodeURIComponent(targetTable) + '/row'",
        "client row request",
    );
    assert!(guard < put, "client refuses composite keys before any request");
    contains(&js, "'db-composite-key-unsupported'", "client explains composite limitation");
    contains(&js, "code === 'composite_key_unsupported' || code === 'ambiguous_row'", "server composite refusal is shown");

    let editor = read("botui/ui/suite/database/modules/05_row_editor.js");
    contains(&editor, "if (pkColumns.length !== 1) {", "editor open refuses composite keys");
    contains(&editor, "saveButton.disabled = true;", "composite editor is read-only");
    contains(&editor, "'db-composite-key-unsupported'", "editor explains composite limitation");
}

#[test]
fn update_checks_expected_values_under_lock_and_requires_one_affected_row() {
    let row_update = read("botserver/crates/botdatabase/src/handlers/row_update.rs");
    contains(
        &row_update,
        "SELECT TRUE AS locked FROM {table} WHERE {pk_col} = CAST($1 AS text)::{pk_type} FOR UPDATE",
        "row lock is scoped to the single key",
    );
    contains(&row_update, "\"row_missing\"", "missing rows are recoverable conflicts");
    contains(
        &row_update,
        "This row no longer exists. Refresh the table and try again.",
        "missing row message",
    );

    let lock = position(&row_update, "FOR UPDATE", "row lock");
    let expected = position(&row_update, "IS NOT DISTINCT FROM", "expected snapshot check");
    let update = position(&row_update, "UPDATE {table} AS t", "row update");
    assert!(lock < expected, "row is locked before comparing the reviewed snapshot");
    assert!(expected < update, "snapshot check runs before the write inside the same transaction");

    let check = between(&row_update, "let predicates: Vec<String>", "let data_text");
    contains(&check, "update_map\n            .keys()", "only edited columns are compared");
    contains(&check, "(r.{name} IS NOT DISTINCT FROM t.{name})", "null-safe expected value comparison");
    contains(&check, "jsonb_populate_record(NULL::{table}", "expected values are bound through Diesel");
    contains(&check, "\"stale_row\"", "stale edit is a recoverable conflict");
    contains(
        &check,
        "This row changed since you opened it. Refresh the row and review your draft before saving.",
        "stale conflict explains the draft review",
    );
    contains(&check, ".bind::<diesel::sql_types::Text, _>(expected_text)", "snapshot is parameterized");
    contains(&check, ".bind::<diesel::sql_types::Text, _>(pk_value)", "primary key is parameterized");

    let write = between(&row_update, "let set_clauses: Vec<String>", "Ok(())");
    contains(&write, "update_map\n        .keys()", "only edited columns are updated");
    contains(&write, "jsonb_populate_record(NULL::{table}", "values are bound through Diesel");
    contains(&write, ".bind::<diesel::sql_types::Text, _>(data_text)", "update payload parameterized");
    contains(&write, "if affected == 0 {", "missing row check");
    contains(&write, "if affected != 1 {", "ambiguous multi-row update rejected");
    contains(&write, "\"ambiguous_row\"", "ambiguous update returns conflict");
    contains(
        &write,
        "The edit matched more than one row and was rolled back. Refresh the table and try again.",
        "ambiguous update is rolled back and explained",
    );

    let maps = between(&row_update, "fn build_update_maps(", "fn apply_row_update(");
    contains(&maps, "\"primary_key_read_only\"", "primary keys cannot be edited");
    contains(&maps, "\"unknown_column\"", "unknown columns refused");
    contains(&maps, "\"no_columns\"", "empty updates refused");
    contains(&maps, "\"expected_missing\"", "edited columns require original values");
    contains(&maps, "sanitize_identifier(name)", "column identifiers are sanitized");

    let tests = read("botserver/crates/botdatabase/src/handlers/row_update/tests.rs");
    contains(&tests, "PRIMARY KEY (tenant_id, item_id)", "disposable composite-key fixture");
    contains(&tests, "VALUES (1, 1, 'first'), (1, 2, 'second')", "two rows sharing the first key part");
    contains(&tests, "composite_key_unsupported", "composite-key runtime regression");
    contains(&tests, "stale_row", "two-editor stale conflict regression");
    contains(&tests, "concurrent-note", "concurrent unrelated-field change retained");
    contains(&tests, "single_key_edit_updates_one_row_and_survives_a_reload", "single-key persistence regression");
}

#[test]
fn client_preserves_draft_and_guards_late_responses_after_table_switch() {
    let save = read("botui/ui/suite/database/modules/05b_row_editor_save.js");
    let editor = read("botui/ui/suite/database/modules/05_row_editor.js");

    contains(&save, "var targetTable = DB.rowEditTable || DB.currentTable;", "captures target table at save start");
    contains(&save, "var columns = (DB.rowEditColumns && DB.rowEditColumns.length ? DB.rowEditColumns : DB.columns).slice();", "captures editor columns at save start");
    contains(&save, "var token = DB.rowEditToken;", "captures editor token at save start");
    contains(&save, "var index = DB.rowEditIndex;", "captures row index at save start");
    contains(&save, "var snapshot = Object.assign({}, DB.rowEditSnapshot);", "captures reviewed snapshot at save start");
    contains(
        &save,
        "body: JSON.stringify({ pk_value: String(pkValue), data: data, expected: expected })",
        "request carries key, edited values and original values",
    );

    contains(&editor, "DB.rowEditTable = DB.currentTable;", "opening an editor pins its table");
    contains(&editor, "DB.rowEditToken = (DB.rowEditToken || 0) + 1;", "opening an editor invalidates older saves");
    contains(&editor, "DB.rowEditSnapshot = Object.assign({}, DB.rows[row]);", "opening an editor snapshots the row");

    let success = between(&save, "await DB.fetchJson(DB.API + '/table/'", "} catch (e) {");
    contains(&success, "if (token === DB.rowEditToken) {", "late success is ignored after editor/token change");
    contains(&success, "var refreshTarget = DB.currentTable === targetTable;", "refresh is limited to the original table");
    contains(&success, "closeNow(modal);", "only the matching editor closes on success");
    contains(&success, "if (refreshTarget) DB.loadTableData(targetTable);", "only the original target refreshes");

    let catch_block = between(&save, "} catch (e) {", "} finally {");
    contains(&catch_block, "if (token !== DB.rowEditToken) return;", "late rejection cannot touch a newer editor");
    let stale = between(
        &catch_block,
        "if (code === 'stale_row' || conflictStatus) {",
        "} catch (refreshError) {",
    );
    contains(&stale, "var current = await fetchCurrentRow(targetTable, pkColumn, pkValue);", "conflict refreshes the original row");
    contains(&stale, "if (token !== DB.rowEditToken) return;", "late conflict refresh is ignored");
    contains(&stale, "DB.rowEditSnapshot = Object.assign({}, current);", "snapshot updates to the current reviewed values");
    contains(&stale, "DB.renderRowEditor(index, current, 'edit', columns);", "editor re-renders with concurrent values in Before");
    contains(&stale, "applyPending(modal, pending);", "draft is reapplied after the conflict refresh");
    contains(&stale, "'db-stale-row'", "stale conflict banner explains draft retention");
    excludes(&stale, "closeNow(modal)", "stale conflict never closes the editor");
    excludes(&stale, "DB.rowEditSnapshot = null", "stale conflict never discards the draft snapshot");

    contains(&save, "if (token === DB.rowEditToken && DB.rowEditSnapshot) setSaving(modal, false);", "late response cannot unlock a newer editor");
    contains(&save, "if (!modal || DB.rowEditSaving) return;", "saving editor cannot be dismissed mid-request");

    let offline = read("botui/ui/suite/tests/issue_4420_database_row_editor_offline.js");
    contains(&offline, "second-draft", "offline two-editor draft regression");
    contains(&offline, "concurrent-note", "offline unrelated-field retention regression");
    contains(&offline, "table_a", "offline mid-save table switch regression");
    contains(&offline, "b-draft", "offline next-draft preservation regression");
}

#[test]
fn row_editor_messages_are_localized_in_all_catalogs() {
    for locale in LOCALES {
        let catalog = read(&format!("botlib/locales/{locale}/suite-database.ftl"));
        for key in [
            "db-composite-key-unsupported = ",
            "db-stale-row = ",
            "db-save-failed = ",
            "db-row-missing = ",
        ] {
            contains(&catalog, key, &format!("{locale} catalog key"));
        }
    }
}
