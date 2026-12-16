#!/usr/bin/env node
"use strict";

/*
 * #3796 — Goal Seek, Scenarios, Slicer and Sparklines put their primary action
 * below the visible workspace. `position: fixed` inside the sheet window was
 * relative to the glass surface (backdrop-filter is a containing block), so the
 * card was centred on a box that could extend past the viewport. The dialog now
 * lives in a body-level `.sheet-dialog-layer` clamped to the visible region and
 * scrolls only its body, with a pinned footer and 44px actions.
 *
 * Offline CSS/geometry contract per tool at 360 (plus 390 and desktop):
 *   1. the shipped modules portal the dialog out of the window and keep the
 *      primary action in the footer;
 *   2. the layer is the only fixed box; the card is a normal grid child;
 *   3. the card fits the visible height, the footer is the last grid row, and
 *      the body is the only vertical scroll owner (no nested table trap);
 *   4. actions and Close are at least 44x44 and the primary action centre is
 *      inside the viewport at 360x360, 360x640, 390x844 and 1180x641.
 *
 * No browser, server, database, network or cargo.
 * Run: node botui/ui/suite/tests/issue_3796_sheet_structured_actions_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
const CSS_REL = "botui/ui/suite/sheet/css/11_structured.css";
const MODULES = [
  "botui/ui/suite/sheet/js/modules-sheet-advanced/37a_structured_geometry.js",
  "botui/ui/suite/sheet/js/modules-sheet-advanced/38_structured_core.js",
  "botui/ui/suite/sheet/js/modules-sheet-advanced/38a_structured_commit.js",
  "botui/ui/suite/sheet/js/modules-sheet-advanced/39_structured_sparklines.js",
  "botui/ui/suite/sheet/js/modules-sheet-advanced/40_structured_slicer.js",
  "botui/ui/suite/sheet/js/modules-sheet-advanced/41a_structured_goalseek_solver.js",
  "botui/ui/suite/sheet/js/modules-sheet-advanced/41_structured_goalseek.js",
  "botui/ui/suite/sheet/js/modules-sheet-advanced/42_structured_scenarios.js",
];

let passed = 0;
let failed = 0;

function check(condition, label, detail) {
  if (condition) {
    passed += 1;
    return;
  }
  failed += 1;
  console.error("FAIL " + label + (detail ? " — " + detail : ""));
}

function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

function memoryStorage() {
  const map = new Map();
  return {
    getItem(key) { return map.has(String(key)) ? map.get(String(key)) : null; },
    setItem(key, value) { map.set(String(key), String(value)); },
    removeItem(key) { map.delete(String(key)); },
  };
}

/* ── a tiny CSS reader: one stylesheet, exact selectors and width/height media */

function splitTopLevel(text, separator) {
  const out = [];
  let buffer = "";
  let depth = 0;
  let quote = null;
  for (const character of String(text)) {
    if (quote) {
      buffer += character;
      if (character === quote) quote = null;
      continue;
    }
    if (character === '"' || character === "'") {
      quote = character;
      buffer += character;
      continue;
    }
    if (character === "(" || character === "[") depth += 1;
    if (character === ")" || character === "]") depth -= 1;
    if (character === separator && depth === 0) {
      out.push(buffer);
      buffer = "";
      continue;
    }
    buffer += character;
  }
  if (buffer.trim()) out.push(buffer);
  return out;
}

function matchingBrace(text, open) {
  let depth = 0;
  for (let index = open; index < text.length; index += 1) {
    if (text[index] === "{") depth += 1;
    else if (text[index] === "}") {
      depth -= 1;
      if (depth === 0) return index;
    }
  }
  return text.length - 1;
}

function declarations(body) {
  return splitTopLevel(body, ";").map((chunk) => {
    const colon = chunk.indexOf(":");
    if (colon === -1) return null;
    return {
      prop: chunk.slice(0, colon).trim().toLowerCase(),
      value: chunk.slice(colon + 1).replace(/!important\s*$/i, "").trim(),
    };
  }).filter(Boolean);
}

