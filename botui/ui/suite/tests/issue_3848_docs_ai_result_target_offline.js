#!/usr/bin/env node
"use strict";

/*
 * #3848 — the Docs AI result must render in the surface that issued the
 * request. When both the modal (#ai-result-modal) and the sidebar AI panel
 * (#ai-result-panel) are in the DOM, the old hook always picked the panel, so
 * a modal answer was written into the sidebar.
 *
 * The shipped docs/modules/04_ui_b_format.js runs in a Node vm over
 * tests/lib/mini_dom.js. The test dispatches synthetic htmx:afterRequest
 * events with detail.elt (and with/without detail.target), matching the
 * reproduction in the issue. No server, browser, database or cargo.
 *
 * Run: node botui/ui/suite/tests/issue_3848_docs_ai_result_target_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const SUITE = path.resolve(__dirname, "..");
const MODULE = fs.readFileSync(
  path.join(SUITE, "docs/modules/04_ui_b_format.js"),
  "utf8"
);
const TOOLBAR = fs.readFileSync(
  path.resolve(__dirname, "../../../../botserver/crates/botdocs/src/ui_fragments/toolbar.rs"),
  "utf8"
);
const PANEL = fs.readFileSync(
  path.resolve(__dirname, "../../../../botserver/crates/botdocs/src/ui_fragments/panels/ai.rs"),
  "utf8"
);

let passed = 0;
let failed = 0;

function test(name, fn) {
  try {
    fn();
    passed += 1;
    console.log("[PASS] " + name);
  } catch (error) {
    failed += 1;
    console.log("[FAIL] " + name + " :: " + (error && error.message ? error.message : error));
  }
}

function check(condition, label) {
  if (!condition) throw new Error(label);
}

/* ---- static guards: one result target per surface ------------------------ */

test("the modal and the sidebar keep distinct result targets", () => {
  check(/hx-target="#ai-result-modal"/.test(TOOLBAR),
    "the modal form must target #ai-result-modal");
  check(/hx-target="#ai-result-panel"/.test(PANEL),
    "the sidebar form must target #ai-result-panel");
  check(!/getElementById\("ai-result-panel"\)/.test(MODULE),
    "the hook must not fall back to the sidebar by global id");
});

test("both AI forms leave the swap to the single decoded renderer", () => {
  check(/hx-target="#ai-result-modal" hx-swap="none"/.test(TOOLBAR),
    "the modal form must not swap the raw JSON response");
  check(/hx-target="#ai-result-panel" hx-swap="none"/.test(PANEL),
    "the sidebar form must not swap the raw JSON response");
});

/* ---- fixture ------------------------------------------------------------- */

function makeNode(document, tag, id, text) {
  const node = document.createElement(tag);
  if (id) node.id = id;
  if (text !== undefined) node.textContent = text;
  return node;
}

function boot(options) {
  const config = options || {};
  const document = createDocument();
  const sandbox = { console, document };
  sandbox.window = sandbox;
  sandbox.window.__gbDocsAiHook = false;

  let panelSurface = null;
  let panelForm = null;
  let panel = null;
  if (config.panel !== false) {
    panelSurface = makeNode(document, "div", "", "");
    panelSurface.className = "dc-panel";
    panelForm = makeNode(document, "form", "", "");
    panelForm.setAttribute("hx-target", "#ai-result-panel");
    panel = makeNode(document, "div", "ai-result-panel", config.panelText || "panel previous");
    panelSurface.appendChild(panelForm);
    panelSurface.appendChild(panel);
  }

  let modalSurface = null;
  let modalForm = null;
  let modal = null;
  if (config.modal !== false) {
    modalSurface = makeNode(document, "div", "", "");
    modalSurface.className = "dc-modal";
    modalForm = makeNode(document, "form", "", "");
    modalForm.setAttribute("hx-target", "#ai-result-modal");
    modal = makeNode(document, "div", "ai-result-modal", config.modalText || "modal previous");
    modalForm.appendChild(modal);
    modalSurface.appendChild(modalForm);
  }

  if (config.modalFirst) {
    if (modalSurface) document.body.appendChild(modalSurface);
    if (panelSurface) document.body.appendChild(panelSurface);
  } else {
    if (panelSurface) document.body.appendChild(panelSurface);
    if (modalSurface) document.body.appendChild(modalSurface);
  }

  vm.createContext(sandbox);
  vm.runInContext(MODULE, sandbox, { filename: "04_ui_b_format.js" });

  function deliver(surface, payload, extra) {
    const options = extra || {};
    const detail = {
      elt: surface.form,
      successful: options.successful !== false,
      pathInfo: { requestPath: options.path || "/api/docs/ai/improve" },
      xhr: {
        responseText: options.raw !== undefined
          ? options.raw
          : JSON.stringify(payload),
      },
    };
    if (options.target) detail.target = options.target;
    document.dispatchEvent({ type: "htmx:afterRequest", detail });
  }

  return { document, panel, panelForm, panelSurface, modal, modalForm, modalSurface, deliver };
}

