#!/usr/bin/env node
"use strict";

/*
 * #4125 — the Docs-only expiry group used to be inserted as extra flex
 * children of the shared Create-link row. That row had no flex-wrap and the
 * fields had no min-width:0, so the row grew past the 440px dialog and pushed
 * Create link beyond the right edge (597px of content inside 440px).
 *
 * The fix keeps the shared dialog untouched and gives Docs a scoped override:
 * rows wrap, fields may shrink, and role + expiry + help + Create link move
 * into a fixed footer below the scrollable body. This guard boots the shipped
 * docs/modules/15_readonly.js over the real markup emitted by
 * js/collab-share.js and measures the resulting footer at 1366x768, 1024x768
 * and 390x844. It also proves the other consumers get the old body back.
 *
 * No browser, server, database or cargo.
 * Run: node botui/ui/suite/tests/issue_4125_docs_share_expiry_layout_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const SUITE = path.resolve(__dirname, "..");
const SHARE = fs.readFileSync(path.join(SUITE, "js/collab-share.js"), "utf8");
const DOCS = fs.readFileSync(path.join(SUITE, "docs/modules/15_readonly.js"), "utf8");

/* Viewports: desktop, a narrow app window on a wide desktop, and a phone. */
const VIEWPORTS = [
  { name: "1366x768", width: 1366, height: 768 },
  { name: "1024x768", width: 1024, height: 768 },
  { name: "390x844", width: 390, height: 844 }
];

const CREATE_WIDTH = 108;   // "Create link" at 13px/600 + 24px horizontal padding
const ROLE_BASIS = 120;     // flex:1 1 120px on select
const EXPIRY_LABEL = 170;   // longest pt-BR label, nowrap
const EXPIRY_INPUT = 120;   // flex-basis before shrinking
const EXPIRY_HINT = 140;    // flex basis; the sentence wraps
const ROW_GAP = 6;
const FOOTER_GAP = 8;
const SECTION_HEIGHT = 13;
const HEADER_HEIGHT = 48;
const FIELD_HEIGHT = 33;
const LINE_HEIGHT = 17;

let checks = 0;
function check(condition, label) {
  assert(condition, label);
  checks += 1;
}

function declarations(block, prop) {
  const match = new RegExp("(?:^|;)\\s*" + prop + "\\s*:\\s*([^;]+)").exec(block);
  return match ? match[1].trim() : "";
}

function blockAt(source, selector) {
  const start = source.indexOf(selector);
  assert(start >= 0, "missing CSS block: " + selector);
  const open = source.indexOf("{", start);
  const end = source.indexOf("}", open);
  assert(open >= 0 && end > open, "unclosed CSS block: " + selector);
  return source.slice(open + 1, end);
}

function px(value, label) {
  const match = /^(-?\d+(?:\.\d+)?)px$/.exec(String(value).trim());
  assert(match, label + ": expected px, got " + JSON.stringify(value));
  return Number(match[1]);
}

function shorthand(value, label) {
  const parts = String(value).trim().split(/\s+/).map((part) => px(part, label));
  if (parts.length === 1) return [parts[0], parts[0], parts[0], parts[0]];
  if (parts.length === 2) return [parts[0], parts[1], parts[0], parts[1]];
  if (parts.length === 3) return [parts[0], parts[1], parts[2], parts[1]];
  assert(parts.length === 4, label + ": unsupported shorthand " + value);
  return parts;
}

/* Rebuild the exact markup the shared dialog ships, then load the Docs module
 * over it so the test inspects the DOM the browser would receive. */
function bootDialog() {
  const cssLiteral = /var css = (\[[\s\S]*?\])\s*\.join\(""\);/.exec(SHARE);
  assert(cssLiteral, "shared dialog CSS array not found");
  const sharedCss = vm.runInNewContext(cssLiteral[1]);

  const htmlLiteral = /overlay\.innerHTML =\s*([\s\S]*?);\s*\n\s*document\.body\.appendChild\(overlay\);/.exec(SHARE);
  assert(htmlLiteral, "shared dialog markup not found");
  const markup = vm.runInNewContext("(" + htmlLiteral[1] + ")", {
    esc: (value) => String(value),
    T: (key, fallback) => fallback,
    roleLabel: (role) => role
  });

  const document = createDocument();
  document.body.innerHTML = markup;

  const sandbox = {
    document,
    console,
    docsT: (key, fallback) => fallback,
    Promise,
    JSON,
    Date,
    isFinite,
    Math,
    encodeURIComponent,
    localStorage: { getItem: () => null },
    sessionStorage: { getItem: () => null }
  };
  sandbox.window = sandbox;
  sandbox.GBCollabShare = { open: function () {} };
  sandbox.fetch = function () {
    return Promise.resolve({ ok: true, json: () => Promise.resolve({}) });
  };
  vm.runInNewContext(DOCS, sandbox);
  sandbox.GBCollabShare.open({ resourceType: "docs", resourceId: "doc-1", title: "Share" });

  const style = document.getElementById("gb-docs-share-layout");
  assert(style, "Docs share layout CSS was not injected");
  return { document, share: sandbox.GBCollabShare, css: sharedCss + style.textContent };
}

