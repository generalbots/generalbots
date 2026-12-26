"use strict";
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const root = path.join(__dirname, "../ui/suite/store");
const title = "Fixture $& <App>";
const command = "Synthetic $& <action>";
const data = { id: "fixture", title, category: "office", description: "Test app", keywords: "sample", enabled: true, compiled: true, available: true, openable: true, url: "/suite/test.html", requires: "Fixture component", commands: [{ name: "fixture.run", label: command, summary: "Test action" }] };
function node() { return { innerHTML: "", textContent: "", dataset: {}, hidden: false, classList: { add() {}, remove() {} }, addEventListener(name, fn) { this[name] = fn; }, setAttribute() {}, removeAttribute() {}, focus() {}, querySelectorAll() { return []; } }; }
async function run(translator) {
  const elements = Object.fromEntries(["storeGrid", "storeSearch", "storeDetail", "storeDetailTitle", "storeDetailStatus", "storeDetailPreview", "storeDetailRun", "storeDetailAsk", "storeDetailClose"].map(id => [id, node()]));
  const detail = node(); detail.dataset.detail = "fixture";
  elements.storeGrid.querySelectorAll = selector => selector === ".store-detail-btn" ? [detail] : [];
  const requests = [], opened = [];
  const sandbox = { console, window: { gbT: translator, localStorage: { getItem: () => "[]" }, GBOpen: { external: url => { opened.push(url); return null; } } }, document: { readyState: "complete", getElementById: id => elements[id] || null, addEventListener() {} }, fetch(url, opts) { assert.equal(opts, undefined); requests.push(url); assert.ok(["/api/apps/catalog", "/api/apps/install/stats"].includes(url)); return Promise.resolve({ ok: true, json: () => Promise.resolve(url.endsWith("stats") ? { installs: { fixture: 2 } } : { apps: [data] }) }); } };
  vm.createContext(sandbox);
  const scripts = fs.readFileSync(path.join(root, "store.html"), "utf8");
  for (const match of scripts.matchAll(/src="\/suite\/store\/([^"?]+)\?[^" ]+"/g)) {
    if (["tour.js", "store-nav.js"].includes(match[1])) continue;
    vm.runInContext(fs.readFileSync(path.join(root, match[1]), "utf8"), sandbox);
  }
  await new Promise(resolve => setImmediate(resolve));
  const initial = elements.storeGrid.innerHTML;
  elements.storeSearch.value = "synthetic"; elements.storeSearch.input();
  const match = elements.storeGrid.innerHTML;
  detail.click({ stopPropagation() {} });
  const renderedDetail = elements.storeDetail.innerHTML;
  elements.storeDetailPreview.click();
  assert.deepEqual(requests, ["/api/apps/catalog", "/api/apps/install/stats"]);
  assert.deepEqual(opened, ["/suite/test.html"]);
  return { initial, match, renderedDetail, status: elements.storeDetailStatus.textContent };
}
(async () => {
  const noTranslator = await run(undefined);
  assert.match(noTranslator.initial, />2 installs</);
  assert.match(noTranslator.match, /Matched action: Synthetic \$&amp; &lt;action&gt;/);
  assert.match(noTranslator.renderedDetail, /Requires: Fixture component/);
  assert.match(noTranslator.status, /Opening a preview of Fixture \$& <App>/);
  for (const unavailable of [() => null, key => key, (key, fallback) => fallback]) {
    const result = await run(unavailable);
    assert.match(result.initial, />2 installs</);
    assert.match(result.match, /Matched action: Synthetic \$&amp; &lt;action&gt;/);
    assert.match(result.renderedDetail, /Requires: Fixture component/);
    assert.equal(result.status, noTranslator.status);
  }
  const translated = await run((key, fallback, params = {}) => ({ "store-installs": `${params.count} installations`, "store-match-action": `Action : ${params.label}`, "store-preview-opening": `Apercu ${params.name}` })[key] || fallback);
  assert.match(translated.initial, />2 installations</);
  assert.match(translated.match, /Action : Synthetic \$&amp; &lt;action&gt;/);
  assert.equal(translated.status, `Apercu ${title}`);
  console.log("PASS Store fallback counts, matched labels, requirements and preview status; absent/null/key/fallback translator and translated text; no writes or real navigation");
})().catch(error => { console.error(error); process.exitCode = 1; });