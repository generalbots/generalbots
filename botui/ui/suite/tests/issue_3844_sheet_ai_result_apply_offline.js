#!/usr/bin/env node
"use strict";

/*
 * #3844 — the Sheets AI answer carries a typed proposal (`action` + `data`) but
 * the result surface only printed the prose and the generic afterRequest
 * listener reloaded the workbook. This offline regression runs the shipped
 * `sheet/sheet-inline/01_sidebar_a.js` in a tiny DOM/VM and proves:
 *   1. receiving a proposal writes nothing and reloads nothing;
 *   2. the preview shows the bound cell's current value and the proposed value;
 *   3. Apply routes one typed write per cell through SheetAPI.updateCell and
 *      records the change in the existing undo stack;
 *   4. Undo restores the original value;
 *   5. text-only answers, malformed envelopes and unsupported actions render no
 *      apply control and never write;
 *   6. a range proposal previews/applies every cell;
 *   7. a source edit before approval requires a refresh, then applies;
 *   8. a failed save keeps the original value and offers Apply again;
 *   9. a second Apply after success does not write twice;
 *  10. a queued (offline) save is not reported as applied and keeps the
 *      proposal pending (the retry queue owns the local value);
 *  11. an unrecognised reply is not an acknowledgement either: the value is
 *      restored and the proposal stays pending;
 *  12. a server-side stale refusal keeps the proposal and asks for a refresh.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3844_sheet_ai_result_apply_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
const MODULE = "botui/ui/suite/sheet/sheet-inline/01_sidebar_a.js";

let passed = 0;
let failed = 0;

function check(condition, message, detail) {
  if (condition) {
    passed += 1;
    console.log("PASS " + message);
    return;
  }
  failed += 1;
  console.error("FAIL " + message + (detail ? " — " + detail : ""));
}

function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

function settle(rounds) {
  let promise = Promise.resolve();
  for (let i = 0; i < (rounds || 20); i += 1) promise = promise.then(() => {});
  return promise;
}

function makeEnvironment(options) {
  options = options || {};
  const document = createDocument();
  const body = document.createElement("div");
  body.id = "window-body-sheet-1";
  body.dataset.windowId = "sheet-1";
  document.body.appendChild(body);

  const panel = document.createElement("div");
  panel.id = "ai-panel";
  body.appendChild(panel);
  const response = document.createElement("div");
  response.id = "ai-response";
  panel.appendChild(response);

  const grid = {
    cells: new Map(),
    selectedRow: 0,
    selectedCol: 0,
    bodyInner: null,
    lastRenderedRange: null,
    requestRange() { this.rangeRequests = (this.rangeRequests || 0) + 1; },
  };
  const book = {
    id: "s1",
    name: "Budget",
    worksheets: [
      {
        name: "Sheet1",
        data: {
          "0,0": { value: "1" },
          "0,1": { value: "2" },
          "1,0": { value: "3" },
          "1,1": { value: "4" },
        },
      },
    ],
  };
  Object.entries(book.worksheets[0].data).forEach(([key, value]) => grid.cells.set(key, value));
  const instance = {
    windowId: "sheet-1",
    body: body,
    sheetId: "s1",
    loadedSheet: book,
    worksheetIndex: 0,
    grid,
  };

  const writes = [];
  const reloads = [];
  const undoEntries = [];
  let pendingUndo = null;
  const sandbox = {
    console,
    JSON,
    Date,
    Math,
    Object,
    Array,
    String,
    Number,
    Boolean,
    Error,
    RegExp,
    Promise,
    Map,
    Set,
    parseInt,
    parseFloat,
    isFinite,
    setTimeout,
    clearTimeout,
    document,
    gbT: (key, fallback) => fallback,
    SheetDefaults: {
      getActiveSheetInstance: () => instance,
      getSheetInstance: () => instance,
      markSheetRecalc: undefined,
      currentSheetId: () => "s1",
    },
    SheetAPI: {
      updateCell(ref, value) {
        writes.push({ ref, value });
        if (options.failWrite) return Promise.resolve({ ok: false, error: "offline" });
        if (options.queuedWrite) return Promise.resolve({ ok: false, queued: true });
        if (options.staleWrite) return Promise.resolve({ ok: false, stale: true, code: "sheet_write_stale" });
        if (options.unacknowledged) return Promise.resolve(null);
        return Promise.resolve({ success: true, ref, value });
      },
    },
    SheetUndo: {
      beforeBulk(label, keys) {
        pendingUndo = { label, keys, before: snapshot(grid, keys) };
      },
      recordBulk() {
        if (pendingUndo) undoEntries.push(pendingUndo);
        pendingUndo = null;
      },
      cancelBulk() { pendingUndo = null; },
      suspend() { sandbox.__gbSuspendUndo = true; },
      resume() { sandbox.__gbSuspendUndo = false; },
      updateButtons() { sandbox.__undoButtons = (sandbox.__undoButtons || 0) + 1; },
      undo() {
        const entry = undoEntries.pop();
        if (!entry) return false;
        Object.entries(entry.before).forEach(([key, cell]) => {
          grid.cells.set(key, cell);
        });
        return true;
      },
    },
    loadSheet(id) {
      reloads.push(String(id));
      return Promise.resolve();
    },
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(read(MODULE), sandbox, { filename: "01_sidebar_a.js" });

  function deliver(payload) {
    document.dispatchEvent({
      type: "htmx:afterRequest",
      detail: {
        elt: document.body,
        successful: true,
        pathInfo: { requestPath: "/api/sheet/ai" },
        xhr: { responseText: typeof payload === "string" ? payload : JSON.stringify(payload) },
      },
    });
  }

  return { document, sandbox, grid, instance, response, panel, writes, reloads, undoEntries, deliver };
}

function snapshot(grid, keys) {
  const out = {};
  keys.forEach((key) => {
    const cell = grid.cells.get(key);
    out[key] = cell ? { value: cell.value, formula: cell.formula } : null;
  });
  return out;
}

function proposal(env) {
  return env.response.querySelector("[data-sheet-ai-proposal]");
}

function button(env, marker) {
  return env.response.querySelector("[data-sheet-ai-" + marker + "]");
}

function status(env) {
  const box = proposal(env);
  return box ? box.querySelector("[data-sheet-ai-status]") : null;
}

async function main() {
  /* 1-4. One proposed cell edit: preview, approve, undo. */
  {
    const env = makeEnvironment();
    env.deliver({ response: "Review", action: "sheet.cell.set", data: { cell: "A1", value: 42 } });

    const box = proposal(env);
    check(!!box, "a typed proposal renders a preview");
    check(env.writes.length === 0, "receiving the answer writes nothing");
    check(env.reloads.length === 0, "receiving the answer never reloads the workbook");
    const diff = box && box.querySelector("[data-sheet-ai-diff]");
    check(diff && diff.textContent.indexOf("A1") !== -1, "preview names the bound cell", diff && diff.textContent);
    check(diff && diff.textContent.indexOf("1") !== -1 && diff.textContent.indexOf("42") !== -1,
      "preview shows the current and proposed values", diff && diff.textContent);
    check(!!button(env, "apply") && !!button(env, "discard") && !!button(env, "undo"),
      "preview offers Apply, Discard and Undo");
    check(button(env, "undo") && button(env, "undo").disabled === true,
      "Undo is disabled until the change is applied");

    button(env, "apply").click();
    await settle();

    check(env.writes.length === 1 && env.writes[0].ref === "A1" && String(env.writes[0].value) === "42",
      "Apply writes the proposed value through SheetAPI.updateCell", JSON.stringify(env.writes));
    check(env.grid.cells.get("0,0").value === "42", "Apply updates the bound cell locally");
    check(env.undoEntries.length === 1, "Apply records one undo entry");
    check(status(env) && status(env).textContent === "Change applied.", "Apply announces completion", status(env) && status(env).textContent);

    button(env, "undo").click();
    await settle(2);
    check(env.grid.cells.get("0,0").value === "1", "Undo restores the original cell value");
    check(status(env) && status(env).textContent === "Change undone.", "Undo announces the restore");

    button(env, "apply").click();
    await settle(2);
    check(env.writes.length === 1, "a second Apply after success does not write twice", String(env.writes.length));
  }

  /* 5. Text-only answer: prose, no proposal, no write, no reload. */
  {
    const env = makeEnvironment();
    env.deliver({ response: "A1 already holds the total." });
    check(env.response.textContent.indexOf("A1 already holds the total.") !== -1, "text-only answer keeps its prose");
    check(!proposal(env), "text-only answer renders no proposal");
    check(env.writes.length === 0 && env.reloads.length === 0, "text-only answer writes and reloads nothing");
  }

  /* 5b. Malformed envelope. */
  {
    const env = makeEnvironment();
    env.deliver("not json");
    check(env.response.textContent === "not json", "malformed envelope keeps the raw answer");
    check(!proposal(env) && env.writes.length === 0, "malformed envelope never writes or offers Apply");
  }

  /* 5c. Unsupported action. */
  {
    const env = makeEnvironment();
    env.deliver({ response: "Delete it", action: "sheet.delete", data: { file_id: "s1" } });
    const note = env.response.querySelector("[data-sheet-ai-proposal-note]");
    check(!!note && note.getAttribute("data-sheet-ai-proposal-note") === "unsupported",
      "unsupported action is explained, not executed");
    check(!button(env, "apply") && env.writes.length === 0, "unsupported action offers no Apply and writes nothing");
  }

  /* 6. Range proposal applies every cell. */
  {
    const env = makeEnvironment();
    env.deliver({ response: "Fill", action: "sheet.range.set", data: { range: "A1:B2", values: [[10, 20], [30, 40]] } });
    const diff = env.response.querySelector("[data-sheet-ai-diff]");
    check(diff && diff.textContent.indexOf("A1") !== -1 && diff.textContent.indexOf("B2") !== -1,
      "range preview lists every bound cell", diff && diff.textContent);
    button(env, "apply").click();
    await settle(25);
    check(env.writes.length === 4, "range Apply writes each cell once", JSON.stringify(env.writes));
    check(env.grid.cells.get("1,1").value === "40", "range Apply updates the last cell locally");
  }

  /* 7. Source changed before approval: require a refresh, then apply. */
  {
    const env = makeEnvironment();
    env.deliver({ response: "Review", action: "sheet.cell.set", data: { cell: "A1", value: 42 } });
    env.grid.cells.set("0,0", { value: "9" });
    button(env, "apply").click();
    await settle(2);
    check(env.writes.length === 0, "a changed source cell is not overwritten");
    check(status(env) && status(env).textContent.indexOf("Refresh") !== -1,
      "a changed source cell asks for a refresh", status(env) && status(env).textContent);
    check(button(env, "refresh") && button(env, "apply").disabled === true,
      "stale preview disables Apply and offers Refresh");
    button(env, "refresh").click();
    await settle(2);
    const diff = env.response.querySelector("[data-sheet-ai-diff]");
    check(diff && diff.textContent.indexOf("9") !== -1, "refresh re-reads the current value", diff && diff.textContent);
    button(env, "apply").click();
    await settle(25);
    check(env.writes.length === 1 && String(env.writes[0].value) === "42",
      "refreshed preview applies the proposal", JSON.stringify(env.writes));
  }

  /* 8. Failed save keeps the original value and offers Apply again. */
  {
    const env = makeEnvironment({ failWrite: true });
    env.deliver({ response: "Review", action: "sheet.cell.set", data: { cell: "A1", value: 42 } });
    button(env, "apply").click();
    await settle(25);
    check(env.writes.length === 1 && env.writes[0].ref === "A1", "a failed save writes the cell once",
      JSON.stringify(env.writes));
    check(env.grid.cells.get("0,0").value === "1", "a failed save restores the original value");
    check(button(env, "apply").disabled === false, "a failed save offers Apply again");
    check(status(env) && status(env).textContent.indexOf("not saved") !== -1,
      "a failed save is reported honestly", status(env) && status(env).textContent);
  }

  /* 9. Queued (offline) save: not applied, proposal kept, one write sent. */
  {
    const env = makeEnvironment({ queuedWrite: true });
    env.deliver({ response: "Review", action: "sheet.cell.set", data: { cell: "A1", value: 42 } });
    button(env, "apply").click();
    await settle(25);
    check(env.writes.length === 1 && env.writes[0].ref === "A1", "a queued save still sends one write",
      JSON.stringify(env.writes));
    check(env.grid.cells.get("0,0").value === "42", "a queued save keeps the edit for the retry queue");
    check(env.undoEntries.length === 0, "a queued save records no undo entry");
    check(status(env) && status(env).textContent.indexOf("not saved") !== -1,
      "a queued save is not reported as applied", status(env) && status(env).textContent);
    check(!!proposal(env) && button(env, "apply").disabled === false,
      "a queued save keeps the proposal pending");
    check(button(env, "undo").disabled === true, "a queued save leaves Undo disabled");
    check(env.reloads.length === 0, "a queued save does not reload the workbook");
  }

  /* 10. Unrecognised reply is not an acknowledgement. */
  {
    const env = makeEnvironment({ unacknowledged: true });
    env.deliver({ response: "Review", action: "sheet.cell.set", data: { cell: "A1", value: 42 } });
    button(env, "apply").click();
    await settle(25);
    check(env.grid.cells.get("0,0").value === "1", "an unacknowledged save restores the original value");
    check(status(env) && status(env).textContent.indexOf("not saved") !== -1,
      "an unacknowledged save is not reported as applied", status(env) && status(env).textContent);
    check(!!proposal(env) && button(env, "apply").disabled === false,
      "an unacknowledged save keeps the proposal pending");
    check(env.reloads.length === 0, "an unacknowledged save does not reload the workbook");
  }

  /* 11. The workbook refuses a stale write: ask for a refresh, never retry blind. */
  {
    const env = makeEnvironment({ staleWrite: true });
    env.deliver({ response: "Review", action: "sheet.cell.set", data: { cell: "A1", value: 42 } });
    button(env, "apply").click();
    await settle(25);
    check(env.grid.cells.get("0,0").value === "1", "a stale save restores the original value");
    check(status(env) && status(env).textContent.indexOf("Refresh") !== -1,
      "a stale save asks for a refresh", status(env) && status(env).textContent);
    check(!!proposal(env) && button(env, "apply").disabled === true && !!button(env, "refresh"),
      "a stale save disables Apply and keeps the proposal");
    check(env.writes.length === 1, "a stale save writes the cell once", JSON.stringify(env.writes));
  }

  console.log("");
  console.log(passed + " passed, " + failed + " failed");
  process.exitCode = failed ? 1 : 0;
}

main().catch((error) => {
  console.error("FAIL test crashed — " + (error && error.stack ? error.stack : error));
  process.exitCode = 1;
});
