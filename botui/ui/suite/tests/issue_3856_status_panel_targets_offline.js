#!/usr/bin/env node
"use strict";

/*
 * #3856 — phone touch targets for the project status panel.
 *
 * Live UAT at 390x844 found the `.project-status-task` links (milestone and
 * linked task) at 168x21 / 128x21 with min-height:0 and padding 0, below the
 * 44px touch requirement, while the Chat button (314x57) passed. This offline
 * CSS/DOM contract resolves the shipped stylesheets and checks the rendered
 * panel:
 *   1. at 390px every `.project-status-task` is a >=44px block with real
 *      padding, flex layout and wrapping instead of horizontal clipping;
 *   2. the panel and its grid stay inside the 390px frame (min-width: 0,
 *      minmax(0, 1fr));
 *   3. the blocker Chat and complete-preview actions keep the 44px floor;
 *   4. at 1024px the compact desktop link (padding 0, no minimum) is unchanged.
 *
 * No browser, server, database, network or cargo.
 * Run: node botui/ui/suite/tests/issue_3856_status_panel_targets_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

const TOKENS_REL = "botui/ui/suite/css/identity-tokens.css";
const PANEL_CSS_REL = "botui/ui/suite/project/project-status-panel.css";
const MOBILE_CSS_REL = "botui/ui/suite/project/project-mobile.css";
const PANEL_JS_REL = "botui/ui/suite/project/project-status-panel.js";
const ROOT_FONT_PX = 16;

let passed = 0;
let failed = 0;
const failures = [];

function step(label, fn) {
  try {
    fn();
    passed += 1;
    console.log("PASS " + label);
  } catch (error) {
    failed += 1;
    failures.push(label + (error && error.message ? " — " + error.message : ""));
    console.error("FAIL " + label + " — " + (error && (error.stack || error.message)));
  }
}

/* ── Boot the shipped panel in the tiny DOM ────────────────────────────── */

