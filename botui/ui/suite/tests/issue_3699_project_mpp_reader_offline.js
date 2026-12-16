#!/usr/bin/env node
"use strict";

/*
 * #3699 — real Microsoft Project (.mpp) reading: supported-version matrix,
 * honest unsupported disclosure and the supported upload path.
 *
 * The binary decoder is Rust, so this offline contract proves the shipped
 * wiring instead of re-implementing it: the frontend uploads an .mpp only when
 * the user chose the .mpp entry, a legacy/password server answer still explains
 * the XML route inline, and the Rust importer really calls a container reader
 * before it can build any project. The mapping source is checked for UID-based
 * relationships, lossy-field warnings, limits and the no-panic rules.
 *
 * Run: node botui/ui/suite/tests/issue_3699_project_mpp_reader_offline.js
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

function makeSandbox(doc, state) {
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
      let text = String(fallback == null ? key : fallback);
      if (params) {
        for (const name of Object.keys(params)) {
          text = text.split("{" + name + "}").join(String(params[name]));
        }
      }
      return text;
    },
    GBModal: {
      alert(message) { state.modalAlerts.push(String(message)); },
    },
    fetch(url, options) {
      state.fetchCalls.push({ url: String(url), options });
      if (state.mode === "mpp-ok") {
        return Promise.resolve({
          ok: true,
          status: 200,
          json: () => Promise.resolve({
            project: { id: "p-mpp" },
            tasks: [{ id: "t-mpp", name: "Design" }],
            warnings: [],
          }),
        });
      }
      if (state.mode === "legacy") {
        return Promise.resolve({
          ok: false,
          status: 400,
          json: () => Promise.resolve({
            error: "MPP12 (Project 2007) cannot be read here. Supported: MPP14 (Microsoft Project 2010 and later). In Microsoft Project, choose File > Save As > XML, then import the saved .xml file. No project was created.",
          }),
        });
      }
      if (state.mode === "protected") {
        return Promise.resolve({
          ok: false,
          status: 400,
          json: () => Promise.resolve({
            error: "This Microsoft Project (.mpp) file is password protected, so its contents cannot be read. No project was created.",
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

  const sandbox = makeSandbox(doc, state);
  vm.runInContext(read("botui/ui/suite/project/project-import.js"), sandbox, {
    filename: "project-import.js",
  });
  sandbox.loadProjectList = () => { state.listCalls += 1; };

  const notice = () => doc.getElementById("project-import-notice");
  const noticeVisible = () => notice() !== null && !notice().hasAttribute("hidden");
  const noticeText = () => (notice() ? notice().textContent : "");
  const mppFile = {
    name: "Plan.MPP",
    type: "application/vnd.ms-project",
    size: 2000,
  };

  await step("the default Open picker still refuses a native .mpp before upload", async () => {
    sandbox.triggerImportPicker();
    assert.strictEqual(input.getAttribute("accept"), ".xml,.csv,.json");
    assert.strictEqual(input.getAttribute("data-allow-mpp"), null);
    input.files = [mppFile];
    await sandbox.handleImportFile(input);
    await flush();
    assert.strictEqual(state.fetchCalls.length, 0, "no upload from the default picker");
    assert(noticeVisible(), "the inline notice is visible");
    assert(/Microsoft Project \(\.mpp\)/.test(noticeText()), noticeText());
    assert(/File > Save As > XML/.test(noticeText()), noticeText());
    assert.strictEqual(input.value, "", "the input is reset");
  });

  await step("the dedicated .mpp entry advertises the binary format", () => {
    state.pickerClicks = 0;
    sandbox.triggerMppImportPicker();
    assert.strictEqual(input.getAttribute("accept"), ".mpp");
    assert.strictEqual(input.getAttribute("data-allow-mpp"), "1");
    assert.strictEqual(state.pickerClicks, 1, "the picker opened once");
  });

  await step("a supported MPP14 upload reaches the server and selects its project", async () => {
    state.mode = "mpp-ok";
    state.fetchCalls.length = 0;
    state.selectCalls.length = 0;
    state.listCalls = 0;
    input.files = [mppFile];
    await sandbox.handleImportFile(input);
    await flush();
    assert.strictEqual(state.fetchCalls.length, 1, "one upload");
    assert.strictEqual(state.fetchCalls[0].url, "/api/projects/import");
    const form = state.fetchCalls[0].options.body;
    assert(form instanceof FakeFormData, "the upload is multipart form data");
    assert.strictEqual(form.entries[0][0], "file");
    assert.strictEqual(state.selectCalls[0], "p-mpp", "the imported project is selected");
    assert.strictEqual(state.listCalls, 1, "the list reloads on success");
    assert(!noticeVisible(), "the notice is cleared");
    assert.strictEqual(input.value, "", "the input is reset");
  });

  await step("a legacy generation names itself and keeps the project unchanged", async () => {
    sandbox.triggerMppImportPicker();
    state.mode = "legacy";
    state.fetchCalls.length = 0;
    state.selectCalls.length = 0;
    state.listCalls = 0;
    input.files = [mppFile];
    await sandbox.handleImportFile(input);
    await flush();
    assert.strictEqual(state.fetchCalls.length, 1, "the file reached the server");
    assert(/MPP12 \(Project 2007\)/.test(noticeText()), noticeText());
    assert(/File > Save As > XML/.test(noticeText()), noticeText());
    assert(/No project was created/.test(noticeText()), noticeText());
    assert.strictEqual(sandbox.currentProjectId, "p-valid");
    assert.strictEqual(sandbox.currentTasks.length, 1);
    assert.strictEqual(state.listCalls, 0, "the list was not reloaded");
    assert.strictEqual(state.selectCalls.length, 0, "the selection did not move");
    assert.strictEqual(input.value, "", "the input was reset for retry");
  });

  await step("a password-protected plan is explained without changing the project", async () => {
    sandbox.triggerMppImportPicker();
    state.mode = "protected";
    input.files = [mppFile];
    await sandbox.handleImportFile(input);
    await flush();
    assert(/password protected/.test(noticeText()), noticeText());
    assert(/No project was created/.test(noticeText()), noticeText());
    assert.strictEqual(sandbox.currentProjectId, "p-valid");
    assert.strictEqual(state.selectCalls.length, 0);
  });

  /* ── shipped source contracts ─────────────────────────────────────────── */

  const cargo = read("botserver/crates/botproject/Cargo.toml");
  const workspaceCargo = read("Cargo.toml");
  const lock = read("Cargo.lock");
  const importer = read("botserver/crates/botproject/src/import/import_ms_project_mpp.rs");
  const supportMatrix = read("botserver/crates/botproject/src/import/mpp_support.rs");
  const plan = read("botserver/crates/botproject/src/import/mpp_plan.rs");
  const dispatch = read("botserver/crates/botproject/src/import/import.rs");
  const html = read("botui/ui/suite/project/project.html");
  const frontend = read("botui/ui/suite/project/project-import.js");
  const packageJson = JSON.parse(read("botui/package.json"));

  await step("a license-compatible binary decoder is a declared dependency", () => {
    assert(/alterion-mpp-parser\s*=\s*"0\.1\.1"/.test(workspaceCargo),
      "the workspace declares the reader");
    assert(/alterion-mpp-parser\s*=\s*\{\s*workspace\s*=\s*true\s*\}/.test(cargo),
      "botproject consumes the workspace dependency");
    assert(/name = "alterion-mpp-parser"/.test(lock), "Cargo.lock pins the reader");
    assert(/checksum = "040109c4fed35c6d8e7cb8cb4160933fa2927b8f21631266853cd2377a67adfe"/.test(lock),
      "the lock checksum matches the published crate");
    assert(/"cfb 0\.14\.0"/.test(lock), "the reader uses the already-locked CFB crate");
  });

  await step("the Rust importer validates the container and calls the real decoder", () => {
    assert(/alterion_mpp_parser::read_from/.test(importer), "the decoder is invoked");
    assert(/CFB_SIGNATURE/.test(importer) && /0xD0, 0xCF, 0x11, 0xE0/.test(importer),
      "the OLE/CFB signature is validated");
    assert(/CFB_HEADER_BYTES/.test(importer) && /bytes\.len\(\) < CFB_HEADER_BYTES/.test(importer),
      "a truncated container is refused");
    assert(/UnsupportedGeneration \{ found \}/.test(importer), "legacy generations are named");
    assert(/PasswordProtected/.test(importer), "password protection is handled");
    assert(/mpp_plan::plan_to_import_result/.test(importer), "decoded data is normalized");
    assert(/ImportFormat::MsProjectMpp => self\.import_ms_project_mpp/.test(dispatch),
      "the MPP format still dispatches to this importer");
  });

  await step("the guard still refuses before building a Project or persisting", () => {
    const start = importer.indexOf("fn import_ms_project_mpp");
    const end = importer.indexOf("fn import_json", start + 1);
    const body = start === -1 ? "" : importer.slice(start, end === -1 ? importer.length : end);
    assert(body.length > 0, "the importer function is present");
    assert(!/\bProject\s*\{/.test(body), "no Project literal in the guard function");
    assert(!/import_data/.test(body), "the importer never persists");
    assert(/Err\(MPP_UNSUPPORTED_MESSAGE\.to_string\(\)\)/.test(body), "an unreadable file is refused");
  });

  await step("the supported-version matrix is stated in one place", () => {
    assert(/MPP_SUPPORTED_VERSIONS: &str = "MPP14 \(Microsoft Project 2010 and later\)"/.test(plan),
      "the supported generation is explicit");
    assert(/MPP12|MPP9|MPP8|UnsupportedGeneration/.test(importer),
      "older generations are recognised by the decoder path");
    assert(/File > Save As > XML/.test(plan), "the refusal names the XML route");
    assert(/No project was created/.test(plan), "the refusal states no project was created");
    assert(/hours_per_day/.test(plan) && /minutes_per_day/.test(plan),
      "the project's working hours are carried over");
  });

  await step("relationships use source UIDs, not display row numbers", () => {
    assert(/task_uid_map/.test(plan) && /resource_uid_map/.test(plan),
      "UID maps are kept for tasks and resources");
    assert(/predecessor_id: \*predecessor_id/.test(plan), "the edge points at the UID's task");
    assert(/lag_working_ticks: Some\(ticks\)/.test(plan), "exact lag keeps source ticks");
    assert(/DependencyType::StartToStart/.test(plan) &&
      /DependencyType::FinishToFinish/.test(plan) &&
      /DependencyType::StartToFinish/.test(plan),
      "all four dependency kinds are mapped");
    assert(/booking\.units/.test(plan), "allocation units are mapped");
    assert(/is_milestone/.test(plan) && /is_summary/.test(plan), "milestone and summary rows survive");
  });

  await step("lossy fields and missing references are disclosed, not invented", () => {
    assert(/MPP_UNSUPPORTED_FIELDS/.test(plan), "unsupported constructs are disclosed");
    assert(/MPP_LOSSY_FIELDS/.test(plan), "lossy scalar fields are disclosed");
    assert(/MPP_PREDECESSOR_MISSING/.test(plan), "a missing predecessor is named");
    assert(/MPP_ASSIGNMENT_REF_MISSING/.test(plan), "a missing assignment row is named");
    assert(/MPP_TASK_NO_NAME/.test(plan) && /MPP_TASK_NO_START/.test(plan),
      "unnamed/undated rows are skipped by UID");
    assert(/options\.owner_id/.test(plan), "the owner is the authenticated caller, not the file");
  });

  await step("the existing object limits are enforced before storage", () => {
    assert(/limits::enforce_counts/.test(plan), "tasks/resources/assignments/warnings are bounded");
    assert(/MAX_IMPORT_WARNINGS/.test(plan), "the warning cap is applied");
  });

  await step("the mapping code stays panic-free", () => {
    const production = plan.split("#[cfg(test)]")[0];
    assert(!/\.unwrap\(\)/.test(production), "no unwrap in production code");
    assert(!/\.expect\(/.test(production), "no expect in production code");
    assert(!/panic!|todo!|unimplemented!/.test(production), "no panic macros");
  });

  await step("the .mpp entry is discoverable and the default picker is unchanged", () => {
    assert(/id="project-import-mpp-menu-btn"/.test(html), "the menu entry exists");
    assert(/data-i18n="project-import-mpp-action"/.test(html), "the entry is localized");
    assert(/data-i18n-title="project-import-mpp-help"/.test(html), "the supported versions are named in help");
    assert(/accept="\.xml,\.csv,\.json"/.test(html), "the default picker still excludes .mpp");
    assert(/function triggerMppImportPicker\(\)/.test(frontend), "the dedicated picker function exists");
    assert(/data-allow-mpp/.test(frontend), "the upload path is gated by the explicit entry");
    assert(/projectImportMppVersion/.test(frontend), "a server-reported generation is shown");
  });

  await step("native MPP support is versioned with MPP14 readable and write unverified", () => {
    assert(/MPP_SUPPORT_MATRIX/.test(supportMatrix), "the importer has a version matrix");
    assert((supportMatrix.match(/status: "unsupported"/g) || []).length === 6,
      "older and unverified MPP generations remain explicitly unsupported");
    assert(/id: "MPP14"[\s\S]*?status: "supported"/.test(supportMatrix),
      "MPP14 is the tested readable generation");
    assert(/id: "MPP14"[\s\S]*?write: false/.test(supportMatrix),
      "a reader does not claim native write support");
    assert(/Save as Project XML/.test(supportMatrix), "the safe alternative is recorded");
    assert(/MPP_SUPPORT_MATRIX/.test(importer) || /mpp_support/.test(importer),
      "the importer module is adjacent to the matrix");
  });

  await step("every locale ships the new MPP labels", () => {
    ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"].forEach((locale) => {
      const catalog = read("botlib/locales/" + locale + "/ui-apps-runtime.ftl");
      [
        "project-import-mpp-action",
        "project-import-mpp-help",
        "project-import-mpp-version-unsupported",
        "project-import-mpp-password",
      ].forEach((key) => {
        assert(new RegExp("^" + key + "\\s*=\\s*\\S", "m").test(catalog),
          locale + " ships " + key);
      });
    });
  });

  await step("npm test runs the #3699 contract", () => {
    assert(packageJson.scripts.test.indexOf("issue_3699_project_mpp_reader_offline.js") !== -1);
  });

  console.log("\n" + passed + " passed, " + failed + " failed");
  if (failures.length) {
    console.error("\nFailures:\n- " + failures.join("\n- "));
    process.exitCode = 1;
  }
})();
