#!/usr/bin/env node
"use strict";
/*
 * #4774 — closing-readiness checks for the Sheet MVP fixture and contracts:
 * fixture document integrity, ten-locale localization coverage, sample-tenant
 * seeding, typed load errors, the app/data-scope readiness entries and the
 * Sheets API documentation.
 * Run: node botui/ui/suite/sheet/tests/issue_4774_sheet_readiness_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

// --- fixture document ---
const fixture = JSON.parse(read("botserver/crates/botsheet/fixtures/q3_sales_4774.json"));
assert.strictEqual(fixture.name, "Q3 Sales");
assert.deepStrictEqual(fixture.worksheets.map((ws) => ws.name), ["Summary", "Details"]);
const [summary, details] = fixture.worksheets;
assert.strictEqual(summary.autofilter, "A1:F5");
assert.strictEqual(summary.tables.length, 1);
assert.strictEqual(Object.keys(summary.filters).length, 1);
assert.strictEqual(Object.keys(summary.validations).length, 3);
assert.strictEqual(summary.charts.length, 1);
assert.strictEqual(summary.charts[0].title, "Q3 Sales by Month");
assert.strictEqual(summary.charts[0].data_range, "C1:C4");
assert.deepStrictEqual(summary.charts[0].labels, ["Jul", "Aug", "Sep"]);
assert.strictEqual(summary.data["4,2"].formula, "=SUM(C2:C4)");
assert.strictEqual(summary.data["4,2"].value, "36000");
assert.strictEqual(summary.data["5,3"].formula, "=AVERAGE(D2:D4)");
assert.strictEqual(details.data["7,4"].formula, "=SUM(E2:E7)");
assert.strictEqual(details.data["8,4"].formula, "=AVERAGE(E2:E7)");
assert.ok(summary.validations["1,5"].allowed_values.includes("Won"));
assert.strictEqual(fixture.created_at, "2026-12-01T09:00:00Z");
assert.strictEqual(fixture.updated_at, "2026-12-01T09:00:00Z");
const fixtureText = read("botserver/crates/botsheet/fixtures/q3_sales_4774.json");
assert.ok(!/https?:\/\//i.test(fixtureText), "fixture has no outbound references");
assert.ok(!/@[a-z0-9.-]+\.[a-z]{2,}/i.test(fixtureText), "fixture has no email PII");

// --- Rust fixture, route, localization, seeding and load errors ---
const fixtureRs = read("botserver/crates/botsheet/src/fixture.rs");
const fixtureTests = read("botserver/crates/botsheet/src/fixture_tests.rs");
const localeRs = read("botserver/crates/botsheet/src/fixture_locale.rs");
const handlerRs = read("botserver/crates/botsheet/src/handlers/fixture.rs");
const routesRs = read("botserver/crates/botsheet/src/routes.rs");
const mainBody = read("botserver/src/main_body.rs");
const handlersMod = read("botserver/crates/botsheet/src/handlers/mod.rs");
const crudRs = read("botserver/crates/botsheet/src/handlers/crud.rs");

assert.ok(fixtureRs.includes("pub const FIXTURE_NAME: &str = \"Q3 Sales\""));
assert.ok(fixtureRs.includes("include_str!(\"../fixtures/q3_sales_4774.json\")"));
assert.ok(fixtureRs.includes("fixture_sheet_id") && fixtureRs.includes("Uuid::new_v5"));
assert.ok(fixtureRs.includes("pub async fn ensure_q3_sales_fixture"));
assert.ok(fixtureRs.includes("drive_error_is_not_found") && fixtureRs.includes("persist_sheet_to_drive"));
assert.ok(fixtureRs.includes("let created = if exists"));
assert.ok(fixtureRs.includes("recalculate_workbook") && fixtureRs.includes("refresh_chart_data"));
assert.ok(fixtureTests.includes("q3_sales_fixture_is_valid_and_deterministic"));
assert.ok(fixtureTests.includes("q3_sales_fixture_localizes_copy_and_keeps_formulas"));
assert.ok(fixtureTests.includes("ensure_fixture_is_idempotent_and_user_scoped"));
for (const locale of ["pt-BR", "es", "fr", "de", "it", "ru", "ja", "ko", "zh-CN"]) {
  assert.ok(localeRs.includes(`"${locale}"`), "fixture locale table includes " + locale);
}
assert.ok(localeRs.includes("pub fn locale_code") && localeRs.includes("pub fn localize"));
assert.ok(localeRs.includes("fixture_locale") || fixtureRs.includes("fixture_locale::localize"));
assert.ok(handlerRs.includes("resolve_user_id") && handlerRs.includes("ACCEPT_LANGUAGE"));
assert.ok(handlerRs.includes("sheet_fixture_failed"));
assert.ok(routesRs.includes("\"/api/sheet/fixture\"") && routesRs.includes("handle_sheet_fixture"));
for (const [name, source] of [
  ["fixture.rs", fixtureRs],
  ["fixture_locale.rs", localeRs],
  ["handlers/fixture.rs", handlerRs]
]) {
  assert.ok(!/\.unwrap\(\)/.test(source), name + " has no unwrap()");
  assert.ok(!/\.expect\(/.test(source), name + " has no expect()");
  assert.ok(!/\bpanic!\(/.test(source), name + " has no panic!()");
}

// --- sample-tenant provisioning wires the Q3 Sales fixture ---
assert.ok(mainBody.includes("#[cfg(feature = \"sheet\")]") &&
  mainBody.includes("ensure_q3_sales_fixture") &&
  mainBody.includes("SAMPLE_USER_ID"),
  "sample-tenant boot seeds the deterministic Sheet workbook");

// --- load errors are typed for the localized 401/403/404 states ---
assert.ok(crudRs.includes("\"code\": \"sheet_not_found\""));
assert.ok(crudRs.includes("\"code\": \"sheet_id_required\""));
assert.ok(handlersMod.includes("\"code\": \"sheet_not_found\""));
assert.ok(handlersMod.includes("\"code\": \"sheet_permission_denied\""));
assert.ok(handlersMod.includes("StatusCode::FORBIDDEN"));
assert.ok(handlersMod.includes("sheet_storage_unavailable"));

// --- app contract and data-scope readiness ---
const appsToml = read("issues/app-contracts/apps.toml");
const sheetContract = appsToml.slice(appsToml.indexOf("[app.sheet]"), appsToml.indexOf("[app.slides]"));
assert.ok(/qa_fixture\s*=\s*"authored"/.test(sheetContract));
assert.ok(/qa_fixture_issue\s*=\s*4774/.test(sheetContract));
assert.ok(/qa_decision\s*=\s*"pending"/.test(sheetContract),
  "sheet resource classification remains pending");

const scopeToml = read("security/assurance/suite-data-scope.toml");
const fixtureBlock = scopeToml.slice(scopeToml.indexOf("[fixture]"));
const authoredLine = fixtureBlock.split(/\r?\n/).find((line) => line.startsWith("authored ="));
const sourceCheckedLine = fixtureBlock.split(/\r?\n/).find((line) => line.startsWith("source_checked ="));
assert.ok(authoredLine && authoredLine.includes("\"sheet\""), "sheet fixture is authored");
assert.ok(sourceCheckedLine && sourceCheckedLine.includes("\"sheet\""), "sheet fixture is source_checked");
const pendingSection = fixtureBlock.slice(0, fixtureBlock.indexOf("authored ="));
const pendingMatch = /pending\s*=\s*\[([\s\S]*?)\]/.exec(pendingSection);
assert.ok(pendingMatch, "fixture.pending list is present");
const pendingApps = (pendingMatch[1].match(/"[^"]+"/g) || []).map((item) => item.slice(1, -1));
assert.ok(!pendingApps.includes("sheet"), "sheet is not left in fixture.pending");
const evidence = fixtureBlock.slice(fixtureBlock.indexOf("[fixture.evidence.sheet]"));
assert.ok(/tracking_issue\s*=\s*4774/.test(evidence));
assert.ok(evidence.includes("botserver/crates/botsheet/src/fixture_tests.rs"));
assert.ok(/browser_evidence\s*=\s*"pending"/.test(evidence),
  "sheet fixture browser evidence is not overclaimed");

const scopeMd = read("security/assurance/suite-data-scope.md");
assert.ok(/\| sheet \| office \| pending \| 0 decided, 1 pending \| authored, awaiting execution \| `botserver\/crates\/botsheet\/src\/fixture_tests\.rs` \| #4774 \|/.test(scopeMd));
assert.ok(!/\| sheet \| office \| pending \| 0 decided, 1 pending \| pending \(not authored\) \|/.test(scopeMd));
const pendingSummary = /The (\d+) other apps remain `pending`/.exec(scopeMd);
assert.ok(pendingSummary, "data-scope doc states how many fixture apps remain pending");
assert.strictEqual(Number(pendingSummary[1]), pendingApps.length,
  "data-scope pending summary matches fixture.pending (" + pendingApps.length + ")");

// --- API documentation ---
const apiDoc = read("botbook/src/08-rest-api-tools/sheets-api.md");
assert.ok(apiDoc.includes("`POST /api/sheet/fixture`"));
assert.ok(apiDoc.includes("FixtureSeedOutcome"));
assert.ok(apiDoc.includes("sheet_fixture_failed"));
assert.ok(apiDoc.includes("Accept-Language"));
assert.ok(apiDoc.includes("sheet_not_found"));

console.log("#4774 sheet readiness checks passed");
