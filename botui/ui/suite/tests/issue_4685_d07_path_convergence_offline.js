#!/usr/bin/env node
"use strict";
/* #4685 D07 — offline executable convergence proof for Docs save paths:
 * normal save, autosave, large-save preview and agent path (docs.save /
 * docs.autosave bindings + navigation shape) through shared outcome/notice.
 * Run: node botui/ui/suite/tests/issue_4685_d07_path_convergence_offline.js */
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { Element, textOf, buttonsOf, isReachableButton } = require("./issue_4685_save_dom_harness");
const SUITE = path.resolve(__dirname, "..");
const ROOT = path.resolve(SUITE, "..", "..", "..");
const mod = function (name) { return path.join(SUITE, "docs", "modules", name); };
const P = {
  outcome: path.join(SUITE, "js", "office-save-outcome.js"),
  notice: path.join(SUITE, "js", "office-save-notice.js"),
  draft: path.join(SUITE, "js", "offline-draft.js"),
  save: mod("02_save.js"), conflict: mod("02a_save_conflict.js"), offer: mod("02d_save_rebuild_offer.js"),
  largeSave: mod("87_large_save.js"), largeInspector: mod("90_large_inspector.js"),
  largeFiles: ["84_large_state.js", "85_large_fixture.js", "86_large_window.js", "87_large_save.js",
    "88_large_degradation.js", "89_large_baseline.js", "90_large_inspector.js"].map(mod),
  endpoints: path.join(ROOT, "botserver/src/apps/commands/verb_endpoints/table/office_endpoints.rs"),
  verbTests: path.join(ROOT, "botserver/src/apps/commands/verb_endpoint_tests.rs"),
  apiExec: path.join(ROOT, "botserver/src/core/bot/api_exec.rs"),
  saveBackError: path.join(ROOT, "botserver/crates/botdocs/src/storage_save_back_error.rs"),
  saveVersion: path.join(ROOT, "botserver/crates/botdocs/src/storage_save_version.rs"),
};
let passed = 0;
const failures = [];
function check(condition, label) {
  if (condition) { passed += 1; return; }
  failures.push(label);
  console.error("FAIL " + label);
}
function read(abs) { return fs.readFileSync(abs, "utf8"); }
function contains(abs, needle, label) { check(read(abs).indexOf(needle) !== -1, label); }
function translate(key, fallback, params) {
  let text = fallback == null ? key : String(fallback);
  if (params) Object.keys(params).forEach(function (name) {
    text = text.replace(new RegExp("\\{\\s*\\$?" + name + "\\s*\\}", "g"), String(params[name]));
  });
  return text;
}
function findNode(root, predicate) {
  if (!root) return null;
  if (predicate(root)) return root;
  for (const child of root.children || []) {
    const found = findNode(child, predicate);
    if (found) return found;
  }
  return null;
}
function titleOf(host) {
  const strong = findNode(host, function (node) { return node.tagName === "STRONG"; });
  return strong ? strong.textContent : "";
}
function makeStorage() {
  const data = Object.create(null);
  return {
    get length() { return Object.keys(data).length; },
    key: function (i) { return Object.keys(data)[i] || null; },
    getItem: function (k) { return Object.prototype.hasOwnProperty.call(data, k) ? data[k] : null; },
    setItem: function (k, v) { data[k] = String(v); }, removeItem: function (k) { delete data[k]; },
  };
}
function makeDocument(ids) {
  const head = new Element("head");
  const body = new Element("body");
  const map = Object.assign(Object.create(null), ids || {});
  const document = {
    head: head, body: body, hidden: false, activeElement: null,
    getElementById: function (id) { return map[id] || null; },
    querySelector: function () { return null; }, querySelectorAll: function () { return []; },
    createElement: function (tag) { return new Element(tag); },
    addEventListener: function () {}, removeEventListener: function () {},
  };
  Object.keys(map).forEach(function (id) {
    if (map[id] && map[id].parentNode == null && id !== "saveStatus") body.appendChild(map[id]);
  });
  return { document: document, map: map };
}
function baseSandbox(document, extra) {
  const sandbox = Object.assign({
    console: console, Promise: Promise, Date: Date, Math: Math, JSON: JSON,
    Map: Map, Blob: Blob, document: document, navigator: { onLine: true },
    setTimeout: function () { return 1; }, clearTimeout: function () {},
    addEventListener: function () {}, removeEventListener: function () {},
    docsT: translate, gbT: translate, SAVE_ERR_COLOR: "#b91c1c", SAVE_OK_COLOR: "#15803d", SAVE_DEBOUNCE_MS: 1500,
  }, extra || {});
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  return sandbox;
}
function load(sandbox, file) { vm.runInContext(read(file), sandbox, { filename: path.basename(file) }); }
function info(host, state) {
  return { state: state, visible: !host.hidden, title: titleOf(host),
    className: host.className, text: textOf(host), buttons: buttonsOf(host) };
}
function makeNoticeSandbox() {
  const host = new Element("div");
  host.id = "officeSaveStatus";
  host.hidden = true;
  const document = makeDocument({ officeSaveStatus: host }).document;
  const sandbox = baseSandbox(document);
  load(sandbox, P.outcome);
  load(sandbox, P.notice);
  return {
    sandbox: sandbox, host: host,
    show: function (input) {
      host.removeAttribute("data-gb-office-signature");
      return info(host, sandbox.GBOfficeSaveNotice.show(input, { app: "docs" }));
    },
    fromXhr: function (status, body) {
      host.removeAttribute("data-gb-office-signature");
      const xhr = { status: status, responseText: JSON.stringify(body) };
      return info(host, sandbox.GBOfficeSaveNotice.fromXhr(xhr, { app: "docs" }));
    },
  };
}
function parseBody(call) {
  try { return JSON.parse(call.options.body || "{}"); } catch (_) { return {}; }
}
function fakeResponse(spec) {
  return Promise.resolve({ status: spec.status, ok: spec.status >= 200 && spec.status < 300,
    json: function () { return Promise.resolve(spec.body || {}); } });
}
function makeDocsPage(specs) {
  const saveStatus = new Element("span");
  saveStatus.id = "saveStatus";
  const host = new Element("div");
  host.id = "officeSaveStatus";
  host.hidden = true;
  const docTitle = new Element("input");
  docTitle.id = "docTitle";
  docTitle.value = "Report";
  const article = new Element("article");
  article.dataset = { docId: "doc-1", title: "Report" };
  article.innerHTML = "<p>server body</p>";
  article.setAttribute("contenteditable", "true");
  const document = makeDocument({ saveStatus: saveStatus, officeSaveStatus: host, docTitle: docTitle }).document;
  const storage = makeStorage();
  storage.setItem("gb-local-identity", "user-1/workspace-a");
  const calls = [];
  const sandbox = baseSandbox(document, {
    localStorage: storage,
    docsSanitizeDocHtml: function (html) { return String(html == null ? "" : html); },
    getActiveArticle: function () { return article; },
    docsEnsureArticleDocId: function (target) { return target.dataset ? target.dataset.docId || "" : ""; },
    docsIsReadOnly: function () { return false; }, docsServerTitle: function () { return undefined; },
    docsApplyDocumentTitle: function () {}, updatePageCount: function () {},
    fetch: function (url, options) {
      calls.push({ url: url, options: options || {} });
      return fakeResponse(specs[Math.min(calls.length - 1, specs.length - 1)] || specs[specs.length - 1]);
    },
  });
  [P.draft, P.outcome, P.notice, P.offer, P.save, P.conflict].forEach(function (file) { load(sandbox, file); });
  return { sandbox: sandbox, article: article, saveStatus: saveStatus, host: host, calls: calls, storage: storage };
}
function schedule(page, body, title) {
  page.article.innerHTML = body;
  if (title === undefined) page.sandbox.scheduleSave("doc-1", body);
  else page.sandbox.scheduleSave("doc-1", body, title);
  return page.sandbox.flushDocSave("doc-1");
}
function makeLargeSandbox() {
  const status = new Element("div");
  status.id = "docs-large-status";
  const modal = new Element("div");
  modal.id = "docs-modal-container";
  const document = makeDocument({ "docs-large-status": status, "docs-modal-container": modal }).document;
  const sandbox = baseSandbox(document, { localStorage: makeStorage() });
  load(sandbox, P.outcome);
  P.largeFiles.forEach(function (file) { load(sandbox, file); });
  return { sandbox: sandbox, NS: sandbox.DocsLarge };
}
function largeState(NS, overrides) {
  return Object.assign({ version: NS.VERSION, sizeMb: 5, mode: "automatic", etag: "v1", etagSent: "v1",
    queue: [], editingEnabled: false, fullBytes: 1024 * 1024 }, overrides || {});
}
function agentWrap(response, extra) {
  return Object.assign({}, response, { navigate: true, app: "docs", label: "Save document",
    deep_link: "app://docs?file=doc-1" }, extra || {});
}
function loopbackError(method, route, status, body) {
  const message = body.message || body.error || "request failed";
  const code = typeof body.code === "string" ? body.code.trim() : "";
  return code ? method + " " + route + " -> HTTP " + status + ": " + message + " [" + code + "]"
    : method + " " + route + " -> HTTP " + status + ": " + message;
}
// --- static wiring: agent verbs, refusal codes and shared modules ---------
const endpoints = read(P.endpoints); const verbTests = read(P.verbTests);
check(/bind\(\s*"docs\.save",\s*"POST",\s*"\/api\/docs\/save"/.test(endpoints) &&
  /bind\(\s*"docs\.autosave",\s*"POST",\s*"\/api\/docs\/autosave"/.test(endpoints),
  "docs.save/docs.autosave agent verbs bind their POST routes");
check(verbTests.indexOf("fn docs_save_verbs_bind_save_endpoints_and_keep_explicit_rebuild_opt_in") !== -1 &&
  verbTests.indexOf("fn agent_docs_save_refusal_codes_survive_navigation") !== -1 &&
  verbTests.indexOf("allow_regenerate") !== -1 && verbTests.indexOf("deep_link") !== -1,
  "agent endpoint tests cover save/autosave binding, opt-in rebuild and refusal navigation");
check(read(P.apiExec).indexOf("[{code}]") !== -1, "agent loopback error carries typed refusal code to chat callers");
contains(P.saveBackError, "\"doc_save_conflict\"", "Rust source-conflict code exists");
contains(P.saveBackError, "\"doc_save_fidelity_refused\"", "Rust fidelity-refusal code exists");
contains(P.saveVersion, "\"doc_save_version_conflict\"", "Rust revision-conflict code exists");
contains(P.save, "entry.title === undefined ? \"/api/docs/autosave\" : \"/api/docs/save\"", "Docs queue picks save vs autosave");
contains(P.conflict, "GBOfficeSaveNotice.show", "HTTP refusal path routes through the shared notice");
contains(P.largeSave, "S.outcome = function", "large-save policy exposes shared outcome normalizer");
contains(P.largeInspector, "NS.Save.outcome(result)", "large-save inspector renders shared outcome");
const enCatalog = read(path.join(ROOT, "botlib/locales/en/office-save.ftl"));
["office-save-reason-source-conflict", "office-save-next-step-source-conflict", "office-save-reason-resource-limit",
  "office-save-next-step-resource-limit", "office-save-rebuild-copy-action", "office-save-rebuild-copy-detail"]
  .forEach(function (key) { check(enCatalog.indexOf(key + " = ") !== -1, "en catalog has " + key); });
(async function main() {
  const notices = makeNoticeSandbox();
  // --- shared response fixtures -------------------------------------------
  const target = { bucket: "u.gbai", path: "docs/u/doc-1.json", in_place: true };
  const success = { id: "doc-1", success: true, target: target, previous_version: "1",
    new_version: "2", fidelity: "in_place", message: "Saved to docs/u/doc-1.json" };
  const rebuilt = Object.assign({}, success, { target: { bucket: "u.gbai", path: "docs/u/doc-1.docx", in_place: false }, fidelity: "regenerated", fidelity_reason: "doc_save_fidelity_refused", message: "Saved rebuilt copy" });
  const conflict = { error: "The document changed since you loaded it",
    code: "doc_save_version_conflict", id: "doc-1", expected_version: 1, current_version: 2,
    current_content: "<p>other editor</p>", retry_with: { expected_version: 2 } };
  const tooLarge = { error: "Document too large to save", code: "office_payload_too_large" };
  const regenerated = { id: "doc-1", success: true,
    target: { bucket: "u.gbai", path: "docs/u/doc-1.json", in_place: false },
    fidelity: "model_only", fidelity_reason: "doc_save_fidelity_refused",
    untouched_source: { bucket: "u.gbai", path: "report.docx", in_place: false },
    docx_patch: { preserved: 0, re_emitted: 0, warnings: [{ code: "table_style_change", table: 0 }] },
    message: "Saved to docs/u/doc-1.json (the opened file report.docx was left untouched)" };
  // --- 1. success ---------------------------------------------------------
  let normalText = "";
  for (const entry of [["Report", "/api/docs/save"], [undefined, "/api/docs/autosave"]]) {
    const page = makeDocsPage([{ status: 200, body: success }]);
    await schedule(page, "<p>edited</p>", entry[0]);
    const shown = info(page.host, page.sandbox.GBOfficeOutcome.normalize(success, { app: "docs" }));
    check(page.calls.length === 1 && page.calls[0].url === entry[1], entry[1] + " receives the save");
    check(parseBody(page.calls[0]).id === "doc-1" && parseBody(page.calls[0]).content === "<p>edited</p>", entry[1] + " sends edited body");
    check(page.saveStatus.textContent === "All changes saved", entry[1] + " reports clean save");
    check(shown.visible && shown.title === "Saved" && shown.className.indexOf("is-ok") !== -1 &&
      shown.text.indexOf("Written in place: docs/u/doc-1.json") !== -1 &&
      shown.text.indexOf("Fidelity: in place") !== -1 &&
      shown.text.indexOf("Save failed") === -1 && shown.text.indexOf("Next step:") === -1,
      entry[1] + " renders the shared clean success notice");
    check(shown.state.ok === true && shown.state.reason === null && shown.state.code === null &&
      page.sandbox.GBOfficeOutcome.isDegraded(shown.state) === false, entry[1] + " normalizes to clean success policy");
    if (!normalText) normalText = shown.text;
    else check(shown.text === normalText, "normal save and autosave render the same success notice");
  }
  const agentSuccess = notices.show(agentWrap(success, { label: "Autosave document" }));
  check(agentSuccess.title === "Saved" && agentSuccess.text === normalText &&
    agentSuccess.state.ok === true && agentSuccess.state.code === null, "agent-wrapped success renders the same notice");
  const largePage = makeLargeSandbox();
  const lNS = largePage.NS;
  const largeSuccessPlan = lNS.Save.plan(largeState(lNS, { fullBytes: 4096 }));
  const largeSuccessOutcome = lNS.Save.outcome(largeSuccessPlan);
  const largeSuccessNotice = notices.show(lNS.Save.policyResponse(largeSuccessPlan));
  check(largeSuccessOutcome.ok === true && largeSuccessOutcome.reason === null &&
    largeSuccessOutcome.code === null && largeSuccessOutcome.degraded === false &&
    largeSuccessOutcome.fidelity === "model_only", "large-save success normalizes to shared ok policy");
  check(largeSuccessNotice.title === "Saved" && largeSuccessNotice.className.indexOf("is-ok") !== -1 &&
    largeSuccessNotice.text.indexOf("Save failed") === -1 && largeSuccessNotice.text.indexOf("Next step:") === -1,
    "large-save success renders as a clean shared notice");
  // --- 2. conflict --------------------------------------------------------
  const conflictNotices = [];
  for (const entry of [["Report", "/api/docs/save"], [undefined, "/api/docs/autosave"]]) {
    const page = makeDocsPage([{ status: 409, body: conflict }]);
    await schedule(page, "<p>local conflict edit</p>", entry[0]);
    const shown = info(page.host, page.sandbox.GBOfficeOutcome.normalize(
      Object.assign({}, conflict, { success: false }), { app: "docs" }));
    check(page.calls.length === 1 && page.calls[0].url === entry[1], entry[1] + " receives 409");
    check(page.saveStatus.textContent === "Save failed — draft kept locally" &&
      page.saveStatus.textContent !== "All changes saved",
      entry[1] + " conflict never paints a saved label");
    const draft = page.sandbox.GBOfflineDraft.load("docs:doc-1");
    check(!!draft && draft.c === "<p>local conflict edit</p>",
      entry[1] + " conflict keeps the edited body in a local draft");
    const banner = findNode(page.sandbox.document.body, function (n) { return n.id === "gb-offline-banner"; });
    check(!!banner && textOf(banner).indexOf("local draft is available") !== -1,
      entry[1] + " conflict advertises local-draft recovery");
    check(shown.visible && shown.title === "Save failed" &&
      shown.className.indexOf("is-error") !== -1 &&
      shown.text.indexOf("The document changed since you loaded it") !== -1 &&
      shown.text.indexOf("Why: the opened file changed on Drive since it was opened") !== -1 &&
      shown.text.indexOf("Next step: Reload the latest Drive file or use Save a copy before saving again; your edits remain in the working model.") !== -1,
      entry[1] + " conflict renders shared reason and actionable recovery, not a misleading Saved label");
    check(shown.state.ok === false && shown.state.reason === "source_conflict" &&
      shown.state.code === "doc_save_version_conflict" && page.sandbox.GBOfficeOutcome.isDegraded(shown.state),
      entry[1] + " conflict normalizes to shared source_conflict policy");
    conflictNotices.push(shown.text);
  }
  check(conflictNotices[0] === conflictNotices[1],
    "normal save and autosave render the same conflict notice");
  const xhrConflict = notices.fromXhr(409, conflict);
  const agentConflict = notices.show(agentWrap(conflict, { success: false }));
  check(xhrConflict.text === agentConflict.text && xhrConflict.title === "Save failed" &&
    agentConflict.title === "Save failed", "shared XHR and agent-wrapped conflict produce same notice");
  const loopConflict = loopbackError("POST", "/api/docs/save", 409, conflict);
  check(loopConflict.indexOf("[doc_save_version_conflict]") !== -1 && loopConflict.indexOf("HTTP 409") !== -1,
    "agent loopback conflict keeps the same machine code");
  const staleState = largeState(lNS, { etag: "v2", etagSent: "v1", queue: [{ blockId: "blk-000002", bytes: 700 }] });
  const stalePlan = lNS.Save.plan(staleState);
  const staleOutcome = lNS.Save.outcome(stalePlan);
  const staleCommit = lNS.Save.commit(staleState, stalePlan);
  const staleNotice = notices.show(lNS.Save.policyResponse(stalePlan));
  check(staleOutcome.ok === false && staleOutcome.reason === "source_conflict" &&
    staleOutcome.code === "doc_save_conflict" && staleOutcome.degraded === true &&
    staleCommit.lostData === false && staleCommit.queueDepth === 1 && staleState.etag === "v2",
    "large-save stale ETag normalizes to source_conflict and preserves queued edits");
  check(staleNotice.title === "Save failed" && staleNotice.className.indexOf("is-error") !== -1 &&
    staleNotice.text.indexOf("Why: the opened file changed on Drive since it was opened") !== -1 &&
    staleNotice.text.indexOf("Next step: Reload the latest Drive file or use Save a copy before saving again; your edits remain in the working model.") !== -1 &&
    staleNotice.text.indexOf("Saved") === -1,
    "large-save conflict renders the same reason/recovery notice without a misleading Saved label");
  // --- 3. 413 / resource_limit -------------------------------------------
  const largeLimitNotices = [];
  for (const entry of [["Report", "/api/docs/save"], [undefined, "/api/docs/autosave"]]) {
    const page = makeDocsPage([{ status: 413, body: tooLarge }]);
    await schedule(page, "<p>oversized edit</p>", entry[0]);
    const shown = info(page.host, page.sandbox.GBOfficeOutcome.normalize(
      Object.assign({}, tooLarge, { success: false }), { app: "docs" }));
    check(page.calls.length === 1 && page.calls[0].url === entry[1], entry[1] + " receives 413");
    check(page.saveStatus.textContent === "Save failed — draft kept locally",
      entry[1] + " 413 never paints a saved label");
    const draft = page.sandbox.GBOfflineDraft.load("docs:doc-1");
    check(!!draft && draft.c === "<p>oversized edit</p>", entry[1] + " 413 keeps the edited body in a local draft");
    check(shown.visible && shown.title === "Save failed" &&
      shown.className.indexOf("is-error") !== -1 &&
      shown.text.indexOf("Document too large to save") !== -1 &&
      shown.text.indexOf("Why: the request exceeds a spreadsheet memory, size or range limit") !== -1 &&
      shown.text.indexOf("Next step: Reduce the workbook size, cell count or requested range, then retry.") !== -1 &&
      titleOf(page.host) !== "Saved",
      entry[1] + " 413 renders shared resource_limit reason and recovery, not Saved");
    check(shown.state.ok === false && shown.state.reason === "resource_limit" &&
      shown.state.code === "office_payload_too_large" && page.sandbox.GBOfficeOutcome.isDegraded(shown.state),
      entry[1] + " 413 normalizes to shared resource_limit policy");
    largeLimitNotices.push(shown.text);
  }
  check(largeLimitNotices[0] === largeLimitNotices[1],
    "normal save and autosave render the same 413 notice");
  const xhrLimit = notices.fromXhr(413, tooLarge);
  const agentLimit = notices.show(agentWrap(tooLarge, { success: false }));
  check(xhrLimit.text === agentLimit.text && xhrLimit.title === "Save failed" &&
    agentLimit.text.indexOf("Next step: Reduce the workbook size, cell count or requested range, then retry.") !== -1,
    "shared XHR and agent-wrapped 413 produce same notice with recovery");
  check(loopbackError("POST", "/api/docs/autosave", 413, tooLarge).indexOf("[office_payload_too_large]") !== -1,
    "agent loopback 413 keeps the same machine code");
  const overPlan = lNS.Save.plan(largeState(lNS, { fullBytes: lNS.CEILING_BYTES + 1 }));
  const overOutcome = lNS.Save.outcome(overPlan);
  const overCommit = lNS.Save.commit(largeState(lNS, { fullBytes: lNS.CEILING_BYTES + 1 }), overPlan);
  const overNotice = notices.show(lNS.Save.policyResponse(overPlan));
  check(overOutcome.ok === false && overOutcome.reason === "resource_limit" &&
    overOutcome.code === "office_payload_too_large" && overOutcome.degraded === true &&
    overCommit.lostData === false, "large-save 413 normalizes to resource_limit without losing data");
  check(overNotice.title === "Save failed" && overNotice.className.indexOf("is-error") !== -1 &&
    overNotice.text.indexOf("Why: the request exceeds a spreadsheet memory, size or range limit") !== -1 &&
    overNotice.text.indexOf("Next step: Reduce the workbook size, cell count or requested range, then retry.") !== -1 &&
    overNotice.text.indexOf("Saved") === -1,
    "large-save 413 renders the shared resource_limit notice with recovery, not Saved");
  // --- 4. regenerated-copy refusal --------------------------------------
  let regenNoticeText = "";
  for (const entry of [["Report", "/api/docs/save"], [undefined, "/api/docs/autosave"]]) {
    const page = makeDocsPage([{ status: 200, body: regenerated }, { status: 200, body: rebuilt }]);
    await schedule(page, "<p>unsupported table edit</p>", entry[0]);
    const shown = info(page.host, page.sandbox.GBOfficeOutcome.normalize(regenerated, { app: "docs" }));
    check(page.calls.length === 1 && page.calls[0].url === entry[1] &&
      parseBody(page.calls[0]).allow_regenerate === undefined,
      entry[1] + " regenerated refusal never auto-sends allow_regenerate");
    check(page.saveStatus.textContent === "Saved with a warning" &&
      shown.visible && shown.title === "Saved with a warning" &&
      shown.className.indexOf("is-warn") !== -1 &&
      shown.text.indexOf("The opened file was left untouched: report.docx") !== -1 &&
      shown.text.indexOf("Fidelity: editor model only") !== -1 &&
      shown.text.indexOf("Why: the file could not be rewritten without losing its formatting") !== -1 &&
      shown.text.indexOf("Changes that could not be preserved:") !== -1 &&
      shown.text.indexOf("Table 0 changed its style or formatting, which cannot be written back safely.") !== -1 &&
      shown.text.indexOf("Save a rebuilt copy") !== -1 &&
      shown.text.indexOf("unsupported table formatting will not be preserved") !== -1,
      entry[1] + " regenerated copy refusal shows untouched source, warning and explicit rebuild choice");
    check(shown.state.ok === true && shown.state.fidelity === "model_only" &&
      shown.state.reason === "doc_save_fidelity_refused" && !!shown.state.untouched &&
      page.sandbox.GBOfficeOutcome.isDegraded(shown.state), entry[1] + " regenerated refusal normalizes to degraded model_only");
    const action = shown.buttons.find(function (node) { return node.textContent === "Save a rebuilt copy"; });
    check(isReachableButton(action), entry[1] + " rebuilt-copy action is a reachable native button");
    if (action) action.click();
    await page.sandbox.flushDocSave("doc-1");
    check(page.calls.length === 2 && parseBody(page.calls[1]).allow_regenerate === true &&
      page.calls[1].url === entry[1],
      entry[1] + " explicit click sends allow_regenerate through the same save route");
    check(page.saveStatus.textContent === "Saved with a warning" &&
      textOf(page.host).indexOf("Fidelity: regenerated") !== -1 &&
      textOf(page.host).indexOf("Some formatting from the source may be lost.") !== -1,
      entry[1] + " explicit rebuilt copy reports regenerated warning, not clean Saved");
    if (!regenNoticeText) regenNoticeText = shown.text;
    else check(shown.text === regenNoticeText, "normal save and autosave render the same regenerated refusal notice");
  }
  const agentRegen = notices.show(agentWrap(regenerated));
  check(agentRegen.title === "Saved with a warning" &&
    agentRegen.text.indexOf("The opened file was left untouched: report.docx") !== -1 &&
    agentRegen.text.indexOf("Table 0 changed its style or formatting, which cannot be written back safely.") !== -1 &&
    agentRegen.state.ok === true && agentRegen.state.fidelity === "model_only" &&
    agentRegen.state.reason === "doc_save_fidelity_refused" && !!agentRegen.state.untouched,
    "agent-wrapped regenerated refusal renders the same notice and policy");
  const agentWrapCode = loopbackError("POST", "/api/docs/save", 422, { error: "The story edit could not be applied without losing structure", code: "docx_story_patch_refused" });
  check(agentWrapCode.indexOf("[docx_story_patch_refused]") !== -1,
    "agent loopback preserves typed refusal codes beyond conflicts/limits");
  // --- 5. large-save inspector renders shared fields ---------------------
  const shell = lNS.dialog.open();
  const fullButton = findNode(shell.body, function (n) { return n.tagName === "BUTTON" && n.textContent === "Save full body"; });
  const incrementalButton = findNode(shell.body, function (n) { return n.tagName === "BUTTON" && n.textContent === "Save changed blocks"; });
  const loadButton = findNode(shell.body, function (n) { return n.tagName === "BUTTON" && n.textContent === "Load fixture"; });
  const sizeSelect = findNode(shell.body, function (n) { return n.tagName === "SELECT"; });
  const etagInput = findNode(shell.body, function (n) { return n.tagName === "INPUT" && n.getAttribute("type") === "text"; });
  const failure = findNode(shell.body, function (n) { return n.className === "gb-large-failure"; });
  check(!!fullButton && !!incrementalButton && !!loadButton && !!sizeSelect && !!etagInput && !!failure,
    "large-save inspector exposes controls and outcome region");
  if (fullButton && incrementalButton && loadButton && sizeSelect && etagInput && failure) {
    incrementalButton.click();
    check(failure.getAttribute("data-outcome-code") === "" &&
      failure.getAttribute("data-outcome-reason") === "" &&
      failure.getAttribute("data-outcome-fidelity") === "model_only" &&
      failure.getAttribute("data-outcome-degraded") === "0" &&
      failure.className.indexOf("gb-large-failure-ok") !== -1,
      "large-save inspector success uses shared model_only outcome fields");
    sizeSelect.value = "20";
    loadButton.click();
    fullButton.click();
    check(failure.getAttribute("data-outcome-code") === "office_payload_too_large" &&
      failure.getAttribute("data-outcome-reason") === "resource_limit" &&
      failure.getAttribute("data-outcome-fidelity") === "not_written" &&
      failure.getAttribute("data-outcome-degraded") === "1" &&
      failure.className.indexOf("gb-large-failure-error") !== -1 &&
      textOf(failure).indexOf("Document too large for full save") !== -1 &&
      textOf(failure).indexOf("Saved") === -1,
      "large-save inspector 413 shows resource_limit recovery without Saved");
    etagInput.value = "v0";
    fullButton.click();
    check(failure.getAttribute("data-outcome-code") === "doc_save_conflict" &&
      failure.getAttribute("data-outcome-reason") === "source_conflict" &&
      failure.getAttribute("data-outcome-fidelity") === "not_written" &&
      failure.getAttribute("data-outcome-degraded") === "1" &&
      textOf(failure).indexOf("Stale save rejected") !== -1 &&
      textOf(failure).indexOf("Reload the latest Drive file or use Save a copy") !== -1 &&
      textOf(failure).indexOf("Saved") === -1,
      "large-save inspector conflict shows shared source_conflict recovery without Saved");
  }
  if (failures.length) {
    console.error("#4685 D07 convergence checks failed: " + failures.length + " (passed " + passed + ")");
    process.exit(1);
  }
  console.log("#4685 D07 convergence checks passed: " + passed);
})().catch(function (error) { console.error("FAIL runtime error: " + (error && error.stack ? error.stack : error)); process.exit(1); });
