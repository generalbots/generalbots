#!/usr/bin/env node
"use strict";
/*
 * #4117 — offline regression for the read-only disposition preview shown in
 * the rollback review.
 *
 * Loads the shipped migration modules (01_state, 08b2, 08b, 08f2, 08g2) in a
 * Node vm with a tiny DOM. The engine is not involved: the model is a pure
 * projection of the cutover document, so every branch can be driven with a
 * plain fixture. Covers:
 *   - exact reconciliation of 2 destination-only, 3 conflicts, 4 unchanged
 *   - incomplete coverage never rendered as zero risk
 *   - obsolete report + changed revision invalidates the rollback action
 *   - passed recovery deadline, owner and review state for unresolved groups
 *   - preview/refresh/close touch no write endpoint and store no report data
 *   - every new key exists in all 10 locale catalogs (en + pt-BR long labels)
 *
 * Run: node botui/ui/suite/tests/issue_4117_rollback_impact_offline.js
 * Browser UAT (desktop/550 px/390 px, keyboard, screen reader) is a separate
 * lane; this file is offline evidence only.
 */
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const assert = require("assert");

const MODULES = path.resolve(__dirname, "..", "migration", "modules");
const LOCALES = path.resolve(__dirname, "..", "..", "..", "..", "botlib", "locales");
const read = (name) => fs.readFileSync(path.join(MODULES, name), "utf8");
const impactSource = read("08f2_cutover_impact.js");
const actionSource = read("08g2_cutover_actions.js");

/* ── tiny DOM ─────────────────────────────────────────────────────────── */
function element(tag) {
  const node = {
    tagName: String(tag || "div").toUpperCase(),
    className: "", _text: "", children: [], attrs: {},
    appendChild(child) { node.children.push(child); return child; },
    removeChild(child) {
      const at = node.children.indexOf(child);
      if (at >= 0) node.children.splice(at, 1);
      return child;
    },
    get firstChild() { return node.children.length ? node.children[0] : null; },
    setAttribute(name, value) { node.attrs[name] = String(value); },
    getAttribute(name) {
      return Object.prototype.hasOwnProperty.call(node.attrs, name) ? node.attrs[name] : null;
    },
    removeAttribute(name) { delete node.attrs[name]; },
  };
  Object.defineProperty(node, "textContent", {
    get() { return node._text; },
    set(value) { node._text = value == null ? "" : String(value); node.children = []; },
  });
  return node;
}

function makeDocument() {
  const nodes = {};
  return {
    documentElement: { lang: "en" },
    nodes,
    createElement: (tag) => element(tag),
    querySelector(selector) { return nodes[selector] || null; },
    querySelectorAll() { return []; },
    addEventListener() {},
  };
}

function collect(node, out) {
  out = out || [];
  out.push(node);
  (node.children || []).forEach((child) => collect(child, out));
  return out;
}

function byAttr(root, name, value) {
  return collect(root).find((node) => node.attrs &&
    Object.prototype.hasOwnProperty.call(node.attrs, name) &&
    (value === undefined || node.attrs[name] === value)) || null;
}

function allByAttr(root, name, value) {
  return collect(root).filter((node) => node.attrs &&
    Object.prototype.hasOwnProperty.call(node.attrs, name) &&
    (value === undefined || node.attrs[name] === value));
}

/* ── sandbox ──────────────────────────────────────────────────────────── */
const document = makeDocument();
const impactHost = element("div");
const statusHost = element("div");
const reasonInput = element("input");
const confirmInput = element("input");
document.nodes["[data-cutover-rollback-impact]"] = impactHost;
document.nodes["[data-status]"] = statusHost;
document.nodes["[data-cutover-rollback-reason]"] = reasonInput;
document.nodes["[data-cutover-rollback-confirm]"] = confirmInput;

const sandbox = {
  console, Intl, Date, JSON, Promise, URLSearchParams, Number, String,
  Object, Array, Math, Error, RegExp, setTimeout, clearTimeout,
  document, location: { search: "" },
};
sandbox.window = sandbox;
sandbox.globalThis = sandbox;
vm.createContext(sandbox);

