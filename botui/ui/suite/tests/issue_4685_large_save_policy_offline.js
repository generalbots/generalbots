#!/usr/bin/env node
"use strict";

/*
 * #4685 — offline parity proof that the large-document save path reports through
 * the shared Docs/Office outcome policy instead of a private vocabulary.
 *
 * The large path remains a local preview, but its stale ETag refusal and size
 * ceiling refusal must normalize to the same machine code, reason, fidelity and
 * recovery step as normal/autosave/agent saves. The inspector must render those
 * normalized fields, never a misleading success state.
 * Run: node botui/ui/suite/tests/issue_4685_large_save_policy_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { Element, textOf, buttonsOf } = require("./issue_4685_save_dom_harness");

const SUITE = path.resolve(__dirname, "..");
const ROOT = path.resolve(SUITE, "..", "..", "..");
const OUTCOME = path.join(SUITE, "js", "office-save-outcome.js");
const LARGE = [
  "84_large_state.js",
  "85_large_fixture.js",
  "86_large_window.js",
  "87_large_save.js",
  "88_large_degradation.js",
  "89_large_baseline.js",
  "90_large_inspector.js",
].reduce(function (map, name) {
  map[name] = path.join(SUITE, "docs", "modules", name);
  return map;
}, {});
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

let passed = 0;
const failures = [];

function check(condition, label) {
  if (condition) {
    passed += 1;
    return;
  }
  failures.push(label);
  console.error("FAIL " + label);
}

function read(abs) {
  return fs.readFileSync(abs, "utf8");
}

// --- static contracts -----------------------------------------------------
const outcomeSource = read(OUTCOME);
const largeSaveSource = read(LARGE["87_large_save.js"]);
const inspectorSource = read(LARGE["90_large_inspector.js"]);
check(
  outcomeSource.indexOf('doc_save_conflict: "source_conflict"') !== -1 &&
    outcomeSource.indexOf('doc_save_version_conflict: "source_conflict"') !== -1 &&
    outcomeSource.indexOf('office_payload_too_large: "resource_limit"') !== -1,
  "the shared outcome normalizer owns both Docs conflicts and payload limits"
);
check(
  largeSaveSource.indexOf("S.outcome = function") !== -1 &&
    largeSaveSource.indexOf("GBOfficeOutcome") !== -1 &&
    largeSaveSource.indexOf("doc_save_conflict") !== -1 &&
    largeSaveSource.indexOf("office_payload_too_large") !== -1,
  "the large-save policy routes refusals through shared outcome codes"
);
check(
  inspectorSource.indexOf("NS.Save.outcome(result)") !== -1 &&
    inspectorSource.indexOf("NEXT_STEP_KEYS") !== -1 &&
    inspectorSource.indexOf("data-outcome-code") !== -1 &&
    inspectorSource.indexOf("data-outcome-reason") !== -1 &&
    inspectorSource.indexOf("data-outcome-fidelity") !== -1 &&
    inspectorSource.indexOf("data-outcome-degraded") !== -1,
  "the large-save inspector renders shared outcome and recovery fields"
);
LOCALES.forEach(function (locale) {
  const catalog = read(path.join(ROOT, "botlib", "locales", locale, "office-save.ftl"));
  check(
    catalog.indexOf("office-save-reason-source-conflict = ") !== -1 &&
      catalog.indexOf("office-save-next-step-source-conflict = ") !== -1 &&
      catalog.indexOf("office-save-reason-resource-limit = ") !== -1,
    locale + " catalog has the shared conflict and size refusal strings"
  );
});

// --- runtime sandbox ------------------------------------------------------
function makeStorage() {
  const data = Object.create(null);
  return {
    get length() { return Object.keys(data).length; },
    key: function (index) { return Object.keys(data)[index] || null; },
    getItem: function (key) {
      return Object.prototype.hasOwnProperty.call(data, key) ? data[key] : null;
    },
    setItem: function (key, value) { data[key] = String(value); },
    removeItem: function (key) { delete data[key]; },
  };
}

function makeSandbox(loadOutcome) {
  const head = new Element("head");
  const body = new Element("body");
  const document = {
    head: head,
    body: body,
    activeElement: null,
    hidden: false,
    getElementById: function () { return null; },
    querySelector: function () { return null; },
    querySelectorAll: function () { return []; },
    createElement: function (tag) { return new Element(tag); },
    addEventListener: function () {},
    removeEventListener: function () {},
  };
  const sandbox = {
    console: console,
    document: document,
    localStorage: makeStorage(),
    navigator: { onLine: true },
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  if (loadOutcome) {
    vm.runInContext(read(OUTCOME), sandbox, { filename: "office-save-outcome.js" });
  }
  Object.keys(LARGE).forEach(function (name) {
    vm.runInContext(read(LARGE[name]), sandbox, { filename: name });
  });
  return { sandbox: sandbox, document: document };
}

function findNode(root, predicate) {
  if (!root) return null;
  if (predicate(root)) return root;
  const children = root.children || [];
  for (let i = 0; i < children.length; i += 1) {
    const found = findNode(children[i], predicate);
    if (found) return found;
  }
  return null;
}

const runtime = makeSandbox(true);
const sandbox = runtime.sandbox;
const NS = sandbox.DocsLarge;
const shared = sandbox.GBOfficeOutcome;
const ceiling = NS.CEILING_BYTES;

function state(overrides) {
  return Object.assign({
    version: NS.VERSION,
    sizeMb: 5,
    mode: "automatic",
    etag: "v1",
    etagSent: "v1",
    queue: [],
    editingEnabled: false,
    fullBytes: 1024 * 1024,
  }, overrides || {});
}

// Successful local preview save reports model_only through the shared policy.
const fullState = state({ fullBytes: 4096 });
const fullPlan = NS.Save.plan(fullState);
const fullOutcome = NS.Save.outcome(fullPlan);
check(fullPlan.ok === true && fullPlan.status === 200 && fullPlan.code === null, "full save succeeds with 200");
check(fullPlan.fidelity === "model_only" && fullOutcome.fidelity === "model_only", "large preview reports model_only fidelity");
check(
  fullOutcome.ok === true && fullOutcome.kind === "save" && fullOutcome.app === "docs" &&
    fullOutcome.degraded === false && fullOutcome.largeKind === "full" &&
    fullOutcome.message === NS.Save.message(fullPlan),
  "full save outcome carries the shared normalizer shape"
);
const fullCommit = NS.Save.commit(fullState, fullPlan);
check(fullCommit.ok === true && fullCommit.lostData === false && fullState.etag === "v2", "full save commits and advances ETag");

const incrementalState = state({
  fullBytes: 2 * 1024 * 1024,
  queue: [{ blockId: "blk-000001", bytes: 512 }],
});
const incrementalPlan = NS.Save.plan(incrementalState);
const incrementalOutcome = NS.Save.outcome(incrementalPlan);
check(
  incrementalPlan.kind === "incremental" && incrementalPlan.ok === true &&
    incrementalOutcome.ok === true && incrementalOutcome.largeKind === "incremental",
  "incremental save succeeds through the shared outcome"
);
const incrementalCommit = NS.Save.commit(incrementalState, incrementalPlan);
check(
  incrementalCommit.ok === true && incrementalCommit.queueDepth === 0 && incrementalState.etag === "v2",
  "incremental save clears only the committed queue"
);

// Stale ETag — the local analogue of a source-revision conflict.
const staleState = state({ etag: "v2", etagSent: "v1", queue: [{ blockId: "blk-000002", bytes: 700 }] });
const stalePlan = NS.Save.plan(staleState);
const staleOutcome = NS.Save.outcome(stalePlan);
check(
  stalePlan.ok === false && stalePlan.success === false && stalePlan.status === 409 &&
    stalePlan.code === "doc_save_conflict" && stalePlan.fidelity === "not_written",
  "stale large save reports 409 doc_save_conflict and not_written fidelity"
);
check(
  staleOutcome.ok === false && staleOutcome.code === "doc_save_conflict" &&
    staleOutcome.reason === "source_conflict" && staleOutcome.fidelity === "not_written" &&
    staleOutcome.degraded === true && staleOutcome.status === 409,
  "stale large save normalizes to the shared source_conflict outcome"
);
check(
  shared.TOP_LEVEL_REASONS.doc_save_conflict === "source_conflict" &&
    Array.isArray(shared.NEXT_STEP_KEYS.source_conflict),
  "stale large save code maps to the shared recovery step"
);
const staleCommit = NS.Save.commit(staleState, stalePlan);
check(
  staleCommit.ok === false && staleCommit.lostData === false &&
    staleCommit.queueDepth === 1 && staleCommit.etag === "v2" &&
    staleState.queue[0].blockId === "blk-000002",
  "a stale refusal preserves the queued edit and leaves the ETag untouched"
);

const normalVersionConflict = shared.normalize({
  id: "doc-1",
  success: false,
  code: "doc_save_version_conflict",
  fidelity: "not_written",
  message: "Another editor saved first",
}, { app: "docs" });
const normalSourceConflict = shared.normalize({
  id: "doc-1",
  success: false,
  code: "doc_save_conflict",
  fidelity: "not_written",
  message: "The Drive file changed since you opened it",
}, { app: "docs" });
check(
  normalVersionConflict.ok === false && normalVersionConflict.code === "doc_save_version_conflict" &&
    normalVersionConflict.reason === "source_conflict",
  "normal Docs revision conflict normalizes to source_conflict"
);
check(
  shared.isDegraded(normalVersionConflict) === true && shared.isDegraded(normalSourceConflict) === true &&
    normalSourceConflict.reason === "source_conflict" && normalSourceConflict.code === "doc_save_conflict",
  "normal and large conflicts share reason, fidelity and degraded policy"
);

// Payload ceilings — full and incremental both refuse with the shared code.
const overFullState = state({ fullBytes: ceiling + 1 });
const overFullPlan = NS.Save.plan(overFullState);
const overFullOutcome = NS.Save.outcome(overFullPlan);
check(
  overFullPlan.ok === false && overFullPlan.status === 413 &&
    overFullPlan.code === "office_payload_too_large" && overFullPlan.fidelity === "not_written",
  "oversized full save reports 413 office_payload_too_large"
);
check(
  overFullOutcome.ok === false && overFullOutcome.code === "office_payload_too_large" &&
    overFullOutcome.reason === "resource_limit" && overFullOutcome.fidelity === "not_written" &&
    overFullOutcome.degraded === true,
  "oversized full save normalizes to the shared resource_limit outcome"
);
const overFullCommit = NS.Save.commit(overFullState, overFullPlan);
check(
  overFullCommit.ok === false && overFullCommit.lostData === false && overFullState.etag === "v1",
  "oversized full save does not mutate ETag or lose data"
);

const overIncrementalState = state({
  etag: "v1",
  etagSent: "v1",
  queue: [{ blockId: "blk-000003", bytes: ceiling + 1 }],
});
const overIncrementalPlan = NS.Save.plan(overIncrementalState);
const overIncrementalOutcome = NS.Save.outcome(overIncrementalPlan);
check(
  overIncrementalPlan.kind === "incremental" && overIncrementalPlan.ok === false &&
    overIncrementalPlan.status === 413 && overIncrementalPlan.code === "office_payload_too_large" &&
    overIncrementalOutcome.reason === "resource_limit" && overIncrementalOutcome.degraded === true,
  "oversized incremental save normalizes to the shared resource_limit outcome"
);
const overIncrementalCommit = NS.Save.commit(overIncrementalState, overIncrementalPlan);
check(
  overIncrementalCommit.lostData === false && overIncrementalCommit.queueDepth === 1 &&
    overIncrementalState.queue[0].blockId === "blk-000003" && overIncrementalState.etag === "v1",
  "oversized incremental save keeps the batch for splitting"
);
const normalTooLarge = shared.normalize({
  id: "doc-1",
  success: false,
  code: "office_payload_too_large",
  fidelity: "not_written",
  message: "Document too large",
}, { app: "docs" });
check(
  normalTooLarge.reason === "resource_limit" && overIncrementalOutcome.reason === normalTooLarge.reason &&
    shared.isDegraded(normalTooLarge) === true,
  "normal and large size refusals share the resource_limit policy"
);

// Fallback when the shared outcome script is absent still uses the same reason vocabulary.
const fallback = makeSandbox(false).sandbox;
const fallbackNS = fallback.DocsLarge;
const fallbackStale = fallbackNS.Save.outcome(fallbackNS.Save.plan(
  state({ etag: "v2", etagSent: "v1" })
));
const fallbackLarge = fallbackNS.Save.outcome(fallbackNS.Save.plan(
  state({ fullBytes: ceiling + 1 })
));
check(
  fallbackStale.ok === false && fallbackStale.reason === "source_conflict" &&
    fallbackStale.code === "doc_save_conflict" && fallbackStale.degraded === true,
  "large-save fallback keeps conflict reason and degradation semantics"
);
check(
  fallbackLarge.ok === false && fallbackLarge.reason === "resource_limit" &&
    fallbackLarge.code === "office_payload_too_large" && fallbackLarge.degraded === true,
  "large-save fallback keeps size-refusal reason and degradation semantics"
);

// --- inspector UI routes the displayed outcome through the shared policy ---
const shell = NS.dialog.open();
const fullButton = findNode(shell.body, function (node) {
  return node.tagName === "BUTTON" && node.textContent === "Save full body";
});
const incrementalButton = findNode(shell.body, function (node) {
  return node.tagName === "BUTTON" && node.textContent === "Save changed blocks";
});
const loadButton = findNode(shell.body, function (node) {
  return node.tagName === "BUTTON" && node.textContent === "Load fixture";
});
const sizeSelect = findNode(shell.body, function (node) { return node.tagName === "SELECT"; });
const etagInput = findNode(shell.body, function (node) {
  return node.tagName === "INPUT" && node.getAttribute("type") === "text";
});
const failure = findNode(shell.body, function (node) {
  return node.className === "gb-large-failure";
});
check(
  !!fullButton && !!incrementalButton && !!loadButton && !!sizeSelect && !!etagInput && !!failure,
  "the large-save dialog renders controls and a status region"
);
if (fullButton && incrementalButton && failure) {
  // The fixture sizes are all above the preview ceiling, so a successful local
  // write is exercised through the incremental path that fits under it.
  incrementalButton.click();
  check(
    failure.getAttribute("data-outcome-code") === "" &&
      failure.getAttribute("data-outcome-reason") === "" &&
      failure.getAttribute("data-outcome-fidelity") === "model_only" &&
      failure.getAttribute("data-outcome-degraded") === "0" &&
      failure.className.indexOf("gb-large-failure-ok") !== -1 &&
      textOf(failure).indexOf("Saved") !== -1,
    "successful large save marks the status region as ok model_only"
  );
  if (sizeSelect && loadButton) {
    sizeSelect.value = "20";
    loadButton.click();
  }
  fullButton.click();
  const refusalText = textOf(failure);
  check(
    failure.getAttribute("data-outcome-code") === "office_payload_too_large" &&
      failure.getAttribute("data-outcome-reason") === "resource_limit" &&
      failure.getAttribute("data-outcome-fidelity") === "not_written" &&
      failure.getAttribute("data-outcome-degraded") === "1" &&
      failure.className.indexOf("gb-large-failure-error") !== -1 &&
      refusalText.indexOf("Document too large for full save") !== -1 &&
      refusalText.indexOf("Saved") === -1,
    "oversized inspector save shows the shared refusal fields, not a Saved label"
  );
  if (etagInput) etagInput.value = "v0";
  fullButton.click();
  const conflictText = textOf(failure);
  check(
    failure.getAttribute("data-outcome-code") === "doc_save_conflict" &&
      failure.getAttribute("data-outcome-reason") === "source_conflict" &&
      failure.getAttribute("data-outcome-fidelity") === "not_written" &&
      failure.getAttribute("data-outcome-degraded") === "1" &&
      failure.className.indexOf("gb-large-failure-error") !== -1 &&
      conflictText.indexOf("Stale save rejected") !== -1 &&
      conflictText.indexOf("Reload the latest Drive file or use Save a copy") !== -1 &&
      conflictText.indexOf("Saved") === -1,
    "stale inspector save shows the shared conflict reason and recovery step"
  );
}
const statusNode = findNode(shell.root, function (node) { return node.id === "docs-large-status"; });
check(!!statusNode && typeof statusNode.textContent === "string", "the dialog keeps its live status region");
check(
  buttonsOf(shell.body).length > 0 &&
    buttonsOf(shell.body).every(function (node) { return node.getAttribute("type") === "button"; }),
  "large-save inspector actions remain native buttons"
);

if (failures.length) {
  console.error("#4685 large-save policy checks failed: " + failures.length + " (passed " + passed + ")");
  process.exit(1);
}
console.log("#4685 large-save policy checks passed: " + passed);
