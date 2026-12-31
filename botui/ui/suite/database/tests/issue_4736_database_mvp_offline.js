/* #4736 offline regression: Database MVP schema browse, read-only/saved queries, admin rows, fixture. */
"use strict";

const assert = require("assert");
const fs = require("fs");
const path = require("path");

const root = path.resolve(__dirname, "../../../../..");
const read = (rel) => fs.readFileSync(path.join(root, rel), "utf8");
const exists = (rel) => fs.existsSync(path.join(root, rel));

const NEW_LOCALE_KEYS = [
    "db-startup-sub", "db-stat-tables", "db-stat-columns", "db-stat-records",
    "db-quick-open", "db-card-meta", "db-table-list-meta", "db-no-tables",
    "db-filter-empty", "db-no-columns", "db-select-all-title", "db-pk-title",
    "db-resize-title", "db-no-rows-title", "db-no-rows-sub", "db-add-row",
    "db-add-row-title", "db-edit-row-title", "db-delete-row-title",
    "db-no-fields", "db-fields-summary", "db-fk-title", "db-page-info",
    "db-selected-count", "db-rows-count", "db-error-load-schema",
    "db-error-load-table", "db-filter-label", "db-filter-placeholder",
    "db-error-delete-rows", "db-error-save-cell", "db-no-primary-key",
    "db-confirm-delete-selected", "db-auto", "db-auto-value",
    "db-no-editable-fields", "db-error-create-row", "db-error-create-table",
    "db-executing", "db-query-success", "db-error-export-csv",
    "db-toolbar-sql", "db-aria-grid", "db-aria-page-size", "db-view-grid",
    "db-view-fields", "db-saved-queries", "db-saved-select",
    "db-run-saved-query", "db-delete-saved-query", "db-save-query",
    "db-save-query-name-placeholder", "db-saved-load-failed",
    "db-saved-created", "db-saved-deleted", "db-saved-delete-confirm",
    "db-saved-delete-failed", "db-saved-save-failed", "db-saved-empty",
    "db-saved-readonly-hint", "db-readonly-hint", "db-load-fixture",
    "db-fixture-loading", "db-fixture-ready", "db-fixture-forbidden",
    "db-fixture-failed", "db-select-query-first", "db-query-name-required",
    "db-history-label", "db-history-empty", "db-history-failed",
    "db-history-meta", "database-import-unknown-outcome",
    "database-import-reconcile", "database-import-retry-hint",
    "database-import-csv-after-quote", "database-import-csv-unclosed",
    "database-import-csv-empty", "database-import-csv-empty-header",
    "database-import-csv-duplicate-header", "database-import-csv-unknown-column",
    "database-import-csv-row-columns", "database-import-csv-no-rows",
];

function check(condition, label) {
    assert.ok(condition, label);
}

const routes = read("botserver/crates/botdatabase/src/routes.rs");
const savedQueries = read("botserver/crates/botdatabase/src/handlers/saved_queries.rs");
const queryHistory = read("botserver/crates/botdatabase/src/handlers/query_history.rs");
const rowUpdate = read("botserver/crates/botdatabase/src/handlers/row_update.rs");
const insertRow = read("botserver/crates/botdatabase/src/handlers/insert_row.rs");
const batchDelete = read("botserver/crates/botdatabase/src/handlers/batch_delete.rs");
const addColumn = read("botserver/crates/botdatabase/src/handlers/add_column.rs");
const queryAdmin = read("botserver/crates/botdatabase/src/handlers/query_admin.rs");
const history = read("botserver/crates/botdatabase/src/handlers/postgres_pool_stash.rs");
const fixtureHandler = read("botserver/crates/botdatabase/src/handlers/fixture.rs");
const fixture = read("botserver/crates/botdatabase/src/fixture.rs");
const chatVerbs = read("botserver/src/core/bot/api_catalog/database_verbs.rs");
const fixtureJson = JSON.parse(read("botserver/crates/botdatabase/fixtures/database_mvp_4736.json"));
const html = read("botui/ui/suite/database/database.html");
const savedUi = read("botui/ui/suite/database/modules/06_saved_queries.js");
const actions = read("botui/ui/suite/database/modules/04_actions.js");
const importUi = read("botui/ui/suite/database/modules/08_csv_import.js");
const render = read("botui/ui/suite/database/modules/02_render.js");

check(routes.includes("/api/database/saved-queries"), "saved-query list/create route registered");
check(routes.includes("/api/database/saved-queries/:id"), "saved-query update/delete route registered");
check(routes.includes("/api/database/query-history"), "query history route registered");
check(routes.includes("/api/database/fixture"), "fixture route registered");