["01_state.js", "08b2_cutover_gates.js", "08b_cutover_state.js",
  "08f2_cutover_impact.js", "08g2_cutover_actions.js"].forEach((name) => {
  vm.runInContext(read(name), sandbox, { filename: name });
});

const M = sandbox.GBMigration;
const C = M.cutover;

const OBSERVATION = "00000000-0000-4000-8000-000000000117";
const NOW = Date.now();
const FUTURE = new Date(NOW + 48 * 3600000).toISOString();
const PAST = new Date(NOW - 3600000).toISOString();

function completeImpact(patch) {
  return Object.assign({
    cutover_at: new Date(NOW - 20 * 3600000).toISOString(),
    assessed_at: new Date(NOW - 60000).toISOString(),
    cutover_revision: "rev-1",
    ledger_revision: "ledger-1",
    observation_id: OBSERVATION,
    coverage: "complete",
    surfaces: ["mail", "files"],
    counts: { destination_only: 2, source_only: 0, conflicts: 3, unchanged: 4 },
    review: {
      owner: "ops@example.com",
      state: "open",
      groups: {
        destination_only: { owner: "files-owner@example.com", state: "in_progress" },
        conflicts: { owner: "data-steward@example.com", state: "open" },
      },
    },
  }, patch || {});
}

function setPayload(impact, patch) {
  const payload = Object.assign({
    cutover_revision: "rev-1",
    rollback: { deadline: FUTURE, armed: true, drill: {} },
    rollback_impact: impact,
  }, patch || {});
  C.ingest(payload);
  M.state.jobId = "job-1";
  M.state.cutover.impactJobId = "job-1";
  M.state.cutover.impactStale = false;
}

function render() {
  impactHost.children = [];
  assert.strictEqual(M.cutoverImpact.render(), true, "the report renders");
  return impactHost;
}

function group(root, id) {
  return byAttr(root, "data-impact-group", id);
}

/* ── test runner ──────────────────────────────────────────────────────── */
const results = [];
async function test(name, fn) {
  try {
    await fn();
    results.push(["PASS", name]);
  } catch (error) {
    results.push(["FAIL", name + " — " + (error && error.message)]);
  }
}

