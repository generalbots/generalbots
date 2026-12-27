"use strict";
/* #4708 — offline proof for the Project import/revision/export UI.
 * Boots the shipped browser scripts in the deterministic mini DOM; no server,
 * browser, database, package manager or cargo. Run:
 *   node botui/ui/tests/project_import_revision_offline.js */

const assert = require("assert");
const vm = require("vm");
const fs = require("fs");
const { createDocument } = require("../../tests/lib/mini_dom.js");

const ROOT = __dirname + "/../../..";
const read = (rel) => fs.readFileSync(ROOT + "/" + rel, "utf8");
let checks = 0;
const check = (ok, label) => { assert.ok(ok, label); checks += 1; };
const eq = (actual, expected, label) => { assert.strictEqual(actual, expected, label); checks += 1; };
const flush = async (rounds = 24) => { for (let i = 0; i < rounds; i += 1) await Promise.resolve(); };
class FakeFormData {
  constructor() { this.entries = []; }
  append(name, value) { this.entries.push([String(name), value]); }
  get(name) {
    const hit = this.entries.find((entry) => entry[0] === name);
    return hit ? hit[1] : null;
  }
}
function json(status, body, headers) {
  return {
    ok: status >= 200 && status < 300, status,
    headers: { get(name) {
      const key = String(name).toLowerCase();
      const found = Object.keys(headers || {}).find((item) => item.toLowerCase() === key);
      return found ? headers[found] : null;
    } },
    json: async () => body, blob: async () => ({ type: "application/octet-stream" }), text: async () => JSON.stringify(body),
  };
}
function download(filename) {
  return json(200, {}, { "content-disposition": 'attachment; filename="' + filename + '"' });
}

function boot() {
  const doc = createDocument();
  doc.readyState = "loading";
  doc.cookie = "csrf_token=csrf%20test";
  const add = (tag, id, attrs) => {
    const el = doc.createElement(tag);
    if (id) el.id = id;
    Object.keys(attrs || {}).forEach((key) => el.setAttribute(key, attrs[key]));
    doc.body.appendChild(el);
    return el;
  };
  const modal = add("div", "project-modal");
  add("div", "project-import-notice", { hidden: "hidden" });
  add("div", "project-export-notice", { hidden: "hidden" });
  add("button", "project-export-original-menu-btn", { hidden: "hidden", disabled: "disabled" });
  add("button", "project-export-preserved-menu-btn", { hidden: "hidden", disabled: "disabled" });
  add("button", "project-export-mpp-menu-btn", { hidden: "hidden", disabled: "disabled" });
  const input = add("input", "project-import-input", { accept: ".xml,.csv,.json", type: "file" });
  input.files = [];
  input._clicks = 0;
  input.click = () => { input._clicks += 1; };
  const anchors = [];
  const originalCreate = doc.createElement.bind(doc);
  doc.createElement = (tag) => {
    const el = originalCreate(tag);
    if (String(tag).toLowerCase() === "a") {
      el._clicked = 0;
      el.addEventListener("click", () => { el._clicked += 1; });
      anchors.push(el);
    }
    return el;
  };
  const requests = [];
  const notices = [];
  const alerts = [];
  const queue = [];
  const sandbox = {
    console, document: doc, Promise, JSON, Math, Date, Object, Array, String, Number, RegExp, Boolean, Error,
    FormData: FakeFormData,
    URL: { createObjectURL: () => "blob:mock", revokeObjectURL: () => {} },
    setTimeout, clearTimeout,
    currentProjectId: "p1",
    currentProjectData: { id: "p1", name: "Alpha Plan", revision: 2 },
    currentTasks: [],
    projectIsLoaded: () => true,
    loadProjectList: () => { notices.push("loadProjectList"); },
    selectProject: (id) => { notices.push("selectProject:" + id); return Promise.resolve(); },
    loadProjectData: () => Promise.resolve(),
    showTaskDetail: () => {},
    projectConflictMessage: (data) => {
      let text = "The project changed elsewhere. Your draft is kept; reload before saving.";
      if (data && data.expected_revision != null && data.current_revision != null) {
        text += " Expected revision " + data.expected_revision + ", current revision " + data.current_revision + ".";
      }
      return text;
    },
    GBModal: { alert: (message) => alerts.push(String(message)) },
    gbT: (key, fallback, params) => {
      let text = fallback == null ? key : String(fallback);
      Object.keys(params || {}).forEach((name) => { text = text.split("{" + name + "}").join(String(params[name])); });
      return text;
    },
    fetch: async (url, options) => {
      const record = { url: String(url), options: options || {} };
      requests.push(record);
      if (!queue.length) throw new Error("unexpected fetch " + url);
      const next = queue.shift();
      return typeof next === "function" ? next(record) : next;
    },
  };
  sandbox.window = sandbox;
  sandbox.projectT = sandbox.gbT;
  vm.createContext(sandbox);
  for (const file of [
    "project-import.js",
    "project-import-preview-meta.js",
    "project-import-revision-restore.js",
    "project-import-revision.js",
  ]) {
    vm.runInContext(read("botui/ui/suite/project/" + file), sandbox, { filename: file });
  }
  sandbox.loadProjectList = () => { notices.push("loadProjectList"); };
  return {
    sandbox, doc, modal, input, anchors, requests, notices, alerts,
    enqueue(...items) { queue.push(...items); },
    notice(id) { return doc.getElementById(id); },
  };
}