function makeSandbox(doc) {
  const sandbox = {
    console: { log: () => {}, error: () => {}, warn: () => {}, debug: () => {} },
    JSON, Date, Math, Object, Array, String, Number, Boolean, Error, RegExp,
    Promise, parseInt, parseFloat, isNaN, encodeURIComponent, setTimeout, clearTimeout,
    document: doc,
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  sandbox.addEventListener = () => {};
  sandbox.removeEventListener = () => {};
  vm.createContext(sandbox);
  vm.runInContext(read(PANEL_JS_REL), sandbox, { filename: "project-status-panel.js" });
  return sandbox;
}

function buildDocument() {
  const doc = createDocument();
  const main = doc.createElement("main");
  main.className = "project-main";
  doc.body.appendChild(main);
  const views = doc.createElement("div");
  views.className = "project-views";
  main.appendChild(views);
  return doc;
}

function openProject(sandbox, project, tasks) {
  sandbox.currentProjectId = project.id;
  sandbox.currentProjectData = project;
  sandbox.currentTasks = tasks;
  sandbox.currentTasksLoaded = true;
  sandbox.projectIsLoaded = () => Boolean(
    sandbox.currentProjectId && sandbox.currentProjectData && sandbox.currentTasksLoaded &&
    String(sandbox.currentProjectData.id) === String(sandbox.currentProjectId)
  );
}

/* ── A deliberately small CSS cascade ──────────────────────────────────── */
/* Comments, comma groups, @media width blocks and declarations. It only needs
 * the resting state of the two shipped stylesheets, so pseudo-class rules are
 * skipped (mini_dom has no states). */

function cssBlocks(source) {
  const out = [];
  let index = 0;
  while (index < source.length) {
    const open = source.indexOf("{", index);
    if (open === -1) break;
    let depth = 1;
    let close = open + 1;
    for (; close < source.length; close += 1) {
      if (source[close] === "{") depth += 1;
      else if (source[close] === "}") {
        depth -= 1;
        if (depth === 0) break;
      }
    }
    out.push({ prelude: source.slice(index, open).trim(), body: source.slice(open + 1, close) });
    index = close + 1;
  }
  return out;
}

function mediaAllows(prelude, width) {
  const max = /max-width:\s*([\d.]+)px/.exec(prelude);
  const min = /min-width:\s*([\d.]+)px/.exec(prelude);
  if (!max && !min) return false;
  if (max && width > Number(max[1])) return false;
  if (min && width < Number(min[1])) return false;
  return true;
}

function collectRules(source, width, out) {
  cssBlocks(source).forEach((block) => {
    if (block.prelude.charAt(0) === "@") {
      if (/^@media/.test(block.prelude) && mediaAllows(block.prelude, width)) {
        collectRules(block.body, width, out);
      }
      return;
    }
    const declarations = {};
    block.body.split(";").forEach((part) => {
      const colon = part.indexOf(":");
      if (colon === -1) return;
      declarations[part.slice(0, colon).trim().toLowerCase()] = part.slice(colon + 1).trim();
    });
    out.push({
      selectors: block.prelude.split(",").map((item) => item.trim()).filter(Boolean),
      declarations,
    });
  });
  return out;
}

function specificity(selector) {
  const ids = (selector.match(/#[\w-]+/g) || []).length;
  const classes = (selector.match(/\.[\w-]+|\[[^\]]*\]/g) || []).length;
  const tags = (selector.replace(/#[\w-]+|\.[\w-]+|\[[^\]]*\]/g, " ")
    .match(/[a-zA-Z][\w-]*/g) || []).length;
  return ids * 100 + classes * 10 + tags;
}

function tokenMap() {
  const map = {};
  const source = read(TOKENS_REL).replace(/\/\*[\s\S]*?\*\//g, "");
  const re = /(--id-[\w-]+)\s*:\s*([^;]+);/g;
  let match;
  while ((match = re.exec(source)) !== null) {
    if (!(match[1] in map)) map[match[1]] = match[2].trim();
  }
  return map;
}

function resolveVars(value, tokens) {
  return String(value == null ? "" : value).replace(
    /var\(\s*(--[\w-]+)\s*(?:,\s*([^)]*))?\)/g,
    (raw, name, fallback) => (tokens[name] != null ? tokens[name] : (fallback || raw).trim()),
  );
}

function cssPx(value) {
  const text = String(value == null ? "" : value).trim();
  if (text === "0") return 0;
  const match = /^(-?[\d.]+)(px|rem)?$/.exec(text);
  if (!match) return NaN;
  return Number(match[1]) * (match[2] === "rem" ? ROOT_FONT_PX : 1);
}

function boxSides(value) {
  const parts = String(value || "0").trim().split(/\s+/).filter(Boolean);
  const top = parts[0];
  const right = parts[1] !== undefined ? parts[1] : top;
  const bottom = parts[2] !== undefined ? parts[2] : top;
  const left = parts[3] !== undefined ? parts[3] : right;
  return { top, right, bottom, left };
}

function computedStyle(element, source, width, tokens) {
  const winners = Object.create(null);
  collectRules(source, width, []).forEach((rule, order) => {
    rule.selectors.forEach((selector) => {
      if (selector.indexOf(":") !== -1 || !element.matches(selector)) return;
      const spec = specificity(selector);
      Object.keys(rule.declarations).forEach((name) => {
        const previous = winners[name];
        if (!previous || spec > previous.spec || (spec === previous.spec && order >= previous.order)) {
          winners[name] = { spec, order, value: rule.declarations[name] };
        }
      });
    });
  });
  const style = {};
  Object.keys(winners).forEach((name) => { style[name] = resolveVars(winners[name].value, tokens); });
  return style;
}

/* Block size from the resolved contract: border-box min-height, or content
 * line + vertical padding when no minimum is declared (desktop). */
function taskGeometry(style) {
  const pads = boxSides(style.padding);
  const padBlock = cssPx(pads.top) + cssPx(pads.bottom);
  const minimum = cssPx(style["min-block-size"] || style["min-height"] || "0");
  return { padBlock, blockSize: Math.max(minimum || 0, 12 * 1.2 + padBlock) };
}

function borderPx(style) {
  const match = /(?:^|\s)([\d.]+)px/.exec(style.border || "");
  return match ? Number(match[1]) : 0;
}

/* ── The contract ──────────────────────────────────────────────────────── */

const milestone = {
  id: 3,
  name: "Launch",
  is_milestone: true,
  status: "in_progress",
  percent_complete: 0,
  end_date: "2099-06-01",
  dependencies: [],
};
const linked = {
  id: 4,
  name: "Ship ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789 documentation",
  is_milestone: false,
  status: "in_progress",
  percent_complete: 10,
  end_date: "2099-07-01",
  dependencies: [{ predecessor_id: 3 }],
};

function main() {
  const source = (read(PANEL_CSS_REL) + "\n" + read(MOBILE_CSS_REL))
    .replace(/\/\*[\s\S]*?\*\//g, "");
  const tokens = tokenMap();

  const doc = buildDocument();
  const sandbox = makeSandbox(doc);
  openProject(sandbox, { id: "p3", name: "Delta", status: "active" }, [milestone, linked]);
  sandbox.ProjectStatusPanel.render();

  const panel = doc.getElementById("project-status-panel");
  assert(panel, "the status panel did not render");
  const tasks = panel.querySelectorAll(".project-status-task");
  const grid = panel.querySelector(".project-status-grid");

  step("panel: milestone and linked task render as task actions", () => {
    assert(tasks.length >= 2, "expected two or more task actions, got " + tasks.length);
    assert(grid, "the status grid is missing");
  });

  const width = 390;
  const panelStyle = computedStyle(panel, source, width, tokens);
  const margin = boxSides(panelStyle.margin);
  const padding = boxSides(panelStyle.padding);
  const outerWidth = width - cssPx(margin.left) - cssPx(margin.right);
  const contentWidth = outerWidth - cssPx(padding.left) - cssPx(padding.right) - borderPx(panelStyle) * 2;

  step("390px: the status panel cannot clip horizontally", () => {
    assert.strictEqual(panelStyle["min-width"], "0", "the panel can still grow past the frame");
    assert(outerWidth > 0 && contentWidth >= 180, "panel content is only " + contentWidth + "px");
    const right = cssPx(margin.left) + outerWidth;
    assert(right <= width + 0.5, "panel right edge " + right + " exceeds " + width);
  });

  step("390px: the status grid is one shrinkable column", () => {
    const gridStyle = computedStyle(grid, source, width, tokens);
    assert(/minmax\(0(px)?,\s*1fr\)/.test(gridStyle["grid-template-columns"] || ""),
      "grid columns: " + gridStyle["grid-template-columns"]);
  });

  step("390px: a tall panel scrolls instead of clipping", () => {
    assert.strictEqual(panelStyle["overflow-y"], "auto", "the panel has no scroll owner");
    assert(/50vh/.test(panelStyle["max-height"] || ""),
      "panel max-height: " + panelStyle["max-height"]);
  });

  step("390px: every status task is a 44px target with padding", () => {
    assert(tasks.length > 0, "no task actions to measure");
    tasks.forEach((task) => {
      const style = computedStyle(task, source, width, tokens);
      const geometry = taskGeometry(style);
      const pads = boxSides(style.padding);
      const label = "\"" + task.textContent + "\"";
      assert(geometry.blockSize >= 44, label + " is " + geometry.blockSize + "px tall");
      assert(geometry.padBlock >= 8, label + " has " + geometry.padBlock + "px vertical padding");
      assert(cssPx(pads.left) + cssPx(pads.right) >= 4, label + " has no inline padding");
      assert.strictEqual(style.display, "flex", label + " is not a flex target");
      assert.strictEqual(style["overflow-wrap"], "anywhere", label + " can push the panel wider");
      assert.strictEqual(style["max-width"], "100%", label + " can exceed the panel");
      assert(!(cssPx(style.width) > contentWidth), label + " is wider than the panel content");
    });
  });

  step("390px: other status-panel actions keep the 44px floor", () => {
    const rules = collectRules(source, width, []);
    const actions = rules.filter((rule) => rule.selectors.indexOf(
      ".project-status-panel .project-blockers-chat") !== -1)[0];
    assert(actions, "the blocker Chat action has no phone rule");
    assert(actions.selectors.indexOf(".project-status-panel .project-complete-actions .btn-primary") !== -1,
      "the complete-preview primary action is not covered");
    assert(actions.selectors.indexOf(".project-status-panel .project-complete-actions .btn-secondary") !== -1,
      "the complete-preview secondary action is not covered");
    assert(cssPx(actions.declarations["min-block-size"]) >= 44, "the action floor is below 44px");
    assert(cssPx(actions.declarations["min-height"]) >= 44, "the action floor is below 44px");
  });

  step("desktop 1024px: the compact link is unchanged", () => {
    const style = computedStyle(tasks[0], source, 1024, tokens);
    assert(!style["min-height"] && !style["min-block-size"], "desktop gained a minimum height");
    assert.strictEqual(cssPx(style.padding), 0, "desktop padding changed");
  });
}

main();

console.log("\n#3856 status-panel mobile targets: " + passed + " passed, " + failed + " failed");
if (failed) {
  console.error("\nFailures:\n- " + failures.join("\n- "));
  process.exit(1);
}
