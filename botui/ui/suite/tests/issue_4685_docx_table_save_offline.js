#!/usr/bin/env node
"use strict";

/*
 * #4685 — offline parity and narrow-pane regression for the Docs save UI.
 *
 * 1. Executable refusal-code parity: every `DocxPatchWarning::code()` emitted by
 *    the Rust patcher (the same JSON the agent loopback receives) is mapped by
 *    the shared outcome normaliser to catalogue keys present in all ten locale
 *    catalogs, and renders translated text instead of a raw machine code.
 * 2. 360px reachability: the save notice, rebuilt-copy action, status-bar
 *    failure actions and focus-visible styles wrap inside a 360px Docs pane
 *    (including the container query used by desktop split panes), and every
 *    action is a native, focusable button.
 * Run: node botui/ui/suite/tests/issue_4685_docx_table_save_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const ROOT = path.resolve(SUITE, "..", "..", "..");
const OUTCOME = path.join(SUITE, "js", "office-save-outcome.js");
const NOTICE = path.join(SUITE, "js", "office-save-notice.js");
const DOCS_SAVE = path.join(SUITE, "docs", "modules", "02_save.js");
const DOCS_CONFLICT = path.join(SUITE, "docs", "modules", "02a_save_conflict.js");
const DOCS_OFFER = path.join(SUITE, "docs", "modules", "02d_save_rebuild_offer.js");
const DOCS_LAYOUT = path.join(SUITE, "docs", "modules", "04_ui_a_layout.js");
const DOCS_MOBILE = path.join(SUITE, "docs", "docs-mobile.css");
const PATCH_RS = path.join(
  ROOT,
  "botserver",
  "crates",
  "botdocs",
  "src",
  "docx_patch",
  "mod.rs"
);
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

// --- 360px reachability: static CSS/action contracts ----------------------
const noticeSource = read(NOTICE);
const offerSource = read(DOCS_OFFER);
const layoutSource = read(DOCS_LAYOUT);
const conflictSource = read(DOCS_CONFLICT);
const saveSource = read(DOCS_SAVE);
const mobileCss = read(DOCS_MOBILE);

function sourceRule(source, selector) {
  const start = source.indexOf(selector + "{");
  if (start < 0) return "";
  const end = source.indexOf("}", start);
  return end < 0 ? "" : source.slice(start, end);
}

const noticeRule = sourceRule(noticeSource, ".gb-office-save");
const dismissRule = sourceRule(noticeSource, ".gb-office-save-dismiss");
const lineRule = sourceRule(noticeSource, ".gb-office-save-line");
check(
  !!noticeRule &&
    /min-width:0/.test(noticeRule) &&
    /max-width:100%/.test(noticeRule) &&
    /overflow-wrap:anywhere/.test(noticeRule),
  "the save notice box stays inside the pane and wraps long paths",
);
check(
  !!dismissRule &&
    /flex:0 0 auto/.test(dismissRule) &&
    noticeSource.indexOf(".gb-office-save-dismiss:focus-visible") !== -1,
  "the dismiss button keeps its width and has a visible keyboard focus ring",
);
check(
  !!lineRule &&
    /min-width:0/.test(lineRule) &&
    /overflow-wrap:anywhere/.test(lineRule),
  "notice lines wrap instead of widening a 360px pane",
);

const actionRowRule = sourceRule(offerSource, ".gb-office-save-actions");
const actionButtonRule = sourceRule(offerSource, ".gb-office-save-action");
check(
  !!actionRowRule &&
    /flex-wrap:wrap/.test(actionRowRule) &&
    /max-width:100%/.test(actionRowRule),
  "rebuilt-copy actions wrap inside a 360px pane",
);
check(
  !!actionButtonRule &&
    /max-width:100%/.test(actionButtonRule) &&
    /white-space:normal/.test(actionButtonRule) &&
    offerSource.indexOf(".gb-office-save-action:focus-visible") !== -1,
  "the rebuilt-copy button wraps its label and keeps a focus ring",
);
check(
  offerSource.indexOf('button.setAttribute("type", "button")') !== -1,
  "the rebuilt-copy action is a native button",
);

check(
  /\.save-status\[data-conflict\],\.save-status\[data-failure\][^"]*overflow-wrap:anywhere/.test(
    layoutSource
  ) &&
    /\.save-status\[data-failure\]\{[^"]*display:flex;flex-wrap:wrap/.test(layoutSource) &&
    /\.save-status-retry:focus-visible/.test(layoutSource),
  "failure retry/copy actions wrap at 360px and have a focus ring",
);
check(
  conflictSource.indexOf('el.setAttribute("data-failure", "1")') !== -1 &&
    conflictSource.indexOf('button.type = "button"') !== -1 &&
    saveSource.indexOf('el.removeAttribute("data-failure")') !== -1,
  "failure status opts into wrapping and is cleared by the next write",
);

const containerBlock = mobileCss.slice(
  mobileCss.indexOf("@container gb-office (max-width: 760px)"),
  mobileCss.indexOf("@media (prefers-reduced-motion")
);
check(
  mobileCss.indexOf("@container gb-office (max-width: 760px)") !== -1 &&
    /\.docs-status-bar\s*\{[^}]*flex-wrap:\s*wrap/.test(containerBlock) &&
    /#docs-app \.gb-office-save\s*\{[^}]*max-width:\s*100%/.test(containerBlock),
  "a 360px split pane (container query) wraps the status bar and save notice",
);

// --- DOM + module harness -------------------------------------------------
function Element(tag) {
  this.tagName = String(tag || "div").toUpperCase();
  this.nodeType = 1;
  this.children = [];
  this.attributes = {};
  this.listeners = {};
  this.className = "";
  this.textContent = "";
  this.hidden = false;
  this.id = "";
  this.isConnected = true;
  this.style = {};
  this.parentNode = null;
}
Element.prototype.setAttribute = function (name, value) {
  this.attributes[name] = String(value);
  if (name === "id") this.id = String(value);
};
Element.prototype.getAttribute = function (name) {
  return Object.prototype.hasOwnProperty.call(this.attributes, name)
    ? this.attributes[name]
    : null;
};
Element.prototype.removeAttribute = function (name) {
  delete this.attributes[name];
};
Element.prototype.appendChild = function (child) {
  child.parentNode = this;
  this.children.push(child);
  return child;
};
Element.prototype.removeChild = function (child) {
  const index = this.children.indexOf(child);
  if (index >= 0) this.children.splice(index, 1);
  return child;
};
Object.defineProperty(Element.prototype, "type", {
  get: function () {
    return this.attributes.type || "";
  },
  set: function (value) {
    this.attributes.type = String(value);
  },
});
Object.defineProperty(Element.prototype, "firstChild", {
  get: function () {
    return this.children[0] || null;
  },
});
Element.prototype.addEventListener = function (type, handler) {
  this.listeners[type] = this.listeners[type] || [];
  this.listeners[type].push(handler);
};
Element.prototype.click = function () {
  (this.listeners.click || []).forEach(function (handler) {
    handler();
  });
};
Element.prototype.querySelector = function () {
  return null;
};

function textOf(node) {
  if (!node) return "";
  let text = node.textContent || "";
  (node.children || []).forEach(function (child) {
    text += "\n" + textOf(child);
  });
  return text;
}

function buttonsOf(node, out) {
  const found = out || [];
  if (node && node.tagName === "BUTTON") found.push(node);
  ((node && node.children) || []).forEach(function (child) {
    buttonsOf(child, found);
  });
  return found;
}

function isReachableButton(node) {
  if (!node || node.tagName !== "BUTTON") return false;
  if (node.getAttribute("type") !== "button") return false;
  if (node.getAttribute("disabled") !== null) return false;
  if (node.getAttribute("aria-hidden") === "true") return false;
  if (node.getAttribute("tabindex") === "-1") return false;
  return !!((node.textContent || "").trim() || node.getAttribute("aria-label"));
}

// --- executable refusal-code parity --------------------------------------
const patchSource = read(PATCH_RS);
const warningBlock = patchSource.slice(
  patchSource.indexOf("impl DocxPatchWarning"),
  patchSource.indexOf("pub enum DocxPatchError")
);
const rustCodes = Array.from(
  warningBlock.matchAll(/=>\s*"([a-z0-9_]+)"/g),
  function (match) {
    return match[1];
  }
);
const expectedCodes = [
  "paragraph_count_drift",
  "unpatchable_paragraph",
  "package_unreadable",
  "table_style_change",
  "table_structure_change",
  "docx_source_read_failed",
  "docx_source_missing",
  "docx_preservation_conflict",
];
check(
  rustCodes.length === expectedCodes.length &&
    expectedCodes.every(function (code) {
      return rustCodes.indexOf(code) !== -1;
    }),
  "the offline parity test read every Rust DocxPatchWarning code"
);

const host = new Element("div");
host.id = "officeSaveStatus";
host.hidden = true;
const head = new Element("head");
const body = new Element("body");
const document = {
  head: head,
  body: body,
  getElementById: function (id) {
    return id === host.id ? host : null;
  },
  querySelectorAll: function () {
    return [];
  },
  createElement: function (tag) {
    return new Element(tag);
  },
};
const sandbox = { window: { gbT: null }, document: document, console: console };
sandbox.window.window = sandbox.window;
vm.createContext(sandbox);
vm.runInContext(read(OUTCOME), sandbox, { filename: "office-save-outcome.js" });
vm.runInContext(read(NOTICE), sandbox, { filename: "office-save-notice.js" });
vm.runInContext(read(DOCS_OFFER), sandbox, { filename: "02d_save_rebuild_offer.js" });
const outcome = sandbox.window.GBOfficeOutcome;
const notice = sandbox.window.GBOfficeSaveNotice;
const offer = sandbox.window.GBDocsRebuildOffer;

const warningParams = {
  paragraph_count_drift: { source: 2, model: 1 },
  unpatchable_paragraph: { paragraph: 2 },
  package_unreadable: { detail: "docx_archive_unreadable" },
  table_style_change: { table: 0 },
  table_structure_change: { table: 1 },
  docx_source_read_failed: { detail: "stored package read failed" },
  docx_source_missing: { detail: "stored package missing" },
  docx_preservation_conflict: { detail: "detached comment anchor" },
};

rustCodes.forEach(function (code) {
  const mapping = outcome.PATCH_WARNING_KEYS[code];
  check(
    !!mapping && Array.isArray(mapping) && typeof mapping[0] === "string",
    code + " is mapped by office-save-outcome"
  );
  const catalogKey = mapping ? mapping[0] : "";
  if (catalogKey) {
    LOCALES.forEach(function (locale) {
      const catalog = read(
        path.join(ROOT, "botlib", "locales", locale, "office-save.ftl")
      );
      check(
        catalog.indexOf(catalogKey + " = ") !== -1,
        locale + " catalog has " + catalogKey
      );
    });
  }

  const isTable = code === "table_style_change" || code === "table_structure_change";
  const warning = Object.assign({ code: code }, warningParams[code] || {});
  const response = {
    id: "doc-4685",
    success: true,
    // #2143 agent loopback adds navigation fields to the endpoint result.
    navigate: true,
    app: "docs",
    label: "Save document",
    deep_link: "app://docs?file=doc-4685",
    target: {
      bucket: "u.gbai",
      path: "docs/u/doc-4685.json",
      in_place: false,
    },
    fidelity: "model_only",
    fidelity_reason: isTable ? "doc_save_fidelity_refused" : "docx_patch_refused",
    untouched_source: {
      bucket: "u.gbai",
      path: "report.docx",
      in_place: false,
    },
    docx_patch: { preserved: 0, re_emitted: 0, warnings: [warning] },
    message: "Saved to docs/u/doc-4685.json (the opened file report.docx was left untouched)",
  };
  notice.show(response, { app: "docs" });
  const rendered = textOf(host);
  check(!host.hidden, code + " renders a visible refusal notice");
  check(
    host.className.indexOf("is-warn") !== -1,
    code + " is rendered as a warning, not a clean save"
  );
  check(
    rendered.indexOf(code) === -1,
    code + " never surfaces as a raw machine code"
  );
  check(
    rendered.indexOf("{") === -1,
    code + " interpolates every warning parameter"
  );
  check(
    rendered.indexOf("Changes that could not be preserved") !== -1,
    code + " appears under the preserved-changes heading"
  );

  // Every choice in the rendered notice must remain a native focusable button
  // inside a 360px pane.
  const controls = buttonsOf(host);
  check(
    controls.length >= 1 && controls.every(isReachableButton),
    code + " renders only reachable native buttons"
  );
});

// --- rebuilt-copy action: focus target + explicit click only --------------
let clicks = 0;
const refusalResponse = {
  id: "doc-4685",
  success: true,
  navigate: true,
  app: "docs",
  target: { bucket: "u.gbai", path: "docs/u/doc-4685.json", in_place: false },
  fidelity: "model_only",
  fidelity_reason: "doc_save_fidelity_refused",
  untouched_source: { bucket: "u.gbai", path: "report.docx", in_place: false },
  docx_patch: {
    preserved: 0,
    re_emitted: 0,
    warnings: [{ code: "table_structure_change", table: 0 }],
  },
};
notice.show(refusalResponse, { app: "docs" });
const actionButton = offer.render(refusalResponse, {
  key: "office-save-rebuild-copy-action",
  fallback: "Save a rebuilt copy",
  detailKey: "office-save-rebuild-copy-detail",
  detail:
    "The opened Drive file will be rebuilt from the editor text; unsupported table formatting will not be preserved.",
  onClick: function () {
    clicks += 1;
  },
});
check(isReachableButton(actionButton), "the rebuilt-copy control is a reachable native button");
check(
  actionButton && actionButton.parentNode && actionButton.parentNode.className === "gb-office-save-actions",
  "the rebuilt-copy control sits in the wrapping actions row"
);
check(clicks === 0, "rendering the rebuilt-copy offer never triggers a rebuild");
if (actionButton) actionButton.click();
check(clicks === 1, "clicking the rebuilt-copy button triggers exactly one rebuild request");
const allControls = buttonsOf(host);
check(
  allControls.length === 2 && allControls.every(isReachableButton),
  "dismiss and rebuilt-copy choices are both reachable in the 360px notice"
);
const dismissButton = allControls.find(function (node) {
  return node.className === "gb-office-save-dismiss";
});
check(
  !!dismissButton && (dismissButton.getAttribute("aria-label") || "").length > 0,
  "the dismiss choice exposes an accessible label"
);

// --- 360px failure status actions (retry + save a copy) -------------------
const statusEl = new Element("span");
statusEl.id = "saveStatus";
const saveDocument = {
  hidden: false,
  addEventListener: function () {},
  getElementById: function (id) {
    return id === "saveStatus" ? statusEl : null;
  },
  createElement: function (tag) {
    return new Element(tag);
  },
  querySelectorAll: function () {
    return [];
  },
};
const saveSandbox = {
  window: {
    addEventListener: function () {},
    gbDocsSaveBlob: function () {},
  },
  document: saveDocument,
  console: console,
  setTimeout: setTimeout,
  clearTimeout: clearTimeout,
  Blob: Blob,
  Map: Map,
  Promise: Promise,
  SAVE_ERR_COLOR: "#b91c1c",
  SAVE_OK_COLOR: "#15803d",
  docsT: function (key, fallback) {
    return fallback || key;
  },
  fetch: function () {
    return Promise.reject(new Error("unexpected fetch"));
  },
};
saveSandbox.window.window = saveSandbox.window;
vm.createContext(saveSandbox);
vm.runInContext(saveSource, saveSandbox, { filename: "02_save.js" });
vm.runInContext(conflictSource, saveSandbox, { filename: "02a_save_conflict.js" });

let retries = 0;
let copies = 0;
saveSandbox.setSaveFailureStatus("Save failed — draft kept locally", {
  retry: function () {
    retries += 1;
  },
  copy: function () {
    copies += 1;
  },
});
check(
  statusEl.getAttribute("data-failure") === "1" &&
    statusEl.getAttribute("data-conflict") === null,
  "a failed write marks the status bar for 360px wrapping"
);
const failureActions = buttonsOf(statusEl);
check(
  failureActions.length === 2 && failureActions.every(isReachableButton),
  "retry and save-a-copy are reachable native buttons"
);
failureActions.forEach(function (button) {
  button.click();
});
check(retries === 1 && copies === 1, "both failure recovery choices remain clickable");
saveSandbox.setSaveStatus("All changes saved", false);
check(
  statusEl.getAttribute("data-failure") === null,
  "the next clean status clears the failure wrapping state"
);
check(
  layoutSource.indexOf(".save-status-retry:focus-visible") !== -1 &&
    layoutSource.indexOf(".save-status[data-failure]") !== -1,
  "failure actions use the wrapping and focus-visible styles",
);

if (failures.length) {
  console.error(
    "#4685 offline checks failed: " + failures.length + " (passed " + passed + ")"
  );
  process.exit(1);
}
console.log("#4685 offline checks passed: " + passed);