/* ---- routing ------------------------------------------------------------- */

test("both surfaces: a modal answer stays in the modal", () => {
  const run = boot();
  run.deliver({ form: run.modalForm }, { response: "Beta" });
  check(run.modal.textContent === "Beta",
    "the modal must receive the answer, got " + JSON.stringify(run.modal.textContent));
  check(run.panel.textContent === "panel previous",
    "the sidebar must keep its previous answer, got " + JSON.stringify(run.panel.textContent));
});

test("both surfaces: a sidebar answer stays in the sidebar", () => {
  const run = boot();
  run.deliver({ form: run.panelForm }, { response: "Gamma" });
  check(run.panel.textContent === "Gamma",
    "the sidebar must receive its own answer");
  check(run.modal.textContent === "modal previous",
    "the modal must keep its previous answer");
});

test("both surfaces: DOM order does not decide the destination", () => {
  const run = boot({ modalFirst: true });
  run.deliver({ form: run.modalForm }, { response: "Beta" });
  check(run.modal.textContent === "Beta", "the modal still owns its answer");
  check(run.panel.textContent === "panel previous", "the earlier sidebar node is untouched");
});

test("both surfaces: an explicit request target is honored", () => {
  const run = boot();
  run.deliver({ form: run.modalForm }, { response: "Beta" }, { target: run.modal });
  check(run.modal.textContent === "Beta", "detail.target routes the modal answer");
  check(run.panel.textContent === "panel previous", "the sidebar is not overwritten");
});

test("an explicit target from another surface is rejected", () => {
  const run = boot();
  run.deliver({ form: run.modalForm }, { response: "Beta" }, { target: run.panel });
  check(run.modal.textContent === "modal previous", "the modal does not cross-render");
  check(run.panel.textContent === "panel previous", "the sidebar does not receive a foreign answer");
});

test("modal alone renders when the sidebar is absent", () => {
  const run = boot({ panel: false });
  run.deliver({ form: run.modalForm }, { response: "Beta" });
  check(run.modal.textContent === "Beta", "the modal works without the sidebar target");
});

test("sidebar alone renders when the modal is absent", () => {
  const run = boot({ modal: false });
  run.deliver({ form: run.panelForm }, { response: "Gamma" });
  check(run.panel.textContent === "Gamma", "the sidebar works without the modal target");
});

test("a detached form discards its late answer", () => {
  const run = boot();
  run.modalSurface.parentNode.removeChild(run.modalSurface);
  run.deliver({ form: run.modalForm }, { response: "Late" });
  check(run.panel.textContent === "panel previous",
    "a closed modal must not write into the sidebar");
});

test("unrelated and failed requests are ignored", () => {
  const run = boot();
  run.deliver({ form: run.modalForm }, { response: "Ignore" }, { path: "/api/docs/other" });
  run.deliver({ form: run.modalForm }, { response: "Ignore" }, { successful: false });
  check(run.modal.textContent === "modal previous", "the modal is unchanged");
  check(run.panel.textContent === "panel previous", "the sidebar is unchanged");
});

test("the unavailable fallback text is shown in the origin surface", () => {
  const run = boot();
  run.deliver({ form: run.modalForm }, { result: "unavailable", error: "LLM not configured" });
  check(run.modal.textContent === "LLM not configured", "the error text replaces the empty result");
  check(run.panel.textContent === "panel previous", "the sidebar is not involved");
});

test("a non-JSON response is rendered as plain text at the origin", () => {
  const run = boot();
  run.deliver({ form: run.modalForm }, null, { raw: "plain result" });
  check(run.modal.textContent === "plain result", "the raw response is still readable");
  check(run.panel.textContent === "panel previous", "the sidebar is still untouched");
});

console.log("issue #3848 docs AI result target: " + passed + " passed, " + failed + " failed");
if (failed > 0) process.exit(1);
