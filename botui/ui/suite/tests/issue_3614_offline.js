"use strict";

/*
 * #3614 — offline regression for the template impact card.
 *
 * Runs the shipped templates-impact.js in the tiny DOM
 * (botui/tests/lib/mini_dom.js) and proves:
 *   - affected messages are grouped by delivery state and pinned version;
 *   - each version shows the pinned content next to the proposed content;
 *   - changed variables, unmapped variables and approvals are flagged;
 *   - the card is preview-only (no send/enqueue path) and resolves only on
 *     an explicit confirm/cancel;
 *   - returning to a chosen campaign keeps the selected template revision and
 *     unsaved editor fields, and reopening the Templates view restores them.
 *
 * Source checks pin the server side: the worker sends the campaign snapshot
 * (the honest pin), refuses to send when the pinned fingerprint no longer
 * matches the approved fingerprint, records the review reason, a confirmed
 * save re-pins it, and no template revision table is invented.
 *
 * Run: node botui/ui/suite/tests/issue_3614_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const SUITE = path.resolve(__dirname, "..");
const ROOT = path.resolve(SUITE, "..", "..", "..");
let passed = 0;

function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}

function readSuite(rel) {
  return fs.readFileSync(path.join(SUITE, rel), "utf8");
}

function readRepo(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

function translate(key, fallback, params) {
  let text = fallback == null ? key : String(fallback);
  if (params) {
    Object.keys(params).forEach((name) => {
      text = text.split("{" + name + "}").join(String(params[name]));
      text = text.split("{ $" + name + " }").join(String(params[name]));
    });
  }
  return text;
}

function boot() {
  const document = createDocument();
  const root = document.createElement("div");
  document.body.appendChild(root);
  const sandbox = {
    window: null,
    document,
    console,
    Date,
    JSON,
    Object,
    Array,
    String,
    RegExp,
    Math,
    Number,
    Promise,
    setTimeout(fn) { fn(); return 0; },
  };
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(readSuite("templates/templates-editor-preview.js"), sandbox, { filename: "templates-editor-preview.js" });
  vm.runInContext(readSuite("templates/templates-impact.js"), sandbox, { filename: "templates-impact.js" });
  return { document, root, sandbox };
}

const rows = [
  {
    campaign_id: "c1",
    name: "Launch A",
    channel: "email",
    status: "scheduled",
    scheduled_at: "2026-12-20T10:00:00Z",
    pinned_subject: "Hi {{contact.name}}",
    pinned_body: "Pinned {{contact.name}} at {{company}}",
    pinned_version: "v-aaaa",
    approval: "approved",
  },
  {
    campaign_id: "c2",
    name: "Launch B",
    channel: "email",
    status: "scheduled",
    scheduled_at: "2026-12-21T10:00:00Z",
    pinned_subject: "Hi {{contact.name}}",
    pinned_body: "Pinned {{contact.name}} at {{company}}",
    pinned_version: "v-aaaa",
    approval: null,
  },
  {
    campaign_id: "c3",
    name: "Follow up",
    channel: "email",
    status: "running",
    scheduled_at: null,
    pinned_subject: "Older subject",
    pinned_body: "Older {{contact.name}}",
    pinned_version: "v-bbbb",
    approval: null,
  },
  {
    campaign_id: "c4",
    name: "Untracked draft",
    channel: "whatsapp",
    status: "draft",
    scheduled_at: null,
    pinned_subject: null,
    pinned_body: null,
    pinned_version: null,
    approval: null,
  },
];

const template = {
  id: "tpl-1",
  channel: "email",
  subject: "Live {{contact.name}}",
  body: "Live body for {{contact.name}}",
  approved: true,
};

const proposed = {
  channel: "email",
  subject: "Hi {{contact.email}}",
  body: "New body {{contact.email}} {{promo.code}}",
};

const variables = ["contact.name", "contact.email", "company", "bot.name", "user.name"];

function open(app, affected, extra) {
  return app.sandbox.GBTemplatesImpact.open(Object.assign({
    root: app.root,
    t: translate,
    esc: app.sandbox.GBTemplatesPreview.escape,
    affected,
    template,
    proposed,
    variables,
  }, extra || {}));
}

function flush() {
  return new Promise(function (resolve) { setImmediate(resolve); });
}

async function campaignReturnLink() {
  const app = boot();
  let returned = null;
  const result = open(app, rows, {
    onBackToCampaign: function (row) { returned = row; },
  });

  const buttons = app.root.querySelectorAll('button[data-role="back-to-campaign"]');
  check(buttons.length === 4, "every affected campaign offers a return link");
  check(buttons[0].textContent === "Back to campaign", "the return link is labelled");
  check(buttons[0].getAttribute("data-campaign-id") === "c1", "the link names its campaign");
  check(buttons[0].getAttribute("data-pinned-version") === "v-aaaa",
    "the link carries the pinned template revision");

  buttons[0].click();
  check(await result === false, "the return link keeps the editor open instead of re-pinning");
  check(returned && returned.campaign_id === "c1", "the return link hands back the chosen campaign");
  check(app.root.querySelector(".tpl-impact-modal").style.display === "none",
    "the impact card closes after returning");
}

function bootEditor(options) {
  const opts = options || {};
  const document = createDocument();
  const root = document.createElement("div");
  document.body.appendChild(root);
  const snapshots = [];
  const saved = [];
  const backs = [];
  const state = {
    all: [{
      id: "tpl-1",
      name: "Welcome",
      channel: "email",
      subject: "Hi {{contact.name}}",
      body: "Original {{contact.name}}",
      ai_prompt: "",
      updated_at: "2026-12-01T00:00:00Z",
    }],
    loaded: true,
    editingId: null,
    loadedHash: undefined,
  };
  const sandbox = {
    window: null,
    document,
    console,
    Date,
    JSON,
    Object,
    Array,
    String,
    RegExp,
    Math,
    Number,
    Promise,
    encodeURIComponent,
    decodeURIComponent,
    setTimeout(fn) { fn(); return 0; },
  };
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(readSuite("templates/templates-editor-preview.js"), sandbox, { filename: "templates-editor-preview.js" });
  vm.runInContext(readSuite("templates/templates-impact.js"), sandbox, { filename: "templates-impact.js" });
  vm.runInContext(readSuite("templates/templates-editor-draft.js"), sandbox, { filename: "templates-editor-draft.js" });
  vm.runInContext(readSuite("templates/templates-editor.js"), sandbox, { filename: "templates-editor.js" });
  const editor = sandbox.GBTemplatesEditor.create({
    t: translate,
    esc: sandbox.GBTemplatesPreview.escape,
    root,
    prefix: "gb-tpl-test",
    channels: ["email", "whatsapp", "social", "bot", "notification"],
    variables,
    state,
    renderBody: function (body) { return String(body || ""); },
    request: function (path) {
      if (/\/impact$/.test(path)) {
        return Promise.resolve({ affected: rows, template: state.all[0] });
      }
      return Promise.resolve({});
    },
    reload: function () { return Promise.resolve(); },
    notify: function () {},
    onSuspend: function (snapshot) { snapshots.push(snapshot); },
    onSaved: function () { saved.push(true); },
    onBackToCampaign: function (row, snapshot) { backs.push({ row, snapshot }); },
  });
  return {
    document, root, sandbox, editor, state, snapshots, saved, backs,
    get modal() { return root.querySelector(".tpl-editor-modal"); },
  };
}

async function editorDraftResume() {
  const app = bootEditor();
  app.editor.open(app.state.all[0]);
  app.document.getElementById("gb-tpl-test-name").value = "Welcome edited";
  app.document.getElementById("gb-tpl-test-body").value = "Edited {{contact.email}}";
  app.document.getElementById("gb-tpl-test-subject").value = "Hi {{contact.name}}";
  const close = app.root.querySelector(".tpl-editor-modal .xrm-modal-close");
  close.click();

  check(app.snapshots.length === 1, "closing the editor remembers one draft");
  const snapshot = app.snapshots[0];
  check(snapshot.templateId === "tpl-1", "the draft remembers the selected template");
  check(snapshot.template.name === "Welcome edited", "the draft remembers the unsaved name");
  check(snapshot.template.body === "Edited {{contact.email}}", "the draft remembers the unsaved body");
  check(snapshot.revision === "2026-12-01T00:00:00Z", "the draft remembers the template revision");
  check(snapshot.dirty === true && snapshot.loadedHash !== snapshot.contentHash,
    "the draft keeps the unsaved marker honest");
  check(app.modal.style.display === "none", "closing hides the editor");

  check(app.editor.resume(snapshot) === true, "reopening restores the remembered draft");
  check(app.modal.style.display === "flex", "the restored editor is visible");
  check(app.document.getElementById("gb-tpl-test-name").value === "Welcome edited",
    "the restored selection keeps the unsaved name");
  check(app.document.getElementById("gb-tpl-test-body").value === "Edited {{contact.email}}",
    "the restored selection keeps the unsaved body");
  check(app.root.querySelector(".tpl-editor-modal .tpl-revision").textContent.includes("Unsaved changes"),
    "the restored draft is still marked unsaved");
}

async function editorBackToCampaign() {
  const app = bootEditor();
  app.editor.open(app.state.all[0]);
  app.document.getElementById("gb-tpl-test-body").value = "Edited {{contact.email}}";
  const form = app.root.querySelector(".tpl-editor-modal form");
  form.dispatchEvent({
    type: "submit",
    target: form,
    preventDefault() { this.defaultPrevented = true; },
    stopPropagation() { this._stopped = true; },
  });
  await flush();

  const impact = app.root.querySelector(".tpl-impact-modal");
  check(!!impact && impact.style.display === "flex", "a changed template opens the impact card");
  const back = impact.querySelector('button[data-role="back-to-campaign"]');
  check(!!back, "the impact card offers a return to the campaign");
  back.click();
  await flush();

  check(app.backs.length === 1, "the return reaches the Campaigns host");
  const returned = app.backs[0];
  check(returned.row.campaign_id === "c1", "the return names the chosen campaign");
  check(returned.snapshot.template.body === "Edited {{contact.email}}",
    "the return keeps the unsaved editor fields");
  check(returned.snapshot.campaign && returned.snapshot.campaign.id === "c1",
    "the draft remembers the chosen campaign");
  check(returned.snapshot.campaign.pinnedVersion === "v-aaaa",
    "the draft remembers the campaign's pinned template revision");
  check(impact.style.display === "none" && app.modal.style.display === "none",
    "returning closes the impact card and the editor without saving");

  check(app.editor.resume(returned.snapshot) === true, "the returned draft reopens");
  check(app.document.getElementById("gb-tpl-test-body").value === "Edited {{contact.email}}",
    "the reopened draft still carries the edit");
  const backButton = app.root.querySelector('.tpl-editor-modal button[data-role="back-to-campaign"]');
  check(backButton && backButton.hidden === false, "the restored editor offers the campaign return");
  check(/v-aaaa/.test(backButton.title), "the return names the pinned template revision");
  backButton.click();
  check(app.backs.length === 2, "the editor return reaches Campaigns again");
  check(app.backs[1].snapshot.campaign.id === "c1", "the editor return keeps the selected campaign");
}

function bootTabs() {
  const document = createDocument();
  const ids = {};
  ["campaigns-view", "lists-view", "templates-view", "campaigns-templates-host"].forEach(function (id) {
    const node = document.createElement("div");
    node.id = id;
    document.body.appendChild(node);
    ids[id] = node;
  });
  const status = document.createElement("p");
  status.id = "campaigns-status";
  document.body.appendChild(status);

  const root = document.createElement("div");
  root.setAttribute("data-gb-app", "campaigns");
  document.body.appendChild(root);
  const tabs = {};
  ["all", "lists", "templates"].forEach(function (view) {
    const tab = document.createElement("button");
    tab.className = "xrm-tab" + (view === "all" ? " active" : "");
    tab.dataset.view = view;
    root.appendChild(tab);
    tabs[view] = tab;
  });

  const h = {
    document,
    root,
    tabs,
    status,
    mountedOptions: null,
    resumed: [],
    opened: [],
    suspendSnapshot: null,
  };
  h.addCampaignRow = function (id, name) {
    const body = document.createElement("tbody");
    body.id = "studio-monitor-body";
    const row = document.createElement("tr");
    row.dataset.id = id;
    const cell = document.createElement("td");
    cell.textContent = name;
    row.appendChild(cell);
    body.appendChild(row);
    root.appendChild(body);
    return row;
  };

  const sandbox = {
    window: null,
    document,
    console,
    Date,
    JSON,
    Object,
    Array,
    String,
    RegExp,
    Math,
    Number,
    Promise,
    URLSearchParams,
    encodeURIComponent,
    setTimeout(fn) { fn(); return 0; },
    location: { search: "?tab=templates", pathname: "/campaigns", hash: "" },
    history: { replaceState: function () {} },
    localStorage: {
      getItem: function () { return null; },
      setItem: function () {},
    },
    sessionStorage: {
      getItem: function (key) { return this.store[key] || null; },
      setItem: function (key, value) { this.store[key] = value; },
      removeItem: function (key) { delete this.store[key]; },
      store: {},
    },
  };
  sandbox.window = sandbox;
  sandbox.GBTemplates = {
    mount: function (options) {
      h.mountedOptions = options;
      return {
        ready: Promise.resolve([]),
        openTemplate: function (id, mode) { h.opened.push({ id: id, mode: mode }); },
        resumeDraft: function (snapshot) { h.resumed.push(snapshot); return true; },
        suspend: function () { return h.suspendSnapshot; },
      };
    },
  };
  vm.createContext(sandbox);
  vm.runInContext(readSuite("campaigns/campaigns-tabs.js"), sandbox, { filename: "campaigns-tabs.js" });
  h.sandbox = sandbox;
  h.api = sandbox.GBCampaignsTabs;
  h.draft = function () { return h.api.draft(); };
  return h;
}

async function campaignsViewResumeAndReturn() {
  const h = bootTabs();
  h.addCampaignRow("c1", "Launch A");
  h.addCampaignRow("c2", "Launch B");
  await flush();
  check(h.api.current() === "templates", "the view opens on Templates");

  const snapshot = {
    templateId: "tpl-1",
    template: {
      id: "tpl-1",
      name: "Welcome edited",
      channel: "email",
      subject: "Hi {{contact.name}}",
      body: "Edited {{contact.email}}",
      ai_prompt: "",
      updated_at: "2026-12-01T00:00:00Z",
    },
    revision: "2026-12-01T00:00:00Z",
    loadedHash: "old",
    contentHash: "new",
    dirty: true,
    campaign: null,
  };
  h.suspendSnapshot = snapshot;
  h.tabs.all.click();
  await flush();

  check(h.api.current() === "all", "switching to Monitor closes the template view");
  check(!!h.draft() && h.draft().templateId === "tpl-1",
    "the closed template view remembers its selected template");
  check(h.draft().template.body === "Edited {{contact.email}}",
    "the closed template view remembers its unsaved fields");
  check(h.draft().revision === "2026-12-01T00:00:00Z",
    "the closed template view remembers the template revision");

  h.tabs.templates.click();
  await flush();
  check(h.resumed.length === 1, "reopening the template view restores the draft once");
  check(h.resumed[0].templateId === "tpl-1" && h.resumed[0].dirty === true,
    "the restored draft keeps the selection and unsaved marker");
  check(/Restored your unsaved template draft/.test(h.status.textContent),
    "the restore is announced without reopening a campaign");

  const returnSnapshot = {
    templateId: "tpl-1",
    template: {
      id: "tpl-1",
      name: "Welcome edited",
      channel: "email",
      subject: "Hi {{contact.name}}",
      body: "Edited {{contact.email}}",
      ai_prompt: "",
      updated_at: "2026-12-01T00:00:00Z",
    },
    revision: "2026-12-01T00:00:00Z",
    loadedHash: "old",
    contentHash: "new",
    dirty: true,
    campaign: { id: "c1", name: "Launch A", status: "scheduled", pinnedVersion: "v-aaaa" },
  };
  h.suspendSnapshot = returnSnapshot;
  h.mountedOptions.onBackToCampaign({
    campaign_id: "c1",
    name: "Launch A",
    status: "scheduled",
    pinned_version: "v-aaaa",
  }, returnSnapshot);
  await flush();

  check(h.api.current() === "all", "the campaign return switches back to Monitor");
  const row = h.root.querySelector('#studio-monitor-body tr[data-id="c1"]');
  check(row && row.classList.contains("is-return-target"), "the chosen campaign row is marked");
  check(h.document.activeElement === row, "the chosen campaign row receives focus");
  check(/Back to Launch A/.test(h.status.textContent), "the return names the campaign");
  check(/v-aaaa/.test(h.status.textContent), "the return names the pinned template revision");
  check(h.draft().campaign && h.draft().campaign.id === "c1",
    "the draft survives the return with its campaign selected");
  check(h.draft().template.body === "Edited {{contact.email}}",
    "the draft survives the return with its unsaved fields");

  h.tabs.templates.click();
  await flush();
  check(h.resumed[h.resumed.length - 1].templateId === "tpl-1",
    "reopening after the return restores the same template");
  check(h.resumed[h.resumed.length - 1].campaign.id === "c1",
    "reopening after the return restores the chosen campaign");
}

async function previewGroupsAndDiff() {
  const app = boot();
  const result = open(app, rows);
  const modal = app.root.querySelector(".tpl-impact-modal");
  check(!!modal && modal.style.display === "flex", "the impact card opens");

  const text = modal.textContent;
  check(app.root.querySelectorAll(".tpl-impact-group").length === 3,
    "groups are by delivery state (scheduled, running, draft)");
  check(app.root.querySelectorAll(".tpl-impact-version").length === 3,
    "scheduled rows share one pinned version, running and draft get their own");
  check(text.includes("Pinned content v-aaaa") && text.includes("Pinned content v-bbbb"),
    "pinned versions are named");
  check(text.includes("No pinned content"),
    "a campaign with no snapshot is labelled instead of inventing a version");
  check(text.includes("Launch A") && text.includes("Launch B") && text.includes("Follow up"),
    "every affected message is listed");

  const columns = app.root.querySelectorAll(".tpl-impact-version-col");
  check(columns.length === 6, "each version renders an old and a proposed column");
  const oldColumn = columns[0].innerHTML;
  const proposedColumn = columns[1].innerHTML;
  check(oldColumn.includes("John Doe") && oldColumn.includes("Acme Corp"),
    "the old side renders the pinned content with sample values");
  check(proposedColumn.includes("john@example.com"),
    "the proposed side renders the draft with sample values");
  check(proposedColumn.includes('data-token="promo.code"') ||
    columns[3].innerHTML.includes('data-token="promo.code"'),
  "an unmapped token is highlighted in the proposed rendering");

  check(text.includes("Changed variables:") && text.includes("contact.email"),
    "changed variables are flagged");
  check(text.includes("Unmapped variables: promo.code"),
    "variables outside the accepted catalog are flagged as unmapped");
  check(text.includes("Approval is not renewed"),
    "an approved template raises an approval flag");
  check(text.includes("Approved"),
    "an approved scheduled message is marked on its row");
  check(text.includes("Currently sends") && text.includes("Proposed"),
    "old and proposed renditions are labelled");
  check(text.includes("Preview only — nothing is sent or enqueued."),
    "the card states that it never sends");
  check(text.includes("They keep their pinned content unless you re-pin them."),
    "the summary explains the pin");
  check(modal.querySelector('[data-role="confirm"]').textContent.includes("Save and re-pin 4 message(s)"),
    "the confirm action names the re-pin");

  modal.querySelector('[data-role="confirm"]').click();
  check(await result === true, "confirm resolves true");
  check(modal.style.display === "none", "the card closes after confirming");

  const again = open(app, rows);
  app.root.querySelector('[data-role="cancel"]').click();
  check(await again === false, "cancel keeps editing");
}

async function neverEnqueues() {
  const source = readSuite("templates/templates-impact.js");
  ["fetch(", "XMLHttpRequest", "sendBeacon", "navigator.send", "apiFetch", "/send", "/publish", "WebSocket"]
    .forEach((needle) => check(!source.includes(needle),
      "the preview source has no " + needle + " call"));

  const app = boot();
  const result = open(app, rows);
  check(typeof app.sandbox.fetch === "undefined", "no network API is available to the card");
  app.root.querySelector('[data-role="confirm"]').click();
  await result;
}

async function editorWiring() {
  const editor = readSuite("templates/templates-editor.js");
  check(editor.includes("template: (result && result.template) || current || {}"),
    "the editor sends the live template into the diff");
  check(editor.includes("proposed: data"), "the editor sends the draft into the diff");
  check(editor.includes("variables: deps.variables"),
    "the editor sends the accepted variable catalog");
  check(editor.includes("onBackToCampaign: returnToCampaign"),
    "the impact card can return to the chosen campaign");
  check(editor.includes("function resume(snap)") && editor.includes("function suspend()"),
    "the editor can suspend and resume its draft");

  const tabs = readSuite("campaigns/campaigns-tabs.js");
  check(tabs.includes('var DRAFT_KEY = "gb-campaigns-template-draft"'),
    "Campaigns owns the draft key");
  check(tabs.includes("onSuspend: rememberDraft") && tabs.includes("onSaved: clearDraft"),
    "closing keeps the draft and saving clears it");
  check(tabs.includes("resumeDraft") && tabs.includes("campaigns-template-draft-restored"),
    "reopening restores the draft");
  check(tabs.includes("focusCampaignRow") && tabs.includes("focusCampaign"),
    "the return focuses the chosen campaign row");
  const html = readSuite("campaigns/campaigns.html");
  check(html.indexOf("templates-editor-draft.js") >= 0 &&
    html.indexOf("templates-editor-draft.js") < html.indexOf("templates-editor.js"),
  "Campaigns loads the draft helper before the editor");
}

function serverContract() {
  const worker = readRepo("botserver/crates/botmarketing/src/campaign/worker.rs");
  check(worker.includes('metrics\n                    .get("subject")'),
    "the worker prefers the campaign content snapshot (the pin)");
  check(worker.includes("repin_affected"),
    "the worker documents that a confirmed save re-pins the snapshot");
  check(worker.includes("pinned_review_reason"),
    "the worker compares the pinned fingerprint with the approved one before sending");
  check(worker.includes("mark_needs_review") && worker.includes("needs_review"),
    "a mismatch moves the campaign to needs_review instead of sending");
  check(worker.includes('"review"') && worker.includes("Some(reason.to_string())"),
    "the enforcement records an audit event with the reason");
  check(/if let Some\(reason\) = review_reason \{[\s\S]{0,400}return Ok\(false\);/.test(worker),
    "the enforcement returns before any recipient is sent");

  const approval = readRepo("botserver/crates/botmarketing/src/campaign_approval.rs");
  check(approval.includes('approval["content_version"] = content_version('),
    "approval records the pinned content fingerprint at decision time");

  const gate = readRepo("botserver/crates/botmarketing/src/campaign_content_gate.rs");
  check(gate.includes("fn pinned_review_reason"),
    "the content gate owns the pinned-versus-approved comparison");
  check(gate.includes("fn review_pending_metrics") && gate.includes("review_reason"),
    "the review reset preserves the requester and stores the reason");
  check(gate.includes("has no approval decision") && gate.includes("has no content fingerprint"),
    "a missing or legacy decision fails closed instead of sending");

  const impact = readRepo("botserver/crates/botmarketing/src/template_impact.rs");
  check(impact.includes("pub pinned_subject") && impact.includes("pub pinned_version"),
    "impact rows carry the pinned content and its version");
  check(impact.includes("fn content_version"),
    "the version is a content fingerprint, not an invented revision number");
  check(impact.includes("pub(crate) fn content_version"),
    "the same fingerprint is shared with the approval gate and the worker");
  check(impact.includes("pub(crate) fn repin_affected"),
    "a confirmed save can re-pin affected campaigns");
  check(!impact.includes("template_revisions") && !impact.includes("revision_id"),
    "no revision table is invented");

  const templates = readRepo("botserver/crates/botmarketing/src/templates.rs");
  check(templates.includes("crate::template_impact::repin_affected"),
    "update_template re-pins after an acknowledged content change");
}

function localeParity() {
  const source = readSuite("templates/templates-impact.js");
  const keys = Array.from(new Set(
    (source.match(/t\(\s*"(templates-impact-[a-z-]+)"/g) || [])
      .map((hit) => hit.replace(/^t\(\s*"/, "").replace(/"$/, ""))
  ));
  check(keys.length >= 10, "the card uses its own localised keys");
  ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"].forEach((locale) => {
    const catalog = fs.readFileSync(
      path.join(ROOT, "botlib/locales", locale, "ui-apps-runtime.ftl"),
      "utf8"
    );
    keys.forEach((key) => check(catalog.includes(key + " ="),
      locale + " has " + key));
  });
}

(async function main() {
  try {
    await previewGroupsAndDiff();
    await campaignReturnLink();
    await editorDraftResume();
    await editorBackToCampaign();
    await campaignsViewResumeAndReturn();
    await neverEnqueues();
    await editorWiring();
    serverContract();
    localeParity();
    console.log("\n" + passed + " checks passed");
  } catch (error) {
    console.error("FAIL: " + (error && error.message ? error.message : error));
    if (error && error.stack) console.error(error.stack);
    process.exit(1);
  }
})();