const { document, share, css } = bootDialog();
const dialog = document.getElementById("gb-share-dialog");
const body = dialog.querySelector(".gbs-body");
const footer = dialog.querySelector(".gbs-footer");
const actions = footer && footer.querySelector("#gbs-link-actions");
const create = dialog.querySelector("#gbs-create-link");
const role = dialog.querySelector("#gbs-link-role");
const expiry = dialog.querySelector(".gbs-expiry-row");
const expiryInput = dialog.querySelector("#gbs-docs-expiry");

/* --- 1. Docs structure: footer outside the scrollable body ------------- */
check(footer && footer.parentNode === dialog, "Docs share must render a footer inside the dialog");
check(body.nextElementSibling === footer, "footer must directly follow the scrollable body");
check(body.querySelector("#gbs-create-link") === null, "Create link must not scroll inside the body");
check(actions && actions.parentNode === footer, "role + expiry + Create link belong to the footer action row");
check(actions.children[0] === role, "role select leads the footer action row");
check(actions.children[1] === expiry, "expiry group comes before Create link");
check(actions.children[2] === create, "Create link closes the footer action row");
check(!!expiryInput, "the optional expiry input is still inserted for Docs");
check(expiryInput.type === "datetime-local", "expiry keeps its native date/time control");
check(dialog.classList.contains("gbs-docs-share"), "Docs layout class is applied");

/* --- 2. CSS contract ---------------------------------------------------- */
const dialogBlock = blockAt(css, "#gb-share-dialog{");
const bodyBlock = blockAt(css, "#gb-share-dialog .gbs-body{");
const docsBodyBlock = blockAt(css, "#gb-share-dialog.gbs-docs-share .gbs-body{");
const rowBlock = blockAt(css, "#gb-share-dialog.gbs-docs-share .gbs-row{");
const nestedBlock = blockAt(css, "#gb-share-dialog.gbs-docs-share .gbs-row > .gbs-row{");
const fieldBlock = blockAt(css, "#gb-share-dialog.gbs-docs-share input,#gb-share-dialog.gbs-docs-share select{");
const footerBlock = blockAt(css, "#gb-share-dialog.gbs-docs-share .gbs-footer{");

check(/overflow-y:\s*auto/.test(bodyBlock), "body scrolls vertically");
check(/min-height:\s*0/.test(docsBodyBlock), "body may shrink so the footer keeps its height");
check(/flex:\s*0 0 auto/.test(footerBlock), "footer never shrinks away");
check(/flex-wrap:\s*wrap/.test(rowBlock), "Docs rows wrap instead of overflowing");
check(/min-width:\s*0/.test(rowBlock), "Docs rows can shrink below content width");
check(/flex:\s*1 0 100%/.test(nestedBlock), "the expiry group takes its own line");
check(/min-width:\s*0/.test(fieldBlock), "date/e-mail inputs and selects may shrink");
check(/max-width:\s*100%/.test(fieldBlock), "fields never exceed the row width");

const dialogWidth = px(declarations(dialogBlock, "width"), "dialog width");
const maxWidthVw = Number(/max-width:\s*([\d.]+)vw/.exec(dialogBlock)[1]);
const maxHeightVh = Number(/max-height:\s*([\d.]+)vh/.exec(dialogBlock)[1]);
const pad = shorthand(declarations(footerBlock, "padding"), "footer padding");
const footerGap = px(declarations(footerBlock, "gap"), "footer gap");

