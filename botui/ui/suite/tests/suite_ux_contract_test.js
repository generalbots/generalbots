"use strict";
/*
 * Offline contract checks for the #3552–#3613 suite UI slice.
 *
 * These are source and small-sandbox checks, not a replacement for the browser
 * UAT: they catch the regressions that can be proven without a running server
 * (missing stylesheet, native dialog, unnamed grid, stale registry alias,
 * composition guard, shared draft isolation, mobile-budget ratchet).
 *
 * Run: node botui/ui/suite/tests/suite_ux_contract_test.js
 */
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { spawnSync } = require("child_process");

const ROOT = path.resolve(__dirname, "../../../..");
const UI = path.join(ROOT, "botui", "ui");
const SUITE = path.join(UI, "suite");

let passed = 0;
let failed = 0;
function check(condition, label) {
  if (condition) passed++;
  else {
    failed++;
    console.error("FAIL " + label);
  }
}
function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}
function suite(rel) {
  return fs.readFileSync(path.join(SUITE, rel), "utf8");
}
function has(rel, needle, label) {
  check(suite(rel).indexOf(needle) !== -1, rel + ": " + label);
}

/* ── #3552 style load matrix ─────────────────────────────────────────────── */
const registry = suite("js/window-manager/01_registry.js");
const entries = [];
for (const line of registry.split("\n")) {
  const m = /\{ id: "([^"]+)"[^\n]*?hxGet: "([^"]+)"/.exec(line);
  if (m) entries.push({ id: m[1], route: m[2] });
}
check(entries.length > 60, "registry exposes the supported app entries");
const missingRoutes = [];
for (const entry of entries) {
  if (!entry.route.startsWith("/")) continue;
  const file = path.join(UI, entry.route.replace(/^\//, "").split("?")[0]);
  if (!fs.existsSync(file)) missingRoutes.push(entry.id + " -> " + entry.route);
}
check(missingRoutes.length === 0, "every registry route resolves" + (missingRoutes.length ? ": " + missingRoutes.slice(0, 4).join("; ") : ""));
const designer = entries.find((entry) => entry.id === "designer");
check(!!designer && designer.route === "/suite/designer.html", "designer stays on the dialog-designer surface");
const designerHtml = fs.readFileSync(path.join(SUITE, "designer.html"), "utf8");
check(/<link[^>]+stylesheet[^>]+designer\.css/.test(designerHtml), "#3552 designer fragment loads its stylesheet");
check(/designer-container/.test(designerHtml), "designer fragment keeps its styled root class");

/* ── #3553 blocking dialogs ─────────────────────────────────────────────── */
const campaigns = suite("campaigns/campaigns.html");
check(!/(^|[^.\w$])alert\s*\(/.test(campaigns), "campaigns has no bare alert()");
check(!/(^|[^.\w$])confirm\s*\(/.test(campaigns), "campaigns has no bare confirm()");
check(/GBModal\.confirm/.test(campaigns), "campaigns deletion uses the suite dialog");
check(/list-modal-status/.test(campaigns) && /role="alert"/.test(campaigns), "campaign save reports inline, not in a blocking alert");
check(!/window\.confirm|globalThis\.confirm/.test(suite("recycle/recycle.js")), "recycle bin never falls back to a native confirm");
const dialogSelfTest = spawnSync("python3", [path.join(ROOT, "scripts/check_native_dialogs.py"), "--self-test"], { encoding: "utf8" });
check(dialogSelfTest.status === 0, "native-dialog guard self-test catches a fixture and ignores strings: " + (dialogSelfTest.stdout || dialogSelfTest.stderr || "").trim());
const dialogCheck = spawnSync("python3", [path.join(ROOT, "scripts/check_native_dialogs.py"), "--check"], { encoding: "utf8" });
check(dialogCheck.status === 0, "no executable native alert/confirm/prompt remains: " + (dialogCheck.stdout || dialogCheck.stderr || "").trim());

/* ── #3554 sample and placeholder content ───────────────────────────────── */
has("migration/modules/07_exec_preview.js", "preview", "migration preview is explicitly gated");
has("automations/automations-runs.js", "Preview only. Nothing is sent or executed.", "automation preview says it is not execution");
has("pos/pos.js", "sampleMode", "POS sample mode is explicit state");
has("pos/pos.html", "pos-sample-banner", "POS shows the sample banner where it is visible");
check(/role="status"[^>]*aria-live="polite"[^>]*sample|sample[^>]*role="status"/i.test(suite("pos/pos.html")), "POS sample banner is announced as status");
has("migration/modules/07_exec_preview.js", "REVIEW ONLY", "preview fixture is explicitly gated to review");

/* ── #3555 retired entries and aliases ──────────────────────────────────── */
const ownership = read("botserver/src/apps/registry/ownership_guard_tests.rs");
check(/clock-widget/.test(registry) && /"clock-widget": "clock"/.test(registry), "clock-widget is an alias, not a second tile");
check(/\btemplates:\s*"campaigns"/.test(registry), "templates deep links route to Campaigns");
check(/concierge:/.test(registry) && /compliance:/.test(registry), "removed apps have a dismissible explanation");
check(/RETIRED_IDS/.test(ownership) && /"clock-widget"/.test(ownership), "server guard pins the same retired ids");
check(/removed_apps_are_not_registered/.test(read("botserver/src/apps/registry/launcher_split_tests.rs")), "server test proves retired ids are not launched");

/* ── #3592 forms keep a name after the placeholder disappears ───────────── */
function namedById(rel, ids) {
  const text = suite(rel);
  const labelFor = new Set();
  for (const m of text.matchAll(/<label\b[^>]*\bfor\s*=\s*"([^"]+)"/g)) labelFor.add(m[1]);
  for (const id of ids) {
    const input = new RegExp("<(?:input|select|textarea)\\b[^>]*\\bid=\"" + id + "\"", "m").exec(text);
    if (!input) {
      check(false, rel + ": field #" + id + " exists");
      continue;
    }
    const tagStart = text.lastIndexOf("<", input.index);
    const tag = text.slice(tagStart, text.indexOf(">", input.index) + 1);
    check(labelFor.has(id) || /\baria-label(?:ledby)?\s*=/.test(tag), rel + ": field #" + id + " has an accessible name");
  }
}
namedById("mail/mail.html", ["new-label-name", "new-label-color"]);
namedById("tax/tax.html", ["nfeDestinatario", "nfeCfop", "nfeProdutosDesc", "nfeProdutosValor", "nfeIcms"]);
namedById("pos/pos.html", ["posSearch"]);
namedById("xrm/xrm.html", ["opps-check-all"]);
check(!/>\s*Destinatário\s*</.test(suite("tax/tax.html")), "tax has no leftover hardcoded label for the recipient");

/* ── #3593 grids keep a computed name and header context ────────────────── */
for (const rel of ["hr/hr.html", "banking/banking.html", "handoff/handoff.html", "xrm/xrm.html"]) {
  const text = suite(rel);
  const tables = [...text.matchAll(/<table\b([^>]*)>/g)];
  check(tables.length > 0, rel + ": has at least one data grid");
  const unnamed = tables.filter((m) => !/\baria-label(?:ledby)?\s*=/.test(m[1]) && !/<caption\b/.test(text.slice(m.index, m.index + 300)));
  check(unnamed.length === 0, rel + ": every grid has a caption or accessible name");
}
check(/data-gb-table|aria-sort/.test(read("botui/ui/suite/js/data-table.js")), "shared data-table helper exposes sortable header state");

/* ── #3594 integrations tabs and detail focus ───────────────────────────── */
const integrations = suite("integrations/integrations.html");
const tabs = [...integrations.matchAll(/data-tab="([^"]+)"/g)].map((m) => m[1]);
const panels = [...integrations.matchAll(/data-panel="([^"]+)"/g)].map((m) => m[1]);
check(tabs.length === 7, "integrations declares seven tabs (found " + tabs.length + ")");
check(tabs.every((tab) => panels.indexOf(tab) !== -1), "every integration tab has its panel");
check(/role="tablist"/.test(integrations) && /role="tabpanel"/.test(integrations), "integrations uses tab semantics");
check(/aria-controls/.test(suite("integrations/modules/04_events_b.js")), "integration tabs receive reciprocal aria-controls");
check(/aria-labelledby/.test(suite("integrations/modules/04_events_b.js")), "the detail dialog is named by its heading");
check(/ArrowRight|Home|End/.test(suite("integrations/modules/04_events_b.js")), "integration tabs support keyboard navigation");

/* ── #3596 workspace members panel ─────────────────────────────────────── */
const workspace = suite("workspace/workspace.html");
check(/id="members-panel-toggle"[\s\S]*?aria-controls="members-panel-content"/.test(workspace) && /id="members-panel-toggle"[\s\S]*?aria-expanded="false"/.test(workspace), "members toggle names and controls its panel");
check(/panel-toggle-label[^>]*data-i18n="workspace-members"/.test(workspace), "members toggle has a visible localized name");
check(/id="members-panel-content"[^>]*inert/.test(workspace), "collapsed member contents start outside the focus order");
const workspaceJs = suite("workspace/workspace-inline.js");
check(/function setMembersPanel/.test(workspaceJs) && /aria-expanded/.test(workspaceJs), "toggle synchronizes expanded state on every path");
check(/content\.inert\s*=\s*!open/.test(workspaceJs), "focus order follows the collapsed state");

/* ── #3597 browser and terminal close vs activate ───────────────────────── */
const browserTabs = suite("browser/browser-tabs.js");
const browser = suite("browser/browser-inline.js") + "\n" + browserTabs;
check(/data-close=/.test(browserTabs) && /aria-label=/.test(browserTabs), "browser tab close is a named control");
check(/event\.stopPropagation\(\)/.test(browserTabs), "closing a browser tab does not also activate it");
check(/if \(index < state\.activePage\) state\.activePage -= 1/.test(browserTabs), "closing a background tab keeps the active tab");
check(/focusTab\(Math\.min\(index/.test(browserTabs), "focus follows the tab nearest the closed position");
const terminal = suite("js/terminal.js");
check(/terminal-close-tab-confirm/.test(terminal) && /end its shell session/.test(terminal), "terminal close says it ends the shell session");
check(/if \(index < this\.active\) this\.active -= 1/.test(terminal), "closing a background terminal keeps the active tab");
check(/this\.switchTab\(this\.active\)/.test(terminal) && /tab\.term\.focus\(\)/.test(terminal), "terminal focus is restored after a close");

/* ── #3600 KYC signing without a pointer ──────────────────────────────── */
const kyc = suite("kyc/kyc.html");
check(/id="kyc-signature-canvas"[\s\S]*?tabindex="0"/.test(kyc), "signature canvas is keyboard focusable");
check(/kyc-signature-keyboard-help/.test(kyc), "keyboard signing instructions are visible");
check(/id="kyc-signature-review"/.test(kyc) && /kyc-signature-review-confirm/.test(kyc), "signing preserves an explicit review step");
check(/Typing a name here is not a signature/.test(kyc), "typed text is never silently substituted for a signature");
check(/kyc-signature\.js/.test(suite("kyc/kyc.html")) || fs.existsSync(path.join(SUITE, "kyc/kyc-signature.js")), "KYC signature workflow module ships");

/* ── shared interaction contracts (#3604–#3612) ─────────────────────────── */
check(/function create/.test(suite("js/bulk-selection.js")) && /selectPage/.test(suite("js/bulk-selection.js")), "#3604 bulk selection exposes page scope and clear");
check(/offPageCount/.test(suite("js/bulk-selection.js")) && /resultVersion|version/.test(suite("xrm/xrm-records.js")), "#3604 selection notices off-page rows and result versions");
check(fs.existsSync(path.join(SUITE, "js/activity/01_data.js")) && /id: "translation"/.test(suite("js/activity/01_data.js")), "#3605 one activity model covers translation jobs");
check(/dry-run|Dry run/.test(suite("js/activity/01_data.js")), "#3605 activity distinguishes a dry run from applied work");
check(/isSuppressed/.test(suite("js/tour.js")) && /isComplete/.test(suite("js/tour.js")), "#3606 automatic suppression is separate from completion");
check(/resume/.test(suite("js/tour/01_progress.js")), "#3606 progress can resume a dismissed walkthrough");
check(/conflicts/.test(suite("js/collab-undo-preview.js")) && /needsReview/.test(suite("js/collab-undo-preview.js")), "#3607 undo previews conflicts before writing");
check(/undo-recovery/.test(suite("js/collab-undo-preview.js")), "#3607 a changed target offers a recovery copy");
const datetime = suite("js/gb-datetime.js");
check(/parseDateOnly/.test(datetime) && /dateOnlyValue/.test(datetime), "#3608 date-only values keep their civil day");
check(/timeZoneName/.test(datetime) && /allDay/.test(datetime), "#3608 appointments name their zone and all-day state");
check(/pending/.test(suite("js/live-updates.js")) && /setPaused/.test(suite("js/live-updates.js")), "#3609 live views pause without cancelling work");
check(/isComposing/.test(suite("js/gb-keyboard.js")) && /composition/.test(suite("js/window-manager/9x_keyboard_shortcuts.js")), "#3610 composition wins over global shortcuts");
check(/window\.GBInputMode|enter/.test(suite("js/input-mode.js")) && /exitFullscreen/.test(suite("js/input-mode.js")), "#3611 input capture has one owner and a release path");
check(fs.existsSync(path.join(SUITE, "js/review-draft.js")), "#3612 review drafts are a shared module");

/* ── #3613 mobile budget ratchet ──────────────────────────────────────── */
const mobile = spawnSync("python3", [path.join(ROOT, "scripts/check_mobile_budget.py"), "--check"], { encoding: "utf8" });
check(mobile.status === 0, "mobile touch budget stays at or below the baseline: " + (mobile.stdout || mobile.stderr || "").trim());
const mobileSelf = spawnSync("python3", [path.join(ROOT, "scripts/check_mobile_budget.py"), "--self-test"], { encoding: "utf8" });
check(mobileSelf.status === 0, "mobile budget self-test keeps glyph/pseudo fixtures honest");

/* ── #3612 review-draft runtime: cases never share text ────────────────── */
function loadReviewDraft() {
  const store = {};
  const window = {
    sessionStorage: {
      getItem: (key) => (Object.prototype.hasOwnProperty.call(store, key) ? store[key] : null),
      setItem: (key, value) => { store[key] = String(value); },
      removeItem: (key) => { delete store[key]; },
    },
    gbT: (key, fallback) => fallback || key,
  };
  const sandbox = { window: window, console: console, Date: Date, JSON: JSON, String: String };
  vm.runInNewContext(fs.readFileSync(path.join(SUITE, "js/review-draft.js"), "utf8"), sandbox, {
    filename: "review-draft.js",
  });
  return { api: window.GBReviewDraft, store: store };
}

const draftEnv = loadReviewDraft();
check(!!draftEnv.api, "review-draft exports GBReviewDraft");
const first = draftEnv.api.create({ caseId: "case-a", revision: 4 });
first.update("check the forged signature");
first.setAudience("private");
check(first.get() === "check the forged signature", "a private note keeps its text");
check(first.snapshot().isPrivate === true && first.snapshot().willSend === false, "a private note is not an outward message");
first.setAudience("decision");
check(first.snapshot().label === "Decision reason", "the decision reason is labelled with its audience");
first.update("approved after document review");
const switched = first.switchCase("case-b", 1, false);
check(switched.text === "", "switching cases never carries the previous working text");
first.update("case b note");
first.switchCase("case-a", 4, false);
check(first.get() === "approved after document review", "returning to a case restores only its own draft");
const changed = first.reloadRevision(5, true);
check(changed.text === "" && changed.revision === "5", "a new revision does not reuse stale private text");
check(first.compare({ revision: 4, text: "old" }).needsReview === true, "a comparison flags a changed revision");
first.clear();
check(first.get() === "" && !Object.keys(draftEnv.store).some((key) => key.indexOf("case-a:4") !== -1), "clear removes that case revision's stored draft");

console.log(`suite_ux_contract: ${passed} passed, ${failed} failed`);
process.exit(failed === 0 ? 0 : 1);
