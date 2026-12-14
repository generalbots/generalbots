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
 *     an explicit confirm/cancel.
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
    await neverEnqueues();
    await editorWiring();
    serverContract();
    localeParity();
    console.log("\n" + passed + " checks passed");
  } catch (error) {
    console.error("FAIL: " + (error && error.message ? error.message : error));
    process.exit(1);
  }
})();