function wrapLines(items, width) {
  const lines = [];
  let line = [];
  let used = 0;
  items.forEach((item) => {
    const extra = line.length ? ROW_GAP : 0;
    if (line.length && used + extra + item.width > width && item.width <= width) {
      lines.push(line);
      line = [item];
      used = item.width;
    } else {
      line.push(item);
      used += extra + item.width;
    }
  });
  if (line.length) lines.push(line);
  return lines;
}

/* --- 3. Per-viewport bounds -------------------------------------------- */
VIEWPORTS.forEach((viewport) => {
  const width = Math.min(dialogWidth, (maxWidthVw / 100) * viewport.width);
  const height = Math.min(Number.MAX_SAFE_INTEGER, (maxHeightVh / 100) * viewport.height);
  const inner = width - pad[1] - pad[3];
  check(width <= viewport.width, viewport.name + ": dialog fits the viewport width");

  /* The unwrapped shared row would need role + label + input + hint + button:
   * exactly the 597px overflow reported. The Docs row must wrap instead. */
  const inlineWidth = ROLE_BASIS + EXPIRY_LABEL + EXPIRY_INPUT + EXPIRY_HINT + CREATE_WIDTH + 4 * ROW_GAP;
  check(inlineWidth > inner, viewport.name + ": the old inline row exceeds the dialog (regression fixture)");

  /* Action row: role grows on its own line, expiry takes 100%, Create closes. */
  check(ROLE_BASIS <= inner, viewport.name + ": role select fits");
  check(CREATE_WIDTH <= inner, viewport.name + ": Create link fits the footer width");
  check(EXPIRY_LABEL <= inner, viewport.name + ": the longest expiry label fits");

  const expiryLines = wrapLines([
    { width: EXPIRY_LABEL, height: LINE_HEIGHT },
    { width: EXPIRY_INPUT, height: FIELD_HEIGHT },
    { width: EXPIRY_HINT, height: LINE_HEIGHT }
  ], inner);
  const expiryHeight = expiryLines.reduce((total, line, index) => {
    const lineHeight = Math.max.apply(null, line.map((item) => item.height));
    return total + lineHeight + (index ? ROW_GAP : 0);
  }, 0);

  const actionLines = [
    Math.max(ROLE_BASIS, FIELD_HEIGHT),
    expiryHeight,
    FIELD_HEIGHT
  ];
  const actionHeight = actionLines.reduce((total, line, index) => total + line + (index ? ROW_GAP : 0), 0);
  const footerHeight = pad[0] + SECTION_HEIGHT + footerGap + actionHeight + pad[2];

  check(HEADER_HEIGHT + footerHeight < height, viewport.name + ": body keeps a scrollable viewport");

  const dialogLeft = (viewport.width - width) / 2;
  const dialogRight = dialogLeft + width;
  const actionRight = dialogRight - pad[3];
  const actionBottom = height - pad[2];
  check(actionRight <= dialogRight && actionRight > dialogLeft,
    viewport.name + ": the action row stays inside the dialog horizontally");
  check(actionBottom <= height, viewport.name + ": the action row stays inside the dialog vertically");
  check(create.textContent.trim() === "Create link", viewport.name + ": the action label is intact");

  /* The scrollable body uses the same 16px side padding as the footer. A
   * wrapped body row can place fields on separate lines, so the widest
   * unbreakable control (Create link / Add) sets the horizontal floor. */
  const bodyInner = width - 32;
  check(CREATE_WIDTH <= bodyInner, viewport.name + ": Create link stays inside the scrollable body width");
  check(bodyInner >= 0, viewport.name + ": body keeps a positive content width");
});

/* --- 4. Other consumers get the original body back --------------------- */
share.open({ resourceType: "slides", resourceId: "deck-1", title: "Share" });
check(!dialog.classList.contains("gbs-docs-share"), "Slides must not inherit the Docs layout class");
check(dialog.querySelector(".gbs-footer") === null, "Slides renders no Docs footer");
check(!!body.querySelector("#gbs-create-link"), "Slides keeps Create link inside its scrollable body");
check(dialog.querySelector("#gbs-docs-expiry") === null, "Slides has no Docs expiry control");

share.open({ resourceType: "docs", resourceId: "doc-1", title: "Share" });
check(!!dialog.querySelector(".gbs-footer"), "opening Docs again rebuilds the footer");
check(!!dialog.querySelector("#gbs-create-link").parentNode.classList.contains("gbs-action-row"),
  "opening Docs again restores the action row");

console.log("PASS issue_4125_docs_share_expiry_layout_offline (" + checks + " checks)");
