#!/usr/bin/env node
"use strict";

/*
 * #3476 — Approvals: queue grouped by due date, document revision beside the
 * route, stale revisions blocked, distinct decisions with impact previews,
 * preserved comments and exactly one timeline event per confirmed decision.
 * Offline contract checks over the committed source.
 *
 * Run: node botui/ui/suite/tests/issue_3476_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../../../..");
let passed = 0;
function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}
function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

const html = read("botui/ui/suite/approvals/approvals.html");
const render = read("botui/ui/suite/approvals/modules/03_render.js");
const events = read("botui/ui/suite/approvals/modules/04_events.js");
const revision = read("botui/ui/suite/approvals/modules/05_revision.js");
const review = read("botui/ui/suite/approvals/modules/07_review.js");
const chat = read("botui/ui/suite/approvals/modules/06_chat.js");
const state = read("botui/ui/suite/approvals/modules/01_state.js");

/* ── Queue by due date, revision and active step in one view ──────────── */
check(render.includes("function dueBucket(record)") && render.includes('var DUE_ORDER = ["overdue", "today", "week", "later", "none"]'),
  "the queue groups by overdue/today/week/later/no-date");
check(render.includes("records.slice().sort") && render.indexOf("dueBucket(a)") !== -1,
  "records sort by the due bucket before the date");
check(render.includes("function activeStep") || render.includes("current_step"),
  "the active reviewer step is rendered beside the request");
check(html.includes('id="apprDetail"') && html.includes('id="apprRoute"'),
  "revision preview and the approval route share one view");
check(revision.includes("function seenKey") && revision.includes("boundCall") &&
  revision.includes("liveCall") && revision.includes("sha256"),
  "the document snapshot is compared with the routed revision");
check(revision.includes("approvals-revision-diff") && revision.includes("Changes since your last comparison"),
  "changes since the last review are highlighted");
check(revision.includes("approvals-revision-fetched") && revision.includes("state.fetchedAt"),
  "the comparison timestamp is shown");

/* ── Change in another session: block stale approval, offer comparison ── */
check(revision.includes("blocked: function ()") && revision.includes("state.available && state.stale"),
  "the revision module exposes a stale/blocked state");
check(revision.includes("approvals-revision-blocked") &&
  /Approve, request changes and sign stay blocked/.test(revision),
  "a changed document blocks approval until a fresh comparison");
check(revision.includes("approvals-revision-refresh") && revision.includes("Refresh comparison"),
  "a fresh comparison is offered");
check(render.includes("var stale = Boolean(A.revision && A.revision.blocked && A.revision.blocked())"),
  "the action renderer reads the stale state");
check(render.includes('staleBlock("approve")') && render.includes('staleBlock("sign")'),
  "approve and sign are disabled while the revision is stale");

/* ── Distinct decisions with impact previews ───────────────────────────── */
check(render.includes('data-action="approve"') && render.includes('data-action="changes"') &&
  render.includes('data-action="reject"'),
  "Approve, Request changes and Reject are distinct actions");
check(html.includes('id="apprDelegateForm"') && html.includes('id="apprDelegateTo"'),
  "Delegate has its own form and target");
check(render.includes("approvals-impact") &&
  /Approve advances the route; Request changes returns it to the owner; Delegate reassigns/.test(state),
  "each decision states its impact before it is used");
check(state.includes('"approvals-impact"'), "the impact text is localized");

/* ── Comments survive failures; one timeline event per decision ───────── */
check(events.includes("A denied or failed decision must not erase what the reviewer typed") &&
  events.includes("fields = { apprActor: draft.actor, apprReason: draft.reason"),
  "a denied or failed decision restores the typed reason and comment");
check(events.includes("Your note is preserved") && events.includes("Review the current revision"),
  "a stale decision keeps the note and asks for a fresh review");
check(render.includes("var seenDecisions = {}") &&
  render.includes("if (seenDecisions[key]) return false"),
  "a re-read timeline cannot duplicate a confirmed decision");
check(render.includes("One timeline entry per confirmed decision"),
  "the single-entry rule is documented at the renderer");
check(review.includes("state.dirty = typed !== savedText") &&
  review.includes("Another reviewer acted. Your note is preserved"),
  "the private note is saved before a decision and preserved on conflict");

/* ── Contextual Chat: request + revision, authority stays in the app ──── */
check(html.includes("/suite/js/entity-chat.js") && html.includes("/suite/css/entity-chat.css"),
  "Approvals uses the shared Assistant panel style");
check(chat.includes("controller = window.GBEntityChat.attach"), "the handoff mounts through GBEntityChat");
check(chat.includes("approval_id") === false && chat.includes("record.id") &&
  chat.includes("record.version_hash"), "the context carries the request and its revision");
check(chat.includes("Summarize changes and outstanding conditions."),
  "the requested question is offered");
check(chat.includes("Authority to sign or decide stays in the app") ||
  state.includes("Authority to sign or decide stays in the app"),
  "deciding authority stays outside Chat");
check(chat.includes("record.id !== lastId") && chat.includes("next.question ="),
  "editing the question survives a refresh of the same case");
check(chat.includes("recheck") && chat.includes("getApproval"), "access is rechecked before resolving");
check(!/sendMessage\s*\(|\.send\s*\(|requestSubmit\s*\(|fetch\s*\(\s*["']\/api\/approvals\/[^"']*\/decide/.test(chat),
  "the handoff never decides or sends");
check(chat.includes("controller.update") && !/postMessage/.test(chat),
  "the context is handed over in memory");

/* ── Assistant style, keyboard, focus and inline guidance ─────────────── */
check(html.includes("modules/08_route.js") && read("botui/ui/suite/approvals/modules/08_route.js").includes("aria-keyshortcuts"),
  "decision shortcuts are declared");
check(read("botui/ui/suite/approvals/modules/08_route.js").includes("restoreFocus"),
  "focus is restored after a decision render");
check(!/(^|[^.\w$])alert\s*\(/.test(html + render + events + revision + review),
  "no blocking browser alert is used");
check(html.includes("@media") || /@media/.test(read("botui/ui/suite/approvals/approvals.css")),
  "the queue and preview have narrow-window rules");

console.log("issue_3476_offline: " + passed + " checks passed");
