#!/usr/bin/env node
"use strict";

/*
 * #3698 — a native Microsoft Project (.mpp) file is a binary container the
 * project importer cannot read yet. This offline contract drives the shipped
 * import handler with a valid project already open and proves that:
 *   1. a binary .mpp is refused before any upload, so no empty project is
 *      created on the server and the current project stays selected;
 *   2. the refusal is an inline, XRM-style explanation that offers the XML
 *      alternative (Choose XML) or Cancel, and the file input is reset;
 *   3. a server-side unsupported-format rejection follows the same path;
 *   4. a genuine Project XML control still imports and selects its project;
 *   5. the picker no longer advertises .mpp and the Rust guard returns an
 *      error before a Project is built or import_data is called.
 *
 * Run: node botui/ui/suite/tests/issue_3698_project_mpp_guard_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const flush = () => new Promise((resolve) => setTimeout(resolve, 0));

let passed = 0;
let failed = 0;
const failures = [];

function record(label, success, detail) {
  if (success) {
    passed += 1;
    console.log("PASS " + label);
  } else {
    failed += 1;
    failures.push(label + (detail ? " — " + detail : ""));
    console.error("FAIL " + label + (detail ? " — " + detail : ""));
  }
}

async function step(label, fn) {
  try {
    await fn();
    record(label, true);
  } catch (error) {
    record(label, false, error && (error.message || String(error)));
  }
}

function append(doc, tag, attrs, parent) {
  const node = doc.createElement(tag);
  for (const key of Object.keys(attrs || {})) node.setAttribute(key, attrs[key]);
  (parent || doc.body).appendChild(node);
  return node;
}

function buildProjectDoc() {
  const doc = createDocument();
  const app = append(doc, "div", { class: "project-app" });
  append(doc, "nav", { id: "project-list" }, app);
  append(doc, "div", {
    id: "project-import-notice",
    class: "project-import-notice",
    role: "status",
    "aria-live": "polite",
    "aria-atomic": "true",
    hidden: "",
  }, app);
  const input = append(doc, "input", {
    id: "project-import-input",
    type: "file",
    accept: ".xml,.csv,.json",
  }, app);
  input.value = "C:\\fakepath\\Plan.MPP";
  return { doc, input };
}

class FakeFormData {
  constructor() { this.entries = []; }
  append(name, value) { this.entries.push([name, value]); }
}

function makeSandbox(doc, input, state) {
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
    parseInt,
    parseFloat,
    isNaN,
    encodeURIComponent,
    setTimeout,
    clearTimeout,
    document: doc,
    FormData: FakeFormData,
    currentProjectId: "p-valid",
    currentProjectData: { id: "p-valid", name: "Alpha" },
    currentTasks: [{ id: "task-1", name: "Design" }],
    currentTasksLoaded: true,
    projectT(key, fallback, params) {
      if (key === "action-cancel" && !fallback) return "Cancel";
      return String(fallback == null ? key : fallback)
        .replace("{error}", String((params && params.error) != null ? params.error : ""));
    },
    GBModal: {
      alert(message) { state.modalAlerts.push(String(message)); },
    },
    fetch(url, options) {
      state.fetchCalls.push({ url: String(url), options });
      if (state.mode === "xml-ok") {
        return Promise.resolve({
          ok: true,
          status: 200,
          json: () => Promise.resolve({ project: { id: "p-imported" }, tasks: [], warnings: [] }),
        });
      }
      if (state.mode === "unsupported") {
        return Promise.resolve({
          ok: false,
          status: 400,
          json: () => Promise.resolve({
            error: "Native Microsoft Project (.mpp) files cannot be read here yet. No project was created.",
          }),
        });
      }
      return Promise.resolve({
        ok: false,
        status: 400,
        json: () => Promise.resolve({ error: "boom" }),
      });
    },
    selectProject(id) { state.selectCalls.push(String(id)); },
    loadProjectList() { state.listCalls += 1; },
    renderGantt() {},
    switchView() {},
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  return sandbox;
}

(async function run() {
  const { doc, input } = buildProjectDoc();
  doc.readyState = "loading";
  const state = {
    mode: "idle",
    fetchCalls: [],
    modalAlerts: [],
    selectCalls: [],
    listCalls: 0,
    pickerClicks: 0,
  };
  input.addEventListener("click", () => { state.pickerClicks += 1; });

  const sandbox = makeSandbox(doc, input, state);
  vm.runInContext(read("botui/ui/suite/project/project-import.js"), sandbox, {
    filename: "project-import.js",
  });
  // The module defines loadProjectList itself; replace it with a spy so the
  // refusal tests can prove the sidebar was not reloaded.
  sandbox.loadProjectList = () => { state.listCalls += 1; };

  const notice = () => doc.getElementById("project-import-notice");
  const noticeVisible = () => notice() !== null && !notice().hasAttribute("hidden");
  const noticeText = () => (notice() ? notice().textContent : "");
  const actionButton = (action) =>
    notice() ? notice().querySelector('[data-project-import-action="' + action + '"]') : null;
  const mppFile = {
    name: "Plan.MPP",
    type: "application/vnd.ms-project",
    size: 8,
    bytes: new Uint8Array([0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1]),
  };

  await step("valid project is present before the unsupported import", () => {
    assert.strictEqual(sandbox.currentProjectId, "p-valid");
    assert.strictEqual(sandbox.currentProjectData.name, "Alpha");
    assert.strictEqual(sandbox.currentTasks.length, 1);
  });

  input.files = [mppFile];
  await sandbox.handleImportFile(input);
  await flush();

  await step("a binary .mpp is refused before any upload", () => {
    assert.strictEqual(state.fetchCalls.length, 0, "no /api/projects/import request");
    assert.strictEqual(state.listCalls, 0, "the project list was not reloaded");
    assert.strictEqual(state.selectCalls.length, 0, "no project was selected");
    assert.strictEqual(state.modalAlerts.length, 0, "no blocking alert");
    assert.strictEqual(input.value, "", "the file input was reset for retry");
  });

  await step("the refusal explains the supported XML alternative inline", () => {
    assert(noticeVisible(), "the inline notice is visible");
    assert.strictEqual(notice().getAttribute("role"), "alert");
    assert.strictEqual(notice().getAttribute("data-tone"), "error");
    const text = noticeText();
    assert(/Microsoft Project \(\.mpp\)/.test(text), text);
    assert(/File > Save As > XML/.test(text), text);
    assert(/No project was created/.test(text), text);
    assert(text.indexOf("boom") === -1, "no raw technical detail");
    assert(actionButton("xml"), "Choose XML is offered");
    assert(actionButton("cancel"), "Cancel is offered");
    assert.strictEqual(actionButton("xml").textContent, "Choose XML");
    assert.strictEqual(actionButton("cancel").textContent, "Cancel");
  });

  await step("the current project, tasks and selection are unchanged", () => {
    assert.strictEqual(sandbox.currentProjectId, "p-valid");
    assert.strictEqual(sandbox.currentProjectData.name, "Alpha");
    assert.strictEqual(sandbox.currentTasks.length, 1);
    assert.strictEqual(sandbox.currentTasks[0].id, "task-1");
  });

  actionButton("xml").click();
  await flush();

  await step("Choose XML opens the picker for XML and dismisses the notice", () => {
    assert.strictEqual(input.getAttribute("accept"), ".xml");
    assert.strictEqual(state.pickerClicks, 1, "the file picker was opened once");
    assert(!noticeVisible(), "the notice is dismissed");
    assert.strictEqual(state.fetchCalls.length, 0, "still no upload");
  });

  input.files = [mppFile];
  await sandbox.handleImportFile(input);
  actionButton("cancel").click();
  await flush();

  await step("Cancel dismisses the refusal without changing the project", () => {
    assert(!noticeVisible(), "the notice is dismissed");
    assert.strictEqual(sandbox.currentProjectId, "p-valid");
    assert.strictEqual(state.listCalls, 0);
    assert.strictEqual(state.selectCalls.length, 0);
    assert.strictEqual(input.value, "");
  });

  input.files = [mppFile];
  await sandbox.handleImportFile(input);
  await flush();

  await step("the same .mpp can be selected again after a rejection", () => {
    assert(noticeVisible(), "the explanation returns");
    assert.strictEqual(state.fetchCalls.length, 0, "the retry is still refused client-side");
    assert.strictEqual(input.value, "", "the input is reset again");
  });

  state.mode = "unsupported";
  state.fetchCalls.length = 0;
  input.files = [{ name: "plan.xml", type: "text/xml", size: 4 }];
  await sandbox.handleImportFile(input);
  await flush();

  await step("a server-side unsupported rejection keeps the project too", () => {
    assert.strictEqual(state.fetchCalls.length, 1, "the XML-looking file reached the server");
    assert(noticeVisible(), "the same safe explanation is shown");
    assert(/File > Save As > XML/.test(noticeText()), noticeText());
    assert.strictEqual(sandbox.currentProjectId, "p-valid");
    assert.strictEqual(state.listCalls, 0, "the list was not reloaded");
    assert.strictEqual(state.selectCalls.length, 0, "the selection did not move");
    assert.strictEqual(input.value, "", "the input was reset");
  });

  state.mode = "xml-ok";
  state.fetchCalls.length = 0;
  input.files = [{ name: "plan.xml", type: "text/xml", size: 12 }];
  await sandbox.handleImportFile(input);
  await flush();

  await step("a genuine Project XML control still imports and selects", () => {
    assert.strictEqual(state.fetchCalls.length, 1, "one upload");
    assert.strictEqual(state.fetchCalls[0].url, "/api/projects/import");
    assert.strictEqual(state.listCalls, 1, "the list reloads on success");
    assert.deepStrictEqual(state.selectCalls, ["p-imported"], "the imported project is selected");
    assert(!noticeVisible(), "the refusal notice is cleared");
    assert.strictEqual(input.value, "", "the input is reset");
  });

  /* ── source contracts: picker and server refuse MPP before storage ───── */
  const html = read("botui/ui/suite/project/project.html");
  const js = read("botui/ui/suite/project/project-import.js");
  const rust = read("botserver/crates/botproject/src/import/import_ms_project_mpp.rs");
  const packageJson = JSON.parse(read("botui/package.json"));

  await step("the picker advertises only formats the importer can read directly", () => {
    assert(/accept="\.xml,\.csv,\.json"/.test(html), "accept excludes .mpp from the default picker");
    assert(!/accept="[^"]*\.mpp/.test(html), "no .mpp in default accept");
    assert(/id="project-import-mpp-menu-btn"/.test(html), "the dedicated .mpp entry exists");
    assert(/data-i18n="project-import-mpp-action"/.test(html), "the .mpp entry is localized");
    assert(/File > Save As > XML/.test(html), "help names the older-version XML alternative");
    assert(/id="project-import-notice"/.test(html), "the inline notice exists");
  });

  await step("the Rust .mpp importer refuses before building a Project", () => {
    const start = rust.indexOf("fn import_ms_project_mpp");
    const end = rust.indexOf("fn import_json", start + 1);
    const mpp = start === -1 ? "" : rust.slice(start, end === -1 ? rust.length : end);
    assert(mpp.length > 0, "the .mpp importer function is present");
    assert(!/\bProject\s*\{/.test(mpp), "no Project literal is constructed");
    assert(!/import_data/.test(mpp), "the importer never persists");
    assert(/Err\(MPP_UNSUPPORTED_MESSAGE\.to_string\(\)\)/.test(mpp), "returns an error");
    assert(/File > Save As > XML/.test(rust), "the error names the XML alternative");
    assert(/No project was created/.test(rust), "the error states no project was created");
  });

  await step("every locale ships both new labels", () => {
    ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"].forEach((locale) => {
      const catalog = read("botlib/locales/" + locale + "/ui-apps-runtime.ftl");
      ["project-import-mpp-unsupported", "project-import-choose-xml"].forEach((key) => {
        assert(new RegExp("^" + key + "\\s*=\\s*\\S", "m").test(catalog),
          locale + " ships " + key);
      });
    });
  });

  await step("npm test runs the #3698 contract", () => {
    assert(packageJson.scripts.test.indexOf("issue_3698_project_mpp_guard_offline.js") !== -1);
  });

  console.log("\n" + passed + " passed, " + failed + " failed");
  if (failures.length) {
    console.error("\nFailures:\n- " + failures.join("\n- "));
    process.exitCode = 1;
  }
})();
