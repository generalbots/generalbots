"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const { matches, summary, verifiedRows } = require("../js/cloud-invoices.js");
const fs = require("node:fs");
const invoicePage = fs.readFileSync(require.resolve("../invoices.html"), "utf8");
const row = { number: "INV-A", status: "open", currency: "USD", total: "0.10", amount_due: "0.10" };
const data = { branch_scoped: true, invoices: [row] };

test("rejects legacy unscoped responses and missing invoice fields", () => {
  assert.equal(verifiedRows(data), true);
  assert.equal(verifiedRows({ invoices: [row] }), false);
  assert.equal(verifiedRows({ ...data, invoices: [{}] }), false);
  assert.equal(verifiedRows({ ...data, invoices: [] }), true);
});

test("invoice table has a localized accessible name and scoped column headers", () => {
  assert.match(invoicePage, /<table[^>]*data-i18n-aria-label="cloud-invoices-title"/);
  const headers = [...invoicePage.matchAll(/<th\b([^>]*)>/g)];
  assert.equal(headers.length, 5);
  assert.ok(headers.every(([, attributes]) => /\bscope="col"/.test(attributes)));
});

test("filter buttons distinguish outstanding, overdue and settled invoices", () => {
  assert.equal(matches(row, "paid"), false);
  assert.equal(matches(row, "all"), true);
  assert.equal(matches({ status: "partially_paid" }, "open"), true);
  assert.equal(matches({ status: "overdue" }, "overdue"), true);
  assert.equal(matches({ status: "paid" }, "open"), false);
});

test("totals use exact decimal amounts and the paid date, with no mixed or partial totals", () => {
  const paid = { ...row, status: "paid", paid_at: "2026-01-12T12:00:00Z", amount_paid: "20.30" };
  const invoices = [row, { ...row, status: "overdue", amount_due: "0.20" },
    paid, { ...paid, paid_at: "2025-12-31T12:00:00Z" }];
  assert.deepEqual(summary({ invoices }, "2026-01"), { due: "USD 0.30", open: "2", paid: "USD 20.30" });
  assert.equal(summary({ invoices, truncated: true }, "2026-01"), null);
  assert.equal(summary({ invoices: [row, { ...row, currency: "EUR" }] }, "2026-01"), null);
  assert.equal(summary({ invoices: [] }, "2026-01"), null);
});

test("late invoice replies cannot restore prior workspace rows or totals", async () => {
  const events = {};
  const requests = [];
  const stats = { style: { removeProperty(key) { delete this[key]; } }, querySelectorAll: () => [] };
  const body = {
    rows: [], replaceChildren() { this.rows = []; },
    insertRow() {
      const cells = [];
      this.rows.push(cells);
      return { insertCell() { const cell = { append() {} }; cells.push(cell); return cell; } };
    }
  };
  const register = (name, fn) => { events[name] = fn; };
  const context = { workspace: "default", provider: "generalbots" };
  const nodes = { "invoices-body": body, "inv-due": {}, "inv-paid": {}, "inv-open": {} };
  const sandbox = {
    window: { addEventListener: register, GBCloudShell: { getContext: () => context } },
    document: {
      addEventListener: register, getElementById: id => nodes[id],
      querySelector: () => stats, querySelectorAll: () => [],
      createElement: () => ({ addEventListener() {} })
    },
    gbT: (_, fallback) => fallback, setTimeout, clearTimeout, AbortController,
    fetch: () => new Promise(resolve => requests.push(resolve))
  };
  require("node:vm").runInNewContext(require("node:fs").readFileSync(
    require.resolve("../js/cloud-invoices.js"), "utf8"), sandbox);
  const initial = events.DOMContentLoaded();
  context.workspace = "another";
  await events["gb:cloud-context-change"]();
  requests[0]({ ok: true, json: async () => data });
  await initial;
  assert.equal(body.rows[0][0].textContent, "Failed to load invoices");
  assert.equal(stats.style.display, "none");
  context.workspace = "default";
  const restored = events["gb:cloud-context-change"]();
  requests[1]({ ok: true, json: async () => data });
  await restored;
  assert.equal(body.rows[0][0].textContent, "INV-A");
  assert.equal(nodes["inv-due"].textContent, "USD 0.10");
});
