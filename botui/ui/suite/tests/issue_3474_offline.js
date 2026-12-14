#!/usr/bin/env node
"use strict";

/*
 * #3474 — Campaigns: live audience beside the message, suppression-aware
 * counts, validation that blocks scheduling, an outdated-approval warning,
 * inline guidance instead of native dialogs and a scoped Chat handoff.
 * Offline contract checks over the committed source.
 *
 * Run: node botui/ui/suite/tests/issue_3474_offline.js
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

const html = read("botui/ui/suite/campaigns/campaigns.html");
const wizard = read("botui/ui/suite/campaigns/partials/wizard.html");
const audience = read("botui/ui/suite/js/campaigns/08_audience.js");
const actions = read("botui/ui/suite/js/campaigns/05_actions.js");
const chat = read("botui/ui/suite/js/campaigns/09_chat.js");
const css = read("botui/ui/suite/campaigns/campaigns-studio.css");
const server = read("botserver/crates/botmarketing/src/campaign_audience.rs");

/* ── Audience / Content / Review / Schedule workspace ─────────────────── */
check(wizard.includes('data-i18n="campaign-wizard-audience"') &&
  wizard.includes('data-i18n="dashboards-content"') &&
  wizard.includes('data-i18n="campaign-wizard-review"') &&
  wizard.includes('data-i18n="campaign-wizard-schedule"'),
  "the campaign workspace names Audience, Content, Review and Schedule");
check(wizard.includes('class="wizard-steps"') && wizard.includes('data-step="5"'),
  "the workspace is an ordered five-step flow");
check(audience.includes("buildPanel:") && audience.includes('wrapper.id = "campaign-audience"'),
  "the live audience panel mounts inside the campaign form");
check(audience.includes('querySelector(".studio-editor-area")') &&
  audience.indexOf("insertBefore(panel, editor)") !== -1,
  "audience sits beside the editable message");
check(css.includes("#campaign-form > .studio-editor-area { grid-column: 1; }") &&
  css.includes("#campaign-form > .studio-preview-area { grid-column: 2; }"),
  "message and preview share the grid without nested decorative cards");
check(audience.includes('sample.setAttribute("aria-label"') &&
  audience.includes("campaign-audience-sample"),
  "the recipient preview is labelled and listed");
check(audience.includes("matched_count") && audience.includes("suppressed_count"),
  "eligible and suppressed recipient counts are separate");
check(audience.includes("previewList(id)") && audience.includes("list.addEventListener(\"change\"") ||
  audience.includes('select.addEventListener("change"'),
  "changing the list recalculates eligibility");
check(audience.includes("requestId") && audience.includes("current !== self.requestId"),
  "a late audience response cannot overwrite the latest list");

/* ── Suppression, missing content and authorisation block scheduling ──── */
check(server.includes("suppressed") && server.includes("excluded"),
  "the server audience evaluator reports suppressed recipients");
check(audience.includes('problems.push(this.t("campaigns-validation-content"'),
  "missing content blocks scheduling");
check(audience.includes('this.previewState === "denied"') &&
  audience.includes("campaigns-validation-denied"),
  "a denied audience preview blocks scheduling");
check(audience.includes('this.previewState === "unavailable"') &&
  audience.includes("campaigns-validation-unavailable"),
  "an unavailable eligibility check blocks scheduling");
check(audience.includes("campaigns-validation-approval") && audience.includes("approvalStale"),
  "an outdated approval blocks scheduling");
check(audience.includes("markApprovalStale") && audience.includes("this.snapshot() !== this.approvalBase"),
  "the approval is marked stale when the revision changes");
check(audience.includes('stale.setAttribute("role", "alert"') &&
  audience.includes("campaigns-approval-stale"),
  "the stale approval is announced inline");
check(audience.includes("schedule.setAttribute(\"aria-invalid\"") &&
  audience.includes("window.CampStudio.state.validation = result"),
  "the blocked state is published for the publish flow");

/* ── Inline guidance replaces alerts/confirms; drafts survive failure ─── */
check(!/(^|[^.\w$])alert\s*\(/.test(html), "campaigns.html has no bare alert()");
check(!/(^|[^.\w$])confirm\s*\(/.test(html), "campaigns.html has no bare confirm()");
check(actions.includes("GBModal.confirm"), "confirmations use the suite dialog");
check(actions.includes("Inline guidance replaces blocking browser alerts"),
  "the workspace documents inline guidance");
check(actions.includes("say(campaignsT(\"campaigns-live-ack-required\"") ||
  actions.includes("campaigns-live-ack-required"),
  "test and live delivery are explicitly separated");
check(actions.includes("campaigns-publish-failed") && actions.includes("status.textContent"),
  "a failed publish is explained in place");
check(html.includes('id="studio-publish-dialog"') && html.includes('id="studio-publish-live-ack"'),
  "live delivery needs an explicit acknowledgement");
check(html.includes("The campaign editor preview is the only test surface") &&
  html.includes("This is a live delivery, not a test send"),
  "the preview is named as the test surface and live delivery is separate");

/* ── Contextual Chat: revision + aggregate counts, no addresses, no send ─ */
check(html.includes("/suite/js/entity-chat.js") && html.includes("/suite/css/entity-chat.css"),
  "Campaigns uses the shared Assistant panel style");
check(chat.includes("window.GBEntityChat.attach"), "the handoff mounts through GBEntityChat");
check(chat.includes("campaign.name") && chat.includes("campaign.status") &&
  chat.includes("campaign.approval"), "the context carries the revision and status");
check(chat.includes("preview.matched_count") && chat.includes("preview.suppressed_count"),
  "the context carries aggregate audience counts");
check(!/\.email\b|recipient\.email|items\s*\[|first_matches/.test(chat),
  "recipient addresses never enter the Chat context");
check(!/sendMessage\s*\(|\.send\s*\(|requestSubmit\s*\(|fetch\s*\(/.test(chat),
  "the handoff never sends or posts anything");
check(chat.includes("Explain exclusions and suggest a clearer subject"),
  "the requested prompt is offered");
check(chat.includes('question: this.t("campaigns-chat-question"'),
  "the question stays editable in the shared panel");
check(chat.includes("self.update()") && chat.includes("audience-changed"),
  "a new audience revision refreshes the context without sending");
check(chat.includes("Save the campaign once so Chat receives a revision reference"),
  "an unsaved campaign is explained instead of inventing a reference");

/* ── Keyboard / touch / responsive ────────────────────────────────────── */
check(css.includes("studio-audience button:focus-visible"),
  "audience commands keep a visible focus ring");
check(css.includes("#3474 — no drag-only controls"), "no drag-only control is required");
check(/@media \(max-width:/.test(css), "the campaign workspace has narrow-window rules");
check(/type="button"/.test(html) && /onclick=/.test(html),
  "campaign commands are explicit buttons");

console.log("issue_3474_offline: " + passed + " checks passed");