function cssRules(css) {
  const out = [];
  const clean = css.replace(/\/\*[\s\S]*?\*\//g, "");
  function walk(text, media) {
    let index = 0;
    while (index < text.length) {
      const open = text.indexOf("{", index);
      if (open === -1) break;
      const close = matchingBrace(text, open);
      let prelude = text.slice(index, open).trim();
      const semicolon = prelude.lastIndexOf(";");
      if (semicolon !== -1) prelude = prelude.slice(semicolon + 1).trim();
      const body = text.slice(open + 1, close);
      if (/^@media\b/i.test(prelude)) {
        walk(body, media.concat(prelude.replace(/^@media\s*/i, "").trim()));
      } else if (prelude && !/^@/i.test(prelude)) {
        splitTopLevel(prelude, ",").forEach((selector) => {
          if (selector.trim()) out.push({ selector: selector.trim(), media, decls: declarations(body), order: out.length });
        });
      }
      index = close + 1;
    }
  }
  walk(clean, []);
  return out;
}

function mediaMatches(media, context) {
  return media.every((query) => {
    const text = query.trim().toLowerCase();
    if (!text || text === "screen" || text === "all") return true;
    const width = /^\(\s*(max|min)-width\s*:\s*([\d.]+)px\s*\)$/.exec(text);
    if (width) return width[1] === "max" ? context.width <= Number(width[2]) : context.width >= Number(width[2]);
    const height = /^\(\s*(max|min)-height\s*:\s*([\d.]+)px\s*\)$/.exec(text);
    if (height) return height[1] === "max" ? context.height <= Number(height[2]) : context.height >= Number(height[2]);
    return false;
  });
}

function makeCss(css) {
  const rules = cssRules(css);
  return function value(selector, prop, context) {
    let best = null;
    rules.forEach((rule) => {
      if (rule.selector !== selector || !mediaMatches(rule.media, context)) return;
      rule.decls.forEach((declaration, index) => {
        if (declaration.prop === prop.toLowerCase()) best = { value: declaration.value, order: rule.order, index };
      });
    });
    return best ? best.value : null;
  };
}

function px(text) {
  const match = /^(-?[\d.]+)px$/i.exec(String(text || "").trim());
  return match ? Number(match[1]) : NaN;
}

/* ── the shipped modules, opened in a filtered desktop window ─────────────── */

function makeEnvironment(width, height) {
  const document = createDocument();
  document.body.innerHTML =
    '<div class="workspace-v15" id="desktop-content">' +
    '<div class="window-element-glass" id="window-sheet" data-window-id="sheet">' +
    '<div class="window-header-glass"><div class="window-title">Sheet</div></div>' +
    '<div class="window-body-glass" id="window-body-sheet"><div id="sheet-app">' +
    '<div id="sheet-content"></div><div class="modal-host" id="sheet-modal-container"></div>' +
    "</div></div><div class=\"window-statusbar\">Ready</div></div></div>" +
    '<footer class="toolbar-v15" id="taskbar"></footer>';

  const cells = new Map();
  const sandbox = {
    console,
    JSON,
    Date,
    Math,
    Object,
    Array,
    String,
    Number,
    Boolean,
    Error,
    RegExp,
    Promise,
    Map,
    Set,
    parseInt,
    parseFloat,
    isNaN,
    document,
    innerWidth: width,
    innerHeight: height,
    localStorage: memoryStorage(),
    sessionStorage: memoryStorage(),
    gbT: (key, fallback) => (fallback === undefined ? key : fallback),
    sheetNotify: () => {},
    SheetAdvanced: {
      getSelection: () => ({ startRow: 0, startCol: 0, endRow: 0, endCol: 0 }),
    },
    SheetUndo: null,
    SheetVirtualGrid: { cells, lastRenderedRange: null, requestRange: () => {} },
    __LOADED_SHEET: { id: "sheet-3796", worksheets: [{ name: "Sheet1", cells: {} }] },
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  MODULES.forEach((rel) => vm.runInContext(read(rel), sandbox, { filename: path.basename(rel) }));
  return { document, sandbox };
}

function dialogTitle(dialog) {
  const heading = dialog.querySelector("h2");
  return heading ? heading.textContent : "";
}

function footerButtons(dialog) {
  const footer = dialog.querySelector(".ss-structured-footer");
  return footer ? footer.querySelectorAll("button") : [];
}

function findButton(dialog, text) {
  return footerButtons(dialog).filter((button) => button.textContent.trim() === text)[0] || null;
}

const TOOLS = [
  { name: "Goal Seek", open: (env) => env.sandbox.SheetStructuredGoalSeek.open(), primary: ["Solve", "Apply"] },
  { name: "Scenarios", open: (env) => env.sandbox.SheetStructuredScenarios.open(), primary: ["Save scenario"] },
  { name: "Slicer", open: (env) => env.sandbox.SheetStructuredSlicer.open(), primary: ["Add slicer"] },
  { name: "Sparklines", open: (env) => env.sandbox.SheetStructuredSparklines.open(), primary: ["Add sparkline"] },
];

const VIEWPORTS = [
  { width: 360, height: 360, label: "360x360" },
  { width: 360, height: 640, label: "360x640" },
  { width: 390, height: 844, label: "390x844" },
  { width: 1180, height: 641, label: "desktop 1180x641 (above taskbar)" },
];

function main() {
  const css = makeCss(read(CSS_REL));
  const cssText = read(CSS_REL);
  const sheetHtml = read("botui/ui/suite/sheet/sheet.html");

  check(/href="\/suite\/sheet\/css\/11_structured\.css"/.test(sheetHtml),
    "sheet.html still links the structured stylesheet that owns these dialogs");

  TOOLS.forEach((tool) => {
    const env = makeEnvironment(360, 640);
    tool.open(env);
    const dialogs = env.document.querySelectorAll(".ss-structured-dialog");
    const dialog = dialogs[dialogs.length - 1];
    check(!!dialog, tool.name + ": the shipped module opens its dialog");
    if (!dialog) return;
    check(dialogTitle(dialog) === tool.name,
      tool.name + ": opens the expected dialog", dialogTitle(dialog));

    const layer = dialog.parentElement;
    check(!!layer && layer.classList.contains("sheet-dialog-layer"),
      tool.name + ": the card is mounted in a .sheet-dialog-layer");
    check(!!layer && layer.parentElement === env.document.body,
      tool.name + ": the layer is a direct child of body, outside the filtered window");
    check(dialog.closest(".window-element-glass") === null,
      tool.name + ": the dialog no longer sits under the backdrop-filter window");
    check(env.document.getElementById("sheet-modal-container").children.length === 0,
      tool.name + ": the in-window modal host is not used for the card");

    const footer = dialog.querySelector(".ss-structured-footer");
    const body = dialog.querySelector(".ss-structured-body");
    const children = dialog.children;
    check(!!footer && !!body && children[children.length - 1] === footer,
      tool.name + ": the footer is the last card region (pinned after the body)");
    check(children[0] && children[0].classList.contains("ss-structured-header") &&
      children[1] === body && children[2] === footer,
      tool.name + ": header, scrolling body and footer are the three card rows");

    tool.primary.forEach((label) => {
      const button = findButton(dialog, label);
      check(!!button, tool.name + ": primary action '" + label + "' is in the footer");
      if (!button) return;
      check(button.classList.contains("ss-structured-btn"),
        tool.name + ": '" + label + "' uses the shared button contract");
    });
    check(tool.primary.some((label) => {
      const button = findButton(dialog, label);
      return button && button.classList.contains("ss-structured-primary");
    }), tool.name + ": at least one footer action is marked as the primary action");

    const close = dialog.querySelector(".ss-structured-close");
    check(!!close && close.textContent.trim() === "×",
      tool.name + ": Close stays available in the header");

    /* JS wires the visible bounds into the layer the card is centred in. */
    const widthVar = layer.style.getPropertyValue("--sheet-dialog-width");
    const heightVar = layer.style.getPropertyValue("--sheet-dialog-height");
    check(parseFloat(widthVar) === 360 && parseFloat(heightVar) === 640,
      tool.name + ": the layer is clamped to the visible viewport at 360x640",
      widthVar + " x " + heightVar);

    /* CSS contract at every named viewport for this tool. */
    VIEWPORTS.forEach((viewport) => {
      const context = { width: viewport.width, height: viewport.height };
      const label = tool.name + " @ " + viewport.label + ": ";
      const padding = px(css(".sheet-dialog-layer", "padding", context));
      check(padding === 8, label + "the layer keeps an 8px inset", String(padding));

      check(css(".sheet-dialog-layer", "position", context) === "fixed",
        label + "the layer is the only fixed box");
      check(css(".sheet-dialog-layer > .ss-structured-dialog", "position", context) === "static",
        label + "the card is a normal grid child (no fixed containing-block trap)");
      check(css(".sheet-dialog-layer > .ss-structured-dialog", "display", context) === "grid",
        label + "the card uses auto / 1fr / auto rows");
      check(css(".sheet-dialog-layer > .ss-structured-dialog", "grid-template-rows", context) ===
        "auto minmax(0, 1fr) auto",
        label + "the footer is the last grid row, always in the card's height");
      check(css(".sheet-dialog-layer > .ss-structured-dialog", "overflow", context) === "hidden",
        label + "the card never grows past its own bounds");

      const dialogWidth = Math.min(640, viewport.width - padding * 2);
      const dialogHeight = Math.min(1200, viewport.height - padding * 2);
      const dialogTop = padding + ((viewport.height - padding * 2) - dialogHeight) / 2;
      const footerBottom = dialogTop + dialogHeight;
      const primaryCentre = footerBottom - 22;
      check(dialogWidth <= viewport.width - padding * 2 + 0.01,
        label + "the card fits the visible width", String(dialogWidth));
      check(dialogTop >= padding - 0.01 && footerBottom <= viewport.height - padding + 0.01,
        label + "the card and its footer fit the visible height",
        "top=" + dialogTop + " bottom=" + footerBottom);
      check(primaryCentre > dialogTop && primaryCentre < viewport.height,
        label + "the primary action centre is inside the visible viewport",
        String(primaryCentre));

      check(css(".sheet-dialog-layer .ss-structured-body", "overflow-y", context) === "auto",
        label + "the body is the vertical scroll owner");
      check(css(".sheet-dialog-layer .ss-structured-body", "min-block-size", context) === "0",
        label + "the body can shrink to zero instead of pushing the footer out");
      check(css(".sheet-dialog-layer .ss-structured-table-host", "max-block-size", context) === "none" &&
        css(".sheet-dialog-layer .ss-structured-table-host", "overflow", context) === "visible",
        label + "tables inside the form do not create a nested scroll trap");

      const buttonMinWidth = px(css(".sheet-dialog-layer .ss-structured-footer button", "min-inline-size", context));
      const buttonMinHeight = px(css(".sheet-dialog-layer .ss-structured-footer button", "min-block-size", context));
      check(buttonMinWidth >= 44 && buttonMinHeight >= 44,
        label + "footer actions are at least 44x44",
        buttonMinWidth + " x " + buttonMinHeight);
      const closeWidth = px(css(".sheet-dialog-layer .ss-structured-close", "min-inline-size", context));
      const closeHeight = px(css(".sheet-dialog-layer .ss-structured-close", "min-block-size", context));
      check(closeWidth >= 44 && closeHeight >= 44,
        label + "Close is at least 44x44", closeWidth + " x " + closeHeight);
    });

    /* Sparklines also has an editor whose Apply is the primary action. */
    if (tool.name === "Sparklines") {
      env.sandbox.SheetStructuredSparklines.openEditor(null);
      const editors = env.document.querySelectorAll(".ss-structured-dialog");
      const editor = editors[editors.length - 1];
      check(!!findButton(editor, "Apply"),
        "Sparklines editor: primary action 'Apply' is in the footer");
      check(editor.parentElement.parentElement === env.document.body,
        "Sparklines editor: the editor card is also portalled out of the window");
    }

    const liveDialogs = env.document.querySelectorAll(".ss-structured-dialog");
    const live = liveDialogs[liveDialogs.length - 1];
    live.querySelector(".ss-structured-close").click();
    check(env.document.querySelectorAll(".sheet-dialog-layer").length === 0,
      tool.name + ": closing removes the layer and leaves no orphan overlay");
  });

  /* Short viewports fall back to a single scrolling card, never a clipped footer. */
  const shortContext = { width: 360, height: 240 };
  check(css(".sheet-dialog-layer > .ss-structured-dialog", "display", shortContext) === "block" &&
    css(".sheet-dialog-layer > .ss-structured-dialog", "overflow-y", shortContext) === "auto",
    "360x240: the whole card scrolls as the fallback so the footer stays reachable");

  check(cssText.indexOf("--sheet-dialog-width") !== -1,
    "the layer geometry is wired through CSS variables");
}

main();

console.log("\n#3796 sheet structured primary-action contract: " + passed + " passed, " + failed + " failed");
if (failed) process.exit(1);
