"use strict";

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { Element, textOf, buttonsOf } = require("./issue_4685_save_dom_harness");

const SUITE = path.resolve(__dirname, "..");
const mod = function (name) { return path.join(SUITE, "docs", "modules", name); };
const FILES = {
  draft: path.join(SUITE, "js", "offline-draft.js"),
  outcome: path.join(SUITE, "js", "office-save-outcome.js"),
  notice: path.join(SUITE, "js", "office-save-notice.js"),
  merge: path.join(SUITE, "docs", "docs-conflict-merge.js"),
  guard: path.join(SUITE, "docs", "docs-conflict-guard.js"),
  save: mod("02_save.js"),
  conflict: mod("02a_save_conflict.js"),
  offer: mod("02d_save_rebuild_offer.js"),
  exportCsv: path.join(SUITE, "js", "modules-export", "01_csv_json_html_pdf.js"),
  exportXlsx: path.join(SUITE, "js", "modules-export", "02_xlsx.js"),
  exportDocs: path.join(SUITE, "js", "modules-export", "04_docx_pptx_md.js"),
};

function read(abs) { return fs.readFileSync(abs, "utf8"); }
function translate(key, fallback, params) {
  let text = fallback == null ? key : String(fallback);
  if (params) {
    Object.keys(params).forEach(function (name) {
      text = text.split("{" + name + "}").join(String(params[name]))
        .split("{ $" + name + " }").join(String(params[name]));
    });
  }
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
    key: function (index) { return Object.keys(data)[index] || null; },
    getItem: function (key) {
      return Object.prototype.hasOwnProperty.call(data, key) ? data[key] : null;
    },
    setItem: function (key, value) { data[key] = String(value); },
    removeItem: function (key) { delete data[key]; },
  };
}
function parseBody(call) {
  try { return JSON.parse(call.options.body || "{}"); } catch (_) { return {}; }
}
function makeDocument(map) {
  const head = new Element("head");
  const body = new Element("body");
  const ids = Object.assign(Object.create(null), map || {});
  const document = {
    head: head, body: body, hidden: false, activeElement: null,
    getElementById: function (id) { return ids[id] || null; },
    querySelector: function () { return null; },
    querySelectorAll: function () { return []; },
    createElement: function (tag) { return new Element(tag); },
    addEventListener: function () {}, removeEventListener: function () {},
  };
  Object.keys(ids).forEach(function (id) {
    if (ids[id] && ids[id].parentNode == null && id !== "saveStatus") body.appendChild(ids[id]);
  });
  return document;
}
function load(sandbox, file) {
  vm.runInContext(read(file), sandbox, { filename: path.basename(file) });
}
function makeNotice() {
  const host = new Element("div");
  host.id = "officeSaveStatus";
  host.hidden = true;
  const base = makeDocument({ officeSaveStatus: host });
  const document = Object.assign({}, base, {
    getElementById: function (id) { return id === "officeSaveStatus" ? host : null; },
  });
  const sandbox = {
    console: console, Promise: Promise, Date: Date, Math: Math, JSON: JSON,
    Map: Map, Blob: Blob, document: document, docsT: translate, gbT: translate,
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  [FILES.outcome, FILES.notice].forEach(function (file) { load(sandbox, file); });
  return {
    sandbox: sandbox, host: host,
    show: function (response) {
      host.removeAttribute("data-gb-office-signature");
      const state = sandbox.GBOfficeSaveNotice.show(response, { app: "docs" });
      return {
        state: state, visible: !host.hidden, title: titleOf(host),
        className: host.className, text: textOf(host), buttons: buttonsOf(host),
      };
    },
  };
}
function makeDocsPage(options) {
  const opts = options || {};
  const responses = opts.responses || [];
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
  const storage = makeStorage();
  storage.setItem("gb-local-identity", "user-1/workspace-a");
  const calls = [];
  const sandbox = {
    console: console, Promise: Promise, Date: Date, Math: Math, JSON: JSON,
    Map: Map, Blob: Blob, TextEncoder: TextEncoder, localStorage: storage,
    navigator: { onLine: true },
    setTimeout: function () { return 1; }, clearTimeout: function () {},
    addEventListener: function () {}, removeEventListener: function () {},
    docsT: translate, gbT: translate,
    SAVE_ERR_COLOR: "#b91c1c", SAVE_OK_COLOR: "#15803d", SAVE_DEBOUNCE_MS: 1500,
    docsSanitizeDocHtml: function (html) { return String(html == null ? "" : html); },
    getActiveArticle: function () { return article; },
    docsEnsureArticleDocId: function (target) {
      return target && target.dataset ? target.dataset.docId || "" : "";
    },
    docsIsReadOnly: function () { return false; },
    docsServerTitle: function () { return undefined; },
    docsApplyDocumentTitle: function () {},
    updatePageCount: function () {},
    fetch: function (url, requestOptions) {
      calls.push({ url: url, options: requestOptions || {} });
      const spec = responses[Math.min(calls.length - 1, responses.length - 1)] ||
        { status: 500, body: {} };
      return Promise.resolve({
        status: spec.status,
        ok: spec.status >= 200 && spec.status < 300,
        json: function () { return Promise.resolve(spec.body || {}); },
      });
    },
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  sandbox.document = makeDocument({
    saveStatus: saveStatus, officeSaveStatus: host, docTitle: docTitle,
  });
  vm.createContext(sandbox);
  const files = [FILES.draft, FILES.outcome, FILES.notice, FILES.offer,
    FILES.exportCsv, FILES.exportXlsx, FILES.exportDocs];
  if (opts.guard) files.push(FILES.merge, FILES.guard);
  files.push(FILES.conflict, FILES.save);
  files.forEach(function (file) { load(sandbox, file); });
  if (opts.guard) {
    sandbox.DocsConflictGuard.adopt(article, { id: "doc-1", version: opts.version || 1 });
  }
  return {
    sandbox: sandbox, document: sandbox.document, article: article,
    saveStatus: saveStatus, host: host, calls: calls, storage: storage,
  };
}
function schedule(page, body, title) {
  page.article.innerHTML = body;
  if (title === undefined) page.sandbox.scheduleSave("doc-1", body);
  else page.sandbox.scheduleSave("doc-1", body, title);
  return page.sandbox.flushDocSave("doc-1");
}
function noticeInfo(page) {
  return {
    visible: !page.host.hidden, title: titleOf(page.host),
    className: page.host.className, text: textOf(page.host),
    buttons: buttonsOf(page.host),
  };
}
function inPlaceResponse(version, nextVersion) {
  return {
    id: "doc-1", success: true,
    target: { bucket: "u.gbai", path: "docs/u/doc-1.json", in_place: true },
    previous_version: String(version), new_version: String(nextVersion),
    fidelity: "in_place", message: "Saved to docs/u/doc-1.json",
  };
}

module.exports = {
  FILES: FILES, read: read, translate: translate, findNode: findNode,
  textOf: textOf, buttonsOf: buttonsOf, parseBody: parseBody,
  makeNotice: makeNotice, makeDocsPage: makeDocsPage, schedule: schedule,
  noticeInfo: noticeInfo, inPlaceResponse: inPlaceResponse,
};