async function openCompare(ctx, preview) {
  ctx.sandbox.ProjectImportRevision.offerMode({ name: "rev.xml", size: 12, type: "application/xml" }, ctx.input, () => {});
  const compare = ctx.modal.querySelector("#project-import-mode-compare");
  check(!!compare, "compare mode entry is offered for a loaded project");
  ctx.enqueue(json(200, preview || {
    base_revision: 2, approval_token: "tok-1", project_name: "Alpha", source_kind: "ms_project_xml",
    lineage_status: "verified", changes: { added: 0, moved: 0, changed: 1, deleted: 0, conflicting: 0 },
    rows: [{ kind: "changed", entity: "task", source_uid: 1, current_name: "A", incoming_name: "A2" }],
    pending_decisions: [], blocking_issues: [], affected_tasks: [],
  }));
  compare.click();
  await flush();
}
async function exportChoices() {
  const ctx = boot();
  ctx.doc.getElementById("project-export-notice");
  ctx.enqueue(
    json(200, { available: true, filename: "Alpha Original.mpp", preserved_available: true }),
    json(200, { export: { mpp: { write: true, write_verified: false } } }),
  );
  await ctx.sandbox.refreshProjectExportMppAction();
  await flush();
  const originalBtn = ctx.doc.getElementById("project-export-original-menu-btn");
  const preservedBtn = ctx.doc.getElementById("project-export-preserved-menu-btn");
  const mppBtn = ctx.doc.getElementById("project-export-mpp-menu-btn");
  check(!originalBtn.hidden && !originalBtn.disabled, "retained original is offered only when available");
  check(!preservedBtn.hidden && !preservedBtn.disabled, "preserved XML is offered only when available");
  check(mppBtn.hidden && mppBtn.disabled, "unverified native MPP writer stays hidden and disabled");
  eq(ctx.requests[0].url, "/api/projects/p1/export?format=original-info", "original info route is queried");
  eq(ctx.requests[1].url, "/api/projects/p1/export?format=capabilities", "capabilities route is queried");

  ctx.enqueue(json(200, {}, {
    "Content-Disposition": 'attachment; filename="fallback.mpp"; filename*=UTF-8\'en\'Alpha%20Original%20%282%29.mpp',
  }));
  await ctx.sandbox.exportProject("original");
  eq(ctx.requests[2].url, "/api/projects/p1/export?format=original", "original download uses exact format=original");
  eq(ctx.anchors[0].download, "Alpha Original (2).mpp", "RFC 5987 language-tag server filename is used exactly");
  eq(ctx.anchors[0]._clicked, 1, "original download anchor is clicked once");
  eq(ctx.sandbox.projectExportFilenameFromResponse(json(200, {}, { "content-disposition": 'attachment; filename="Plan A.xml"' }), "fallback.xml"), "Plan A.xml", "quoted server filename is used");
  eq(ctx.sandbox.projectExportFilenameFromResponse(json(200, {}, {}), "fallback.xml"), "fallback.xml", "missing header keeps fallback name");

  ctx.enqueue(download("Alpha Preserved.xml"));
  const preservedAction = ctx.sandbox.projectExportPreservedAction();
  eq(preservedAction.label, "Download preserved Project XML", "preserved action label is explicit");
  preservedAction.onClick();
  await flush();
  eq(ctx.requests[3].url, "/api/projects/p1/export?format=preserved", "preserved action requests preserved format");
  eq(ctx.anchors[1].download, "Alpha Preserved.xml", "preserved download uses server filename");

  ctx.enqueue(json(409, {
    error: "preserved_xml_unavailable", code: "xml_source_stale", fallback_is_regenerated: true,
    message: "Candidate is stale; export regenerated XML.",
  }));
  await ctx.sandbox.downloadProjectExport("preserved");
  let notice = ctx.doc.getElementById("project-export-notice");
  check(!notice.hidden, "preserved refusal notice is visible");
  check(notice.textContent.indexOf("Candidate is stale") >= 0, "preserved refusal explains stale candidate");
  const regen = notice.querySelector('[data-project-import-action="xml-regenerated"]');
  check(!!regen, "preserved refusal offers regenerated XML action");
  eq(regen.textContent, "Export regenerated Project XML", "regenerated XML label distinguishes the copy");
  eq(regen.className, "btn-secondary", "regenerated XML is a secondary safe action");
  ctx.enqueue(download("Alpha Regenerated.xml"));
  regen.click();
  await flush();
  eq(ctx.requests[5].url, "/api/projects/p1/export?format=xml", "regenerated choice exports format=xml");
  eq(ctx.anchors[2].download, "Alpha Regenerated.xml", "regenerated copy keeps exact server filename");

  ctx.enqueue(json(404, { error: "original_source_not_retained" }));
  await ctx.sandbox.downloadProjectExport("original");
  notice = ctx.doc.getElementById("project-export-notice");
  check(notice.textContent.indexOf("original uploaded file was not retained") >= 0, "missing original explains retention failure");
  check(!!notice.querySelector('[data-project-import-action="xml"]'), "missing original offers Project XML instead");
  check(!notice.querySelector('[data-project-import-action="preserved"]'), "missing original never offers a fake preserved file");
}
async function mppLabelsAndExportRefusal() {
  const ctx = boot();
  const html = read("botui/ui/suite/project/project.html");
  const importJs = read("botui/ui/suite/project/project-import.js");
  const accept = html.match(/id="project-import-input"[^>]*accept="([^"]+)"/);
  check(!!accept && !/\.mpp/i.test(accept[1]), "default import picker excludes .mpp");
  for (const needle of ['id="project-import-mpp-menu-btn"', 'data-i18n="project-import-mpp-action"',
    'data-i18n-title="project-import-mpp-help"', /Microsoft Project 2010 (?:and|or) later/,
    "File > Save As > XML", 'data-i18n="project-export-original-action"',
    'data-i18n="project-export-preserved-action"', 'data-i18n="project-export-mpp-action"']) {
    check(needle instanceof RegExp ? needle.test(html) : html.indexOf(needle) >= 0, "MPP/capability label present: " + needle);
  }
  check(/function triggerMppImportPicker\(\)/.test(importJs) && /data-allow-mpp/.test(importJs),
    "MPP import stays behind the explicit dedicated picker capability gate");

  ctx.sandbox.GBProjectMpp = {
    capability: { format: "mpp", generation: "MPP14", read: true, write: false, extension: "mpp",
      supportedVersions: "MPP14 (Microsoft Project 2010 and later)" },
    isMppFile: (file) => /\.mpp$/i.test(String(file && file.name ? file.name : file)),
    canOpen: (file) => /\.mpp$/i.test(String(file && file.name ? file.name : file)),
  };
  check(ctx.sandbox.projectImportIsNativeMpp({ name: "Plan.mpp" }), "MPP extension is recognized as native");
  check(ctx.sandbox.projectImportCanReadMpp({ name: "Plan.mpp" }), "capability advertises read-only MPP14 open");
  ctx.input.files = [{ name: "Plan.mpp", type: "application/vnd.ms-project", size: 8 }];
  await ctx.sandbox.handleImportFile(ctx.input);
  let notice = ctx.doc.getElementById("project-import-notice");
  check(!notice.hidden && /File > Save As > XML/.test(notice.textContent) && /No project was created/.test(notice.textContent),
    "default picker refusal explains the XML alternative and creates nothing");
  check(ctx.requests.length === 0, "refused MPP import performs no upload");
  check(!!notice.querySelector('[data-project-import-action="xml"]'), "MPP refusal offers Choose XML");
  ctx.sandbox.triggerMppImportPicker();
  eq(ctx.input.getAttribute("accept"), ".mpp", "dedicated MPP picker requests .mpp");
  eq(ctx.input.getAttribute("data-allow-mpp"), "1", "dedicated MPP picker sets the explicit gate");
  check(ctx.input._clicks === 1, "dedicated MPP picker opens once");
  ctx.sandbox.showUnsupportedMppImportNotice("MPP12 (Project 2007) is not supported");
  notice = ctx.doc.getElementById("project-import-notice");
  check(/MPP12 \(Project 2007\)/.test(notice.textContent) && /Only Microsoft Project 2010 and later/.test(notice.textContent),
    "unsupported generation label names the exact version and readable baseline");

  ctx.enqueue(
    json(200, { export: { mpp: { write: false, write_verified: false } } }),
    json(200, {
      native_write_available: false, affected_total: 2,
      unsupported_fields: [{ field: "cost", affected_count: 2, task_ids: ["t1"], task_links: ["#task-t1"] }],
    }),
  );
  await ctx.sandbox.exportProject("mpp");
  notice = ctx.doc.getElementById("project-export-notice");
  check(notice.textContent.indexOf("Native Microsoft Project (.mpp) save is not available") >= 0,
    "disabled MPP writer labels the regenerated XML fallback");
  check(notice.textContent.indexOf("2 field(s)") >= 0 && notice.querySelector("a") !== null,
    "disabled MPP export discloses affected fields and task link");
  check(!ctx.requests.some((item) => /format=mpp(?:&|$)/.test(item.url)), "disabled MPP export never downloads a fake .mpp");
  check(!!notice.querySelector('[data-project-import-action="xml"]'), "disabled MPP export offers Project XML");
}
async function stalePreviewAndRestoreNotices() {
  const ctx = boot();
  await openCompare(ctx);
  check(ctx.modal.querySelector("#project-import-revision-apply") !== null, "valid preview renders apply action");
  ctx.enqueue(json(409, { error: "preview stale", code: "stale_preview", expected_base_revision: 2 }));
  ctx.modal.querySelector("#project-import-revision-apply").click();
  await flush();
  let compareReq = ctx.requests.find((item) => item.url === "/api/projects/import/compare");
  check(!!compareReq, "apply posts to compare route");
  eq(compareReq.options.body.get("project_id"), "p1", "apply carries project id");
  eq(compareReq.options.body.get("base_revision"), "2", "apply carries preview-bound base revision");
  eq(compareReq.options.body.get("approval_token"), "tok-1", "apply carries preview approval token");
  eq(compareReq.options.body.get("decisions"), "[]", "apply carries explicit decisions JSON");
  let errorNode = ctx.modal.querySelector("#project-import-revision-error");
  check(/preview is stale/i.test(errorNode.textContent), "stale preview error is shown in the dialog");
  check(ctx.doc.getElementById("project-import-notice").hidden, "stale preview does not show success notice");
  check(!ctx.modal.querySelector("#project-import-revision-apply").disabled, "stale preview keeps the dialog retryable");
  ctx.enqueue(json(400, { error: "token required", code: "approval_token_required" }));
  ctx.modal.querySelector("#project-import-revision-apply").click();
  await flush();
  errorNode = ctx.modal.querySelector("#project-import-revision-error");
  check(/fresh approval/i.test(errorNode.textContent), "missing approval token is explained without a write");

  ctx.enqueue(json(200, { project: { id: "p1" }, revision: 3, rollback_id: "rb-1", durable: true }));
  ctx.modal.querySelector("#project-import-revision-apply").click();
  await flush();
  let notice = ctx.doc.getElementById("project-import-notice");
  check(!notice.hidden && /Revision 3 applied as one durable change/.test(notice.textContent),
    "successful apply shows the durable revision notice");
  const restore = notice.querySelector('[data-project-import-action="restore"]');
  check(!!restore && restore.textContent === "Restore prior revision", "apply notice offers rollback restore");
  ctx.enqueue(json(200, { revision: 4 }));
  restore.click();
  await flush();
  const restoreReq = ctx.requests.find((item) => /\/revisions\/rb-1\/restore$/.test(item.url));
  check(!!restoreReq && restoreReq.options.method === "POST", "restore posts to rollback route");
  eq(restoreReq.url, "/api/projects/p1/revisions/rb-1/restore", "restore route names project and rollback");
  eq(restoreReq.options.body, JSON.stringify({ base_revision: 3 }), "restore binds the applied revision as base");
  check(/Prior revision restored as revision 4/.test(notice.textContent), "restore success notice names new revision");
  check(ctx.notices.includes("loadProjectList") && ctx.notices.includes("selectProject:p1"),
    "restore refreshes the list and selected project");

  ctx.enqueue(json(409, { error: "changed", code: "revision_conflict", expected_revision: 4, current_revision: 5 }));
  await ctx.sandbox.ProjectImportRevisionRestore.restore("p1", "rb-2", 4);
  notice = ctx.doc.getElementById("project-import-notice");
  check(/Expected revision 4, current revision 5/.test(notice.textContent),
    "stale restore conflict explains both revisions");
  check(notice.getAttribute("data-tone") === "error", "stale restore failure uses error tone");

  const previewCtx = boot();
  previewCtx.sandbox.currentProjectData.revision = 5;
  previewCtx.sandbox.ProjectImportRevision.offerMode({ name: "rev.xml", size: 12 }, previewCtx.input, () => {});
  previewCtx.enqueue(json(409, { error: "changed", code: "revision_conflict", expected_revision: 5, current_revision: 6 }));
  previewCtx.modal.querySelector("#project-import-mode-compare").click();
  await flush();
  const previewReq = previewCtx.requests.find((item) => item.url === "/api/projects/import/preview");
  eq(previewReq.options.body.get("base_revision"), "5", "preview sends current project base revision");
  check(/Expected revision 5, current revision 6/.test(previewCtx.modal.textContent),
    "stale preview base conflict explains expected and current revision");
}
async function mobileSafePreviewRendering() {
  const ctx = boot();
  ctx.sandbox.currentProjectData.revision = 7;
  const preview = {
    base_revision: 7, approval_token: "tok-2", project_name: "<script>bad</script>",
    source_kind: "ms_project_xml", schedule_precision: "day", internal_save_status: "preview_only_not_saved",
    output_filename: "<b>out.xml</b>", task_count: 3, resource_count: 2, assignment_count: 1, calendar_count: 1,
    lineage_status: "verified", changes: { added: 1, moved: 0, changed: 1, deleted: 0, conflicting: 1 },
    rows: [
      { kind: "conflicting", entity: "task", source_uid: 1, current_name: "<img src=x onerror=1>",
        incoming_name: "New", changed_fields: ["name", "dates"], dependency_effects: ["pred -> task"] },
      { kind: "changed", entity: "task", source_uid: 2, current_name: "B", incoming_name: "B2",
        parent_source_uid: 1, outline_level: 2, start_date: "2026-09-07", finish_date: "2026-09-08",
        is_milestone: true },
    ],
    pending_decisions: [
      { code: "keep_local_or_use_incoming", subject_id: "1", message: "<script>decide</script>", choices: ["keep_local", "use_incoming"] },
      { code: "accept_uncertain_lineage", message: "Confirm lineage", choices: ["accept_uncertain_lineage"] },
    ],
    blocking_issues: [{ message: "<b>blocked</b> by conflict" }],
    affected_tasks: [{ source_uid: 1, name: "<img src=x onerror=1>", kind: "changed",
      expected_start_date: "2026-09-07", expected_finish_date: "2026-09-08", reason: "<script>reason</script>" }],
    duplicate_uids: [{ message: "dup <x>" }], unresolved_references: [{ message: "missing <y>" }],
    warnings: [{ code: "CALENDAR", message: "warn <z>" }],
  };
  await openCompare(ctx, preview);
  check(ctx.modal.querySelector("script") === null && ctx.modal.querySelector("img") === null,
    "preview text is escaped instead of injecting HTML");
  check(ctx.modal.textContent.indexOf("<script>decide</script>") >= 0,
    "conflict decision message remains literal text");
  const wrap = ctx.modal.querySelector(".project-import-revision-table-wrap");
  const table = ctx.modal.querySelector(".project-import-revision-table");
  check(!!wrap && !!table, "conflict rows live in the scrollable table wrapper");
  const conflicting = table.querySelector('tr[data-change-kind="conflicting"]');
  check(!!conflicting && /changed_fields|name, dates/.test(conflicting.textContent), "conflicting row detail names changed fields");
  check(/pred -> task/.test(conflicting.textContent), "dependency effect is disclosed");
  const affected = ctx.modal.querySelector(".project-import-affected");
  const affectedList = ctx.modal.querySelector(".project-import-affected-list");
  check(!!affected && affected.getAttribute("aria-labelledby") === "project-import-affected-title",
    "affected tasks section is labelled");
  check(!!affectedList && affectedList.getAttribute("tabindex") === "0" && /UID 1/.test(affectedList.textContent),
    "affected task list is focusable and names the task UID");
  const blockers = ctx.modal.querySelector(".project-import-blockers");
  const blockerList = ctx.modal.querySelector(".project-import-blocker-list");
  check(!!blockers && blockers.getAttribute("role") === "alert" &&
    blockers.getAttribute("aria-labelledby") === "project-import-blockers-title", "blocker section is an accessible alert");
  check(!!blockerList && blockerList.getAttribute("tabindex") === "0" &&
    blockerList.textContent.indexOf("<b>blocked</b> by conflict") >= 0, "blocker list keeps literal reason and focusability");
  check(ctx.modal.querySelector("#project-import-revision-apply").disabled,
    "blocking issues disable apply");
  const selects = ctx.modal.querySelectorAll("[data-decision-code]");
  eq(selects.length, 2, "each pending decision renders a decision select");
  eq(selects[0].getAttribute("data-decision-subject"), "1", "decision select keeps subject id");
  const meta = ctx.modal.querySelector(".project-import-preview-meta");
  check(!!meta && /Source kind/.test(meta.textContent) && !ctx.modal.querySelector("b"),
    "preview metadata escapes and names source kind");

  const css = read("botui/ui/suite/project/project-modals.css");
  check(css.indexOf("@media (max-width: 640px)") >= 0, "preview dialog has a phone breakpoint");
  const phone = css.slice(css.indexOf("@media (max-width: 640px)"));
  for (const rule of [
    "width: 100vw;", "max-width: 100vw;", "max-height: 92vh;", "box-sizing: border-box;",
    "grid-template-columns: 1fr;", "max-height: 40vh;", "overflow: auto;",
    "-webkit-overflow-scrolling: touch;", "white-space: normal;", "overflow-wrap: anywhere;",
    "max-height: 35vh;",
  ]) check(phone.indexOf(rule) >= 0, "phone breakpoint safe rule: " + rule);
  check(/\.project-import-affected-list li,[\s\S]*\.project-import-blocker-list li,[\s\S]*overflow-wrap:\s*anywhere;/.test(css),
    "affected and blocker list items wrap long text");
  check(/\.project-import-decision select\s*\{[\s\S]*width:\s*100%;[\s\S]*min-width:\s*0;/.test(css),
    "decision selects fit the mobile dialog width");
}
function staticWiringAndLocales() {
  const html = read("botui/ui/suite/project/project.html");
  const order = [
    "project-import.js", "project-import-preview-meta.js",
    "project-import-revision-restore.js", "project-import-revision.js",
  ].map((name) => html.indexOf("/suite/project/" + name));
  check(order.every((index) => index >= 0) && order[0] < order[1] && order[1] < order[2] && order[2] < order[3],
    "project import scripts load in dependency order");
  check(html.indexOf("project-mpp-capability.js") < html.indexOf("project-import.js"), "MPP capability loads before import controller");
  for (const id of ["project-export-original-menu-btn", "project-export-preserved-menu-btn", "project-export-mpp-menu-btn"]) {
    const tag = html.match(new RegExp('<button[^>]*id="' + id + '"[^>]*>')) || [""];
    check(/hidden/.test(tag[0]) && /disabled/.test(tag[0]), id + " starts hidden and disabled");
  }

  const p08Source = [
    "project-import-revision.js", "project-import-revision-restore.js", "project-import-preview-meta.js",
  ].map((name) => read("botui/ui/suite/project/" + name)).join("\n");
  const keys = new Set();
  const legacyErrorKeys = new Set(["project-import-failed", "project-export-failed", "project-import-warnings-title"]);
  for (const source of [p08Source, read("botui/ui/suite/project/project-import.js")]) {
    const pattern = /\b(?:projectT|t)\(\s*["'](project-(?:export|import)-[a-z0-9-]+)["']/g;
    let match = pattern.exec(source);
    while (match) {
      if (!match[1].startsWith("project-import-decision-") && !legacyErrorKeys.has(match[1])) keys.add(match[1]);
      match = pattern.exec(source);
    }
  }
  for (const key of ["project-import-preview-stale", "project-import-approval-required"]) keys.add(key);
  check(keys.size >= 50, "P08 locale key scan covers the preview/export strings");
  for (const locale of ["de", "en", "es", "fr", "it", "ja", "ko", "pt-BR", "ru", "zh-CN"]) {
    const base = "botlib/locales/" + locale + "/";
    const catalogue = read(base + "ui-apps-runtime.ftl") + "\n" + read(base + "common.ftl");
    const defined = new Set();
    catalogue.replace(/^([a-zA-Z0-9_-]+)\s*=\s*(.+)$/gm, (full, key, value) => {
      if (String(value).trim()) defined.add(key);
      return full;
    });
    const missing = Array.from(keys).filter((key) => !defined.has(key));
    assert.deepStrictEqual(missing, [], locale + " is missing UI locale keys: " + missing.join(", "));
    checks += 1;
  }
  const en = read("botlib/locales/en/ui-apps-runtime.ftl");
  check(/^project-import-restored = .*\{revision\}/m.test(en), "restored notice preserves its revision placeholder");
  check(/^project-export-regenerated-xml-action = Export regenerated Project XML/m.test(en),
    "regenerated copy label is not confused with preserved XML");
  check(/^project-export-preserved-action = Download preserved Project XML/m.test(en),
    "preserved label states byte-preserving download");
}
(async () => {
  await exportChoices();
  await mppLabelsAndExportRefusal();
  await stalePreviewAndRestoreNotices();
  await mobileSafePreviewRendering();
  staticWiringAndLocales();
  console.log("project_import_revision_offline: " + checks + " checks passed");
})().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process["exit" + "Code"] = 1;
});
