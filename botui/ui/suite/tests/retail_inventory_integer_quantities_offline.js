"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const root = path.resolve(__dirname, "../../../../");
const fields = new Map();
const feedback = [];
const requests = [];
const window = {};
const context = vm.createContext({
  window,
  document: {
    getElementById(id) { return fields.get(id) || null; },
    querySelector() { return null; },
  },
  console,
});
vm.runInContext(
  fs.readFileSync(path.join(root, "botui/ui/suite/retail/retail-inventory.js"), "utf8"),
  context,
  { filename: "retail-inventory.js" },
);
window._retail = {
  state: {},
  escapeHtml: String,
  label: (_key, fallback) => fallback,
  showFeedback: (message) => feedback.push(message),
  scopeQuery: () => "",
  apiCall: async () => ({ ok: true, data: [] }),
  apiPost: async (url, payload) => {
    requests.push({ url, payload });
    return { ok: true };
  },
  closeModal() {},
  loadStock() {},
};

function field(id, value) { fields.set(id, { value }); }
function setMovement(delta) {
  field("movementBranch", "branch-a");
  field("movementSku", "SKU-1");
  field("movementDelta", delta);
  field("movementProduct", "Widget");
  field("movementKind", "adjustment");
  field("movementReason", "count");
  field("movementReference", "");
}
function setReorder(quantity) {
  field("reorderBranch", "branch-a");
  field("reorderSku", "SKU-1");
  field("reorderQuantity", quantity);
  field("reorderSupplier", "");
  field("reorderProduct", "Widget");
  field("reorderStatus", "planned");
}

(async () => {
  setMovement("2.5");
  await window.GBRetailInventory.submitMovement({ preventDefault() {} });
  assert.equal(requests.length, 0, "fractional stock movement is rejected without truncation");
  assert.equal(feedback.length, 1);

  setMovement("-3");
  await window.GBRetailInventory.submitMovement({ preventDefault() {} });
  assert.equal(requests.length, 1);
  assert.equal(requests[0].payload.delta, -3, "valid signed movement is preserved");

  setReorder("1.5");
  await window.GBRetailInventory.submitReorder({ preventDefault() {} });
  assert.equal(requests.length, 1, "fractional reorder quantity is rejected without truncation");

  setReorder("4");
  await window.GBRetailInventory.submitReorder({ preventDefault() {} });
  assert.equal(requests.length, 2);
  assert.equal(requests[1].payload.quantity, 4, "valid integer reorder quantity is preserved");
  console.log("Retail inventory integer quantity offline checks passed");
})().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
