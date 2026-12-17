#!/usr/bin/env node
"use strict";

/*
 * #4420 — Database row editor conflict and multi-row protection.
 *
 * Loads the shipped database editor modules in a Node vm with a tiny DOM and
 * a recording transport. No server, browser, database or cargo.
 *
 * Run: node botui/ui/suite/tests/issue_4420_database_row_editor_offline.js
 */

const assert = require("assert");
const {
  boot,
  configure,
  fieldInput,
  settle,
} = require("./support/issue_4420_database_harness");

async function main() {
  // Composite key: open refuses, save refuses before any write, both rows intact.
  let ctx = boot();
  let columns = [
    { name: "tenant_id", data_type: "integer", nullable: false, is_pk: true },
    { name: "item_id", data_type: "integer", nullable: false, is_pk: true },
    { name: "label", data_type: "text", nullable: true, is_pk: false },
  ];
  configure(ctx, "items", columns, [
    { tenant_id: 1, item_id: 1, label: "first" },
    { tenant_id: 1, item_id: 2, label: "second" },
  ]);
  ctx.DBApp.openRowEditor(0);
  assert.strictEqual(ctx.modal.style.display, "flex");
  assert.strictEqual(ctx.stale.hidden, false);
  assert.ok(/composite primary key/i.test(ctx.stale.textContent), "composite limitation explained");
  assert.ok(/db-error/.test(ctx.body.innerHTML), "body explains the composite-key limitation");
  assert.strictEqual(ctx.DB.rowEditSnapshot, null, "composite row has no editable snapshot");
  assert.strictEqual(ctx.saveButton.disabled, true, "save disabled for composite key");
  ctx.DB.rowEditSnapshot = { tenant_id: 1, item_id: 1, label: "first" };
  ctx.DB.rowEditSaving = false;
  ctx.saveButton.disabled = false;
  await ctx.DBApp.saveRowEdit();
  assert.strictEqual(ctx.fetchCalls.length, 0, "composite save refused before any request");
  assert.strictEqual(ctx.DB.rows.length, 2);
  assert.strictEqual(ctx.DB.rows[0].label, "first");
  assert.strictEqual(ctx.DB.rows[1].label, "second");

  // Two editors change the same field: second gets stale conflict, draft kept,
  // refreshed snapshot keeps the concurrent unrelated field.
  ctx = boot();
  columns = [
    { name: "id", data_type: "integer", nullable: false, is_pk: true },
    { name: "name", data_type: "text", nullable: true, is_pk: false },
    { name: "note", data_type: "text", nullable: true, is_pk: false },
  ];
  configure(ctx, "people", columns, [{ id: 1, name: "alpha", note: "old-note" }]);
  ctx.DBApp.openRowEditor(0);
  fieldInput(ctx, "name").value = "second-draft";
  const pendingSave = ctx.DBApp.saveRowEdit();
  let put = ctx.fetchCalls[0];
  assert.strictEqual(put.method, "PUT");
  assert.strictEqual(put.url, "/api/database/table/people/row");
  assert.strictEqual(put.body.pk_value, "1");
  assert.deepStrictEqual(put.body.data, { name: "second-draft" });
  assert.deepStrictEqual(put.body.expected, { name: "alpha" });
  const staleError = new Error("stale");
  staleError.status = 409;
  staleError.code = "stale_row";
  put.reject(staleError);
  await settle();
  const refreshCall = ctx.fetchCalls[1];
  assert.ok(refreshCall && refreshCall.url.indexOf("/table/people/data") !== -1, "conflict refreshes current row");
  refreshCall.resolve({
    columns: ["id", "name", "note"],
    rows: [{ id: 1, name: "first-editor", note: "concurrent-note" }],
    total_rows: 1,
    pk_column: "id",
  });
  await pendingSave;
  await settle();
  assert.strictEqual(ctx.modal.style.display, "flex", "editor stays open on conflict");
  assert.strictEqual(ctx.stale.hidden, false);
  assert.ok(/changed since you opened it/i.test(ctx.stale.textContent), "stale conflict explained");
  assert.strictEqual(fieldInput(ctx, "name").value, "second-draft", "draft preserved for review");
  assert.strictEqual(fieldInput(ctx, "note").value, "concurrent-note", "unrelated field refreshed");
  assert.strictEqual(ctx.DB.rowEditSnapshot.name, "first-editor", "snapshot updated to current value");
  assert.strictEqual(ctx.DB.rowEditSnapshot.note, "concurrent-note", "snapshot retains concurrent unrelated change");
  assert.strictEqual(ctx.DB.rowEditSaving, false, "editor is usable again after conflict");
  fieldInput(ctx, "name").value = "reviewed-draft";
  const retry = ctx.DBApp.saveRowEdit();
  put = ctx.fetchCalls[2];
  assert.deepStrictEqual(put.body.data, { name: "reviewed-draft" });
  assert.deepStrictEqual(put.body.expected, { name: "first-editor" }, "retry checks the reviewed current value");
  put.resolve({ success: true });
  await retry;
  await settle();
  assert.strictEqual(ctx.modal.style.display, "none", "successful review closes the editor");
  assert.ok(ctx.fetchCalls[3].url.indexOf("/table/people/data") !== -1, "success refreshes the saved table");

  // Plain single-key edit updates one row and survives the reload fetch.
  ctx = boot();
  columns = [
    { name: "id", data_type: "integer", nullable: false, is_pk: true },
    { name: "status", data_type: "text", nullable: true, is_pk: false },
    { name: "amount", data_type: "integer", nullable: true, is_pk: false },
  ];
  configure(ctx, "orders", columns, [
    { id: 7, status: "open", amount: 10 },
    { id: 8, status: "open", amount: 5 },
  ]);
  ctx.DBApp.openRowEditor(0);
  fieldInput(ctx, "status").value = "closed";
  const singleSave = ctx.DBApp.saveRowEdit();
  put = ctx.fetchCalls[0];
  assert.strictEqual(put.url, "/api/database/table/orders/row");
  assert.deepStrictEqual(put.body, {
    pk_value: "7",
    data: { status: "closed" },
    expected: { status: "open" },
  });
  put.resolve({ success: true });
  await singleSave;
  await settle();
  const reload = ctx.fetchCalls[1];
  assert.strictEqual(reload.method, "GET");
  assert.ok(reload.url.indexOf("/table/orders/data") !== -1, "success reloads the edited table");
  reload.resolve({
    columns: ["id", "status", "amount"],
    rows: [
      { id: 7, status: "closed", amount: 10 },
      { id: 8, status: "open", amount: 5 },
    ],
    total_rows: 2,
    pk_column: "id",
  });
  await settle();
  assert.strictEqual(ctx.DB.rows[0].status, "closed", "edit persists on reload");
  assert.strictEqual(ctx.DB.rows[0].amount, 10, "unrelated column preserved");
  assert.strictEqual(ctx.DB.rows[1].status, "open", "other row untouched");
  assert.strictEqual(ctx.modal.style.display, "none");

  // Switching tables mid-save: write target captured, late success cannot close
  // or overwrite the next editor/draft, and late stale conflict cannot fetch.
  ctx = boot();
  const columnsA = [
    { name: "id", data_type: "integer", nullable: false, is_pk: true },
    { name: "name", data_type: "text", nullable: true, is_pk: false },
  ];
  const columnsB = [
    { name: "id", data_type: "integer", nullable: false, is_pk: true },
    { name: "title", data_type: "text", nullable: true, is_pk: false },
  ];
  configure(ctx, "table_a", columnsA, [{ id: 1, name: "a-old" }]);
  ctx.DBApp.openRowEditor(0);
  fieldInput(ctx, "name").value = "a-draft";
  const oldSave = ctx.DBApp.saveRowEdit();
  put = ctx.fetchCalls[0];
  assert.strictEqual(put.url, "/api/database/table/table_a/row", "write targets captured table");
  assert.deepStrictEqual(put.body, {
    pk_value: "1",
    data: { name: "a-draft" },
    expected: { name: "a-old" },
  });
  configure(ctx, "table_b", columnsB, [{ id: 2, title: "b-old" }]);
  ctx.DBApp.openRowEditor(0);
  const tokenB = ctx.DB.rowEditToken;
  fieldInput(ctx, "title").value = "b-draft";
  put.resolve({ success: true });
  await oldSave;
  await settle();
  assert.strictEqual(ctx.modal.style.display, "flex", "late response does not close next editor");
  assert.strictEqual(ctx.DB.rowEditSnapshot.title, "b-old", "next editor snapshot survives");
  assert.strictEqual(ctx.DB.rowEditTable, "table_b", "next editor keeps its table");
  assert.strictEqual(ctx.DB.rowEditToken, tokenB, "next editor token unchanged");
  assert.strictEqual(fieldInput(ctx, "title").value, "b-draft", "next draft preserved");
  assert.strictEqual(ctx.fetchCalls.length, 1, "late response does not refresh the new table");

  ctx = boot();
  configure(ctx, "table_a", columnsA, [{ id: 1, name: "a-old" }]);
  ctx.DBApp.openRowEditor(0);
  fieldInput(ctx, "name").value = "a-draft";
  const lateStale = ctx.DBApp.saveRowEdit();
  put = ctx.fetchCalls[0];
  const conflict = new Error("stale");
  conflict.status = 409;
  conflict.code = "stale_row";
  configure(ctx, "table_b", columnsB, [{ id: 2, title: "b-old" }]);
  ctx.DBApp.openRowEditor(0);
  fieldInput(ctx, "title").value = "b-draft";
  put.reject(conflict);
  await lateStale;
  await settle();
  assert.strictEqual(ctx.fetchCalls.length, 1, "late conflict never fetches the old table");
  assert.strictEqual(ctx.modal.style.display, "flex", "late conflict does not close the new editor");
  assert.strictEqual(ctx.DB.rowEditTable, "table_b", "late conflict does not redirect the editor");
  assert.strictEqual(fieldInput(ctx, "title").value, "b-draft", "late conflict does not hide the next draft");

  console.log("issue_4420_database_row_editor_offline: all checks passed");
}

main().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
