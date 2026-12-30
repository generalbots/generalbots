"use strict";
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const element = () => ({ dataset: {}, appendChild() {}, setAttribute() {} });
const button = element();
const document = {
  createElement: element, createTextNode: String,
  getElementById: id => id === "events-replay-btn" ? button : element()
};
const delivery = { list: () => [], lastKey: "" };
const GBEvents = { delivery, contract: { tr: (_, fallback) => fallback } };
vm.runInNewContext(fs.readFileSync(path.join(__dirname, "../events/02_admin.js"), "utf8"),
  { document, window: { GBEvents } });
GBEvents.admin.setState("ready");
assert.equal(button.disabled, true, "no key after reload");
delivery.list = () => [{idempotency_key: "fixture", attempts: 2}];
GBEvents.admin.render();
assert.equal(button.disabled, false);
delivery.list = () => [];
delivery.lastKey = "fixture";
GBEvents.admin.render();
assert.equal(button.disabled, false, "a confirmed key can be checked for duplicate delivery");
for (const state of ["loading", "unavailable", "denied"]) {
  GBEvents.admin.setState(state);
  assert.equal(button.disabled, true, state);
}
const locales = path.resolve(__dirname, "../../../../botlib/locales");
for (const lang of ["de","en","es","fr","it","ja","ko","pt-BR","ru","zh-CN"]) {
  const catalog = fs.readFileSync(path.join(locales,lang,"ui-events.ftl"), "utf8");
  for (const key of ["automation-desc", "export-button"]) {
    assert.match(catalog, new RegExp("^events-" + key + " = .*sheets\\.exported","m"), lang);
  }
  for (const key of ["empty","state-denied","state-unavailable","replay-idempotent"]) {
    assert.match(catalog, new RegExp("^events-" + key + " = .+","m"), lang);
  }
}
console.log("#4742 replay button and 10 event catalogs passed");