(async function main() {
  await test("assess reconciles 2 destination-only, 3 conflicts and 4 unchanged exactly", () => {
    const model = M.cutoverImpact.assess(completeImpact(), { now: NOW });
    assert.strictEqual(model.status, "complete");
    assert.strictEqual(model.total, 9, "nine records in the report");
    const get = (id) => model.groups.find((entry) => entry.id === id);
    assert.strictEqual(get("destination_only").count, 2);
    assert.strictEqual(get("conflicts").count, 3);
    assert.strictEqual(get("unchanged").count, 4);
    assert.strictEqual(get("source_only").count, 0);
    assert.strictEqual(model.obsolete, false);
    assert.strictEqual(model.fresh, true);
  });

  await test("complete report renders routing separately and the exact group counts", () => {
    setPayload(completeImpact());
    const root = render();
    assert.strictEqual(root.getAttribute("data-impact-state"), "complete");
    assert.ok(byAttr(root, "data-impact-readonly"), "read-only statement");
    assert.ok(byAttr(root, "data-impact-no-reversal"), "no automatic reversal statement");
    assert.strictEqual(byAttr(root, "data-impact-partial"), null, "no partial warning");

    const routing = group(root, "routing");
    assert.ok(routing, "routing is its own group");
    assert.strictEqual(routing.getAttribute("data-impact-count"), "2");
    assert.ok(/mail/.test(routing._text) || /mail/.test(collect(routing).map((n) => n._text).join(" ")),
      "routing names the switched surfaces");

    assert.strictEqual(group(root, "destination_only").getAttribute("data-impact-count"), "2");
    assert.strictEqual(group(root, "conflicts").getAttribute("data-impact-count"), "3");
    assert.strictEqual(group(root, "unchanged").getAttribute("data-impact-count"), "4");
    assert.strictEqual(group(root, "source_only").getAttribute("data-impact-count"), "0");
    assert.strictEqual(group(root, "unknown"), null, "complete coverage has no unknown group");
  });

  await test("unresolved groups show an owner and a review state", () => {
    setPayload(completeImpact());
    const root = render();
    const destOwner = byAttr(group(root, "destination_only"), "data-impact-owner");
    assert.strictEqual(destOwner.getAttribute("data-impact-owner"), "files-owner@example.com");
    assert.strictEqual(destOwner.getAttribute("data-impact-review"), "in_progress");
    assert.ok(/files-owner@example\.com/.test(destOwner.textContent.replace(/\s+/g, " ")));
    assert.ok(/In review/.test(destOwner.textContent));

    const conflictOwner = byAttr(group(root, "conflicts"), "data-impact-owner");
    assert.strictEqual(conflictOwner.getAttribute("data-impact-owner"), "data-steward@example.com");
    assert.strictEqual(conflictOwner.getAttribute("data-impact-review"), "open");

    assert.strictEqual(allByAttr(root, "data-impact-owner").length, 2,
      "only the unresolved groups carry an owner");
  });

  await test("missing review metadata falls back to the migration administrator", () => {
    const impact = completeImpact();
    delete impact.review;
    setPayload(impact);
    const root = render();
    const owner = byAttr(group(root, "destination_only"), "data-impact-owner");
    assert.strictEqual(owner.getAttribute("data-impact-owner"), "default");
    assert.ok(/Migration administrator/.test(owner.textContent));
    assert.strictEqual(owner.getAttribute("data-impact-review"), "open");
  });

  await test("partial or unknown coverage never implies zero risk", () => {
    const unknown = M.cutoverImpact.assess({ coverage: "unknown", surfaces: ["mail"] }, { now: NOW });
    assert.strictEqual(unknown.status, "unknown");
    assert.strictEqual(unknown.complete, false);
    assert.strictEqual(unknown.total, null);
    assert.strictEqual(unknown.groups.length, 0);

    const partial = M.cutoverImpact.assess({
      coverage: "partial",
      counts: { destination_only: 2, conflicts: 0, unchanged: 0 },
      surfaces: ["mail"],
    }, { now: NOW });
    assert.strictEqual(partial.status, "partial");
    assert.strictEqual(partial.complete, false);
    assert.strictEqual(partial.groups.length, 0, "reported counts are not presented as complete");
    assert.strictEqual(partial.total, null);

    const incompleteClaim = M.cutoverImpact.assess({
      coverage: "complete",
      counts: { destination_only: 2 },
      surfaces: ["mail"],
    }, { now: NOW });
    assert.strictEqual(incompleteClaim.status, "partial",
      "a complete claim without every group is partial");
    assert.strictEqual(incompleteClaim.groups.length, 0);

    setPayload({ coverage: "unknown", surfaces: ["mail"], assessed_at: new Date().toISOString() });
    const root = render();
    assert.strictEqual(root.getAttribute("data-impact-state"), "unknown");
    assert.ok(byAttr(root, "data-impact-partial"), "partial warning is visible");
    assert.strictEqual(group(root, "destination_only"), null);
    assert.strictEqual(group(root, "conflicts"), null);
    assert.strictEqual(group(root, "unchanged"), null);
    const unknownRow = group(root, "unknown");
    assert.ok(unknownRow, "unknown scope is its own group");
    assert.strictEqual(unknownRow.getAttribute("data-impact-count"), null, "no invented count");
    assert.strictEqual(unknownRow.getAttribute("data-impact-unresolved"), "true");
  });

  await test("a changed revision marks the report obsolete", () => {
    const model = M.cutoverImpact.assess(completeImpact(), {
      now: NOW, currentRevision: "rev-2",
    });
    assert.strictEqual(model.obsolete, true);

    setPayload(completeImpact());
    M.state.cutover.impactStale = true;
    const root = render();
    assert.strictEqual(root.getAttribute("data-impact-state"), "obsolete");
    assert.ok(byAttr(root, "data-impact-obsolete"), "obsolete notice is visible");
    assert.strictEqual(byAttr(root, "data-impact-stale"), null, "obsolete wins over age");
  });

  await test("obsolete assessment blocks the rollback action until refresh", async () => {
    let rollbackCalls = 0;
    let rollbacks = [];
    M.cutoverApi = {
      load: () => Promise.resolve({ rollback_impact: completeImpact(), rollback: { deadline: FUTURE } }),
      rollback: (body) => { rollbackCalls += 1; rollbacks.push(body); return Promise.resolve({}); },
      describe: (error) => String(error && (error.message || error.code)),
    };
    M.cutoverMount = undefined;
    setPayload(completeImpact());
    M.state.cutover.rollbackReason = "routing regressed";
    M.state.cutover.impactStale = true;
    confirmInput.value = "ROLLBACK";
    const handlers = M.cutoverActions.actions();

    const blocked = await handlers.rollback();
    assert.strictEqual(blocked, false, "rollback is refused");
    assert.strictEqual(rollbackCalls, 0, "no write request is sent");
    assert.ok(/obsolete/i.test(statusHost.textContent), "the refusal explains the stale report");

    M.state.cutover.impactStale = false;
    const allowed = await handlers.rollback();
    assert.strictEqual(allowed, true);
    assert.strictEqual(rollbackCalls, 1);
    assert.strictEqual(rollbacks[0].reason, "routing regressed");
    assert.strictEqual(rollbacks[0].impact_revision, "rev-1");
    assert.strictEqual(rollbacks[0].impact_observation, OBSERVATION);
  });

  await test("refresh re-reads the report and never writes routing or data", async () => {
    let loadCalls = 0;
    let rollbackCalls = 0;
    M.cutoverApi = {
      load: () => { loadCalls += 1; return Promise.resolve({ rollback_impact: completeImpact(), rollback: { deadline: FUTURE } }); },
      rollback: () => { rollbackCalls += 1; return Promise.resolve({}); },
    };
    setPayload(completeImpact());
    M.state.cutover.impactStale = true;

    const result = await M.cutoverActions.actions()["refresh-impact"]();
    assert.strictEqual(result, true);
    assert.strictEqual(loadCalls, 1, "refresh reads the document once");
    assert.strictEqual(rollbackCalls, 0, "refresh does not roll back");
    assert.strictEqual(M.state.cutover.impactStale, false, "a successful refresh clears the stale flag");
    assert.strictEqual(M.state.cutover.impactJobId, M.state.jobId);

    render();
    assert.strictEqual(loadCalls, 1, "rendering does not fetch");
    impactHost.children = [];
    assert.ok(!/localStorage|sessionStorage|indexedDB|fetch\(|XMLHttpRequest/.test(impactSource),
      "the report module stores and requests nothing itself");
    assert.ok(!/cutoverApi|cutoverActions|writeText|POST/.test(impactSource),
      "the report module owns no write path");
  });

  await test("an expired recovery deadline is shown and a future one is not", () => {
    setPayload(completeImpact(), { rollback: { deadline: PAST, armed: true, drill: {} } });
    let root = render();
    assert.ok(byAttr(root, "data-impact-expired"), "expired deadline is visible");

    setPayload(completeImpact(), { rollback: { deadline: FUTURE, armed: true, drill: {} } });
    root = render();
    assert.strictEqual(byAttr(root, "data-impact-expired"), null);
  });

  await test("a report older than five minutes asks for a refresh", () => {
    const old = completeImpact({ assessed_at: new Date(NOW - 6 * 60000).toISOString() });
    const model = M.cutoverImpact.assess(old, { now: NOW });
    assert.strictEqual(model.fresh, false);
    const fresh = M.cutoverImpact.assess(old, { now: NOW - 4 * 60000 });
    assert.strictEqual(fresh.fresh, true);

    setPayload(old);
    const root = render();
    assert.ok(byAttr(root, "data-impact-stale"), "stale report is marked");
  });

  await test("the panel states its scope, timestamp and read-only contract", () => {
    setPayload(completeImpact());
    const root = render();
    const scope = byAttr(root, "data-impact-scope").textContent;
    assert.ok(/2 surfaces/.test(scope), "surface count");
    assert.ok(/9 records/.test(scope), "record count");
    assert.ok(/complete/.test(scope), "coverage");
    assert.ok(/Read-only report generated/.test(byAttr(root, "data-impact-assessed").textContent));
    const readonly = byAttr(root, "data-impact-readonly").textContent;
    assert.ok(/never changes routing or data/.test(readonly));
  });

  await test("catalogs carry every new key once, with English and pt-BR long labels", () => {
    const locales = fs.readdirSync(LOCALES).filter((name) =>
      fs.existsSync(path.join(LOCALES, name, "migration.ftl")));
    assert.strictEqual(locales.length, 10, "ten supported catalogs");

    const referenced = new Set((impactSource.match(/migration-[a-z0-9-]+/g) || []));
    ["open", "in-progress", "resolved"].forEach((state) =>
      referenced.add("migration-rollback-impact-review-" + state));
    assert.ok(referenced.size >= 25, "the module references its keys");

    const catalog = {};
    locales.forEach((locale) => {
      const source = fs.readFileSync(path.join(LOCALES, locale, "migration.ftl"), "utf8");
      const map = {};
      source.split("\n").forEach((line) => {
        const match = /^([A-Za-z][A-Za-z0-9_-]*)\s*=\s*(.*)$/.exec(line);
        if (!match) return;
        assert.ok(!Object.prototype.hasOwnProperty.call(map, match[1]),
          locale + " duplicates " + match[1]);
        map[match[1]] = match[2];
      });
      catalog[locale] = map;
    });

    referenced.forEach((key) => {
      locales.forEach((locale) => {
        assert.ok(Object.prototype.hasOwnProperty.call(catalog[locale], key),
          locale + " is missing " + key);
        assert.ok(catalog[locale][key].trim().length > 0, locale + " leaves " + key + " empty");
      });
    });

    assert.ok(catalog.en["migration-rollback-impact-readonly"].length > 80,
      "English read-only label is explicit");
    assert.ok(catalog["pt-BR"]["migration-rollback-impact-readonly"].length > 80,
      "pt-BR read-only label is long");
    assert.ok(catalog["pt-BR"]["migration-rollback-impact-partial"].indexOf("risco") > 0,
      "pt-BR partial report keeps its full warning");
  });

  await test("template and styles keep the live region and mobile-safe layout", () => {
    const template = read("08c_cutover_template.js");
    const html = fs.readFileSync(path.resolve(__dirname, "..", "migration", "migration.html"), "utf8");
    const css = fs.readFileSync(path.resolve(__dirname, "..", "migration", "migration-cutover.css"), "utf8");
    assert.ok(/data-cutover-rollback-impact role="status" aria-live="polite"/.test(template),
      "the impact region is a live region");
    assert.ok(html.indexOf("08f2_cutover_impact.js") < html.indexOf("08f_cutover_render_safety.js"),
      "the assessment module loads before the safety renderer");
    assert.ok(/\.gb-mig-impact-group \.gb-mig-impact-owner[\s\S]*?grid-column: 1 \/ -1/.test(css),
      "owner line spans the row");
    assert.ok(/min-block-size: 44px/.test(css), "the disclosure and refresh keep 44 px targets");
    assert.ok(/overflow-wrap: anywhere/.test(css), "long labels wrap instead of scrolling");
  });

  const failed = results.filter((entry) => entry[0] === "FAIL");
  results.forEach((entry) => console.log(entry[0] + "  " + entry[1]));
  console.log("\n" + (results.length - failed.length) + "/" + results.length + " checks passed");
  if (failed.length) process.exit(1);
})();