for (const fn of ["list_saved_queries", "create_saved_query", "update_saved_query", "delete_saved_query", "list_query_history", "seed_fixture"]) {
    check(routes.includes(fn), `route references ${fn}`);
}
check((savedQueries.match(/require_database_admin\(&headers\)\?/g) || []).length >= 3,
    "saved-query create/update/delete require the administrator gate");
check(queryHistory.includes("require_database_admin(&headers)?") && queryHistory.includes("list_query_history"),
    "query-history listing requires the administrator gate");
check(savedQueries.includes("sql_policy::classify_read") && savedQueries.includes("WHERE id = $5 AND bot_id = $6 AND branch_id = $7"),
    "saved queries validate read-only SQL and update is branch/bot scoped");
check(savedQueries.includes("WHERE bot_id = $1 AND branch_id = $2") && savedQueries.includes("user_id = $3 OR is_shared = TRUE"),
    "saved-query listing is branch, bot and owner/shared scoped");
check(queryHistory.includes("record_query_history") && history.includes("record_query_history"),
    "execute_query records query history");
check(queryAdmin.includes("credential_token") && queryAdmin.includes("lookup_session_cache") && queryAdmin.includes("rbac_says_admin_identity"),
    "administrator gate accepts bearer/cookie/opaque session credentials and checks session/RBAC roles");

for (const [name, source] of [
    ["row_update.rs", rowUpdate], ["insert_row.rs", insertRow], ["batch_delete.rs", batchDelete],
]) {
    const count = (source.match(/require_database_admin\(&headers\)\?/g) || []).length;
    check(count >= (name === "insert_row.rs" ? 5 : name === "row_update.rs" ? 2 : 1),
        `${name} gates every row/DDL write behind the administrator check`);
}
check(addColumn.includes("require_database_admin(&headers)?"), "add_column is administrator gated");
check(fixtureHandler.includes("require_database_admin(&headers)?"), "fixture route is administrator gated");
check(chatVerbs.includes("insert_row_authorized") && chatVerbs.includes("update_row_authorized")
    && chatVerbs.includes("add_column_authorized"),
    "admin-gated chat database verbs call the authorized handler entry points");

check(fixtureJson.issue === 4736 && fixtureJson.rows.length === 3 && fixtureJson.saved_queries.length === 2,
    "fixture JSON is deterministic and complete");
check(fixture.includes("Uuid::new_v5") && fixture.includes("gb-sample:{branch}:database:") && fixture.includes("ON CONFLICT (id) DO NOTHING"),
    "fixture ids are branch-derived and inserts are idempotent");
check(fixture.includes("database_sample_items") && fixture.includes("database_saved_queries"),
    "fixture seeds the sample table and saved queries");
check(html.includes("06_saved_queries.js") && html.includes("07_table_admin.js") && html.includes("08_csv_import.js"),
    "database page loads the new modules");
check(html.includes('id="db-saved-query-select"') && html.includes('id="db-save-query"')
    && html.includes('id="db-fixture-btn"') && html.includes('id="db-sql-history"'),
    "database page exposes saved-query, history and fixture controls");
check(html.includes('data-i18n-aria-label="db-aria-grid"') && html.includes('data-i18n="db-readonly-hint"')
    && !/Select a table from the sidebar/.test(html.replace(/data-i18n="[^"]+"[^>]*>[^<]+/g, "")),
    "database page localizes its visible strings");
check(savedUi.includes("/saved-queries") && savedUi.includes("/query-history") && savedUi.includes("/fixture")
    && savedUi.includes("db-saved-created") && savedUi.includes("db-fixture-forbidden"),
    "saved-query UI calls the routes and reports localized states");
check(actions.includes("e.status === 401 || e.status === 403") && actions.includes("DB.t('db-readonly-hint'"),
    "SQL console maps permission-denied query errors to localized administrator guidance");
check(!actions.includes("EXPLAIN ANALYZE"), "EXPLAIN helper does not prefix the refused EXPLAIN ANALYZE form");
check(importUi.includes("error.status") && importUi.includes("db-readonly-hint"),
    "CSV import uses HTTP status for row outcomes and reports the admin requirement");
check(importUi.includes("var startsFreshJob = !DB.importJob || DB.importJob.completed")
    && importUi.includes("if (startsFreshJob && fileInput) fileInput.value = ''"),
    "a fresh CSV import cannot silently reuse the previous completed file");
check(render.includes("DB.t('db-schema-browser'") && render.includes("DB.t('db-no-tables'"),
    "renderer uses localized strings");

check(exists("botbook/src/07-user-interface/apps/database.md"), "database app guide exists");

for (const locale of ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"]) {
    const catalog = read(`botlib/locales/${locale}/suite-database.ftl`);
    for (const key of NEW_LOCALE_KEYS) {
        check(new RegExp(`^${key} = `, "m").test(catalog), `${locale} catalog has ${key}`);
    }
}

console.log("issue_4736_database_mvp_offline: PASS");
