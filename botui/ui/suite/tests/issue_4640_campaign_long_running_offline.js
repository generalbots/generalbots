#!/usr/bin/env node
"use strict";

/*
 * #4640 — open-ended campaigns stay active across queue drains, append-only
 * recipients are deduped without deleting history, pending rows are processed
 * in stable order, mid-run edits create a new content revision, the Campaigns
 * monitor exposes live queued/pending/suppressed/failed counters and
 * Resume for paused/needs_review/approved rows, and Add recipients uses a
 * multi-line prompt with strict client/server e-mail validation.
 * Run: node botui/ui/suite/tests/issue_4640_campaign_long_running_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

const worker = read("botserver/crates/botmarketing/src/campaign/worker.rs");
const recipients = read("botserver/crates/botmarketing/src/campaign_recipients.rs");
const routes = read("botserver/crates/botmarketing/src/routes.rs");
const lib = read("botserver/crates/botmarketing/src/lib.rs");
const campaigns = read("botserver/crates/botmarketing/src/campaigns.rs");
const approval = read("botserver/crates/botmarketing/src/campaign_approval.rs");
const metrics = read("botserver/crates/botmarketing/src/metrics.rs");
const state = read("botui/ui/suite/js/campaigns/01_state.js");
const monitor = read("botui/ui/suite/js/campaigns/04_monitor.js");
const actions = read("botui/ui/suite/js/campaigns/05_actions.js");
const modal = read("botui/ui/suite/js/gb-modal.js");
const html = read("botui/ui/suite/campaigns/campaigns.html");
const recovery = read("botui/ui/suite/campaigns/campaigns-recovery.js");

// Worker: open-ended mode + stable queued ordering + terminal status persistence.
assert.match(worker, /fn stays_open_after_drain\(/);
assert.match(worker, /ends_at\.map\(\|end\| end > now\)\.unwrap_or\(true\)/);
assert.match(worker, /let open_ended = stays_open_after_drain\(ends_at, Utc::now\(\)\);/);
assert.match(worker, /if open_ended \{/);
assert.match(worker, /self\.set_campaign_status\(id, "completed"\)\.await\?;/);
assert.match(worker, /marketing_recipients::status\s*\.eq\("queued"\)\s*\.or\(marketing_recipients::status\.is_null\(\)\)/);
assert.match(worker, /\.order\(\(\s*marketing_recipients::created_at\.asc\(\),\s*marketing_recipients::id\.asc\(\),?\s*\)\)/);
assert.ok(!worker.includes("if idx < start_offset as usize"), "positional offset skip is removed");
assert.match(worker, /async fn mark_recipient_status/);
assert.match(worker, /self\.mark_recipient_status\(campaign_id, \*recipient_id, &terminal_status\)/);

// Append-only recipients endpoint + parser + live summary.
assert.match(lib, /pub mod campaign_recipients;/);
assert.match(routes, /get\(crate::campaign_approval::campaign_recipients\)\.post\(crate::campaign_recipients::add_recipients\)/);
assert.match(recipients, /pub struct AddRecipientsRequest/);
assert.match(recipients, /fn split_email_entries\(raw: &str\)/);
assert.match(recipients, /fn is_valid_email\(raw: &str\)/);
assert.match(recipients, /fn normalized_email\(raw: &str\)/);
assert.match(recipients, /value\.to_lowercase\(\)/);
assert.match(recipients, /if !invalid\.is_empty\(\)/);
assert.match(recipients, /StatusCode::BAD_REQUEST/);
assert.match(recipients, /invalid_email:/);
assert.match(recipients, /let mut seen: HashSet<String> = existing_emails/);
assert.match(recipients, /if !seen\.insert\(email\.clone\(\)\)/);
assert.ok(!/diesel::delete\(/.test(recipients), "append-only recipients never delete existing rows");
assert.match(recipients, /"recipients_added"/);
assert.match(recipients, /Some\("completed" \| "stopped" \| "sent"\)/);
assert.match(recipients, /marketing_recipients::status\.eq\("queued"\)/);
assert.match(recipients, /pub struct RecipientSummary/);
assert.match(recipients, /pub queued: i64/);
assert.match(recipients, /pub pending: i64/);
assert.match(recipients, /pub suppressed: i64/);
assert.match(recipients, /pub failed: i64/);
assert.match(recipients, /"dead_letter"/);
assert.match(recipients, /fn summarize_statuses/);
assert.match(recipients, /fn campaign_recipient_summary\(/);
assert.match(recipients, /fn campaign_recipient_summaries\(/);
assert.match(recipients, /fn metrics_with_summary\(/);

// Mid-run content edit creates a revision and resets approval.
assert.match(campaigns, /"content_revision"/);
assert.match(campaigns, /"content_versions"/);
assert.match(campaigns, /"approval": "pending"/);
assert.match(campaigns, /stored\["approval"\] = serde_json::json!\(\{"state": "none"\}\);/);
assert.match(campaigns, /campaign_recipient_summaries/);
assert.match(campaigns, /metrics_with_summary/);
assert.match(approval, /campaign_recipient_summary\(&mut conn, id\)/);
assert.match(approval, /"summary": summary/);
assert.match(approval, /if summary\.total > 0/);
assert.match(metrics, /is_failed_status/);

// UI API + controls + new live counters.
assert.match(state, /async addRecipients\(id, payload\)/);
assert.match(state, /this\.baseUrl \+ "\/" \+ id \+ "\/recipients"/);
assert.match(state, /async control\(id, action\)/);
assert.match(state, /\/control\/" \+ encodeURIComponent\(action\)/);
assert.match(monitor, /pause: \["controlCampaign"/);
assert.match(monitor, /resume: \["controlCampaign"/);
assert.match(monitor, /stop: \["controlCampaign"/);
assert.match(monitor, /addRecipients: \["addRecipients"/);
assert.match(monitor, /monitorActionButton\("addRecipients"\)/);
assert.match(monitor, /"queued", "pending", "sent", "delivered", "opened", "clicked", "replied", "failed", "suppressed"/);
assert.match(monitor, /\["paused", "needs_review", "approved"\]/);
assert.match(monitor, /applyRecipientSummary/);
assert.match(monitor, /renderMonitorTotals/);
assert.match(monitor, /if \(data\.summary\)/);
assert.match(monitor, /campaigns-table-queued/);
assert.match(monitor, /campaigns-table-suppressed/);
assert.match(actions, /async controlCampaign\(id, action\)/);
assert.match(actions, /async addRecipients\(id\)/);
assert.match(actions, /function campaignsIsValidEmail\(raw\)/);
assert.match(actions, /function campaignsParseEmails\(raw\)/);
assert.match(actions, /split\(\/\[\\s,;\]\+\/\)/);
assert.match(actions, /parsed\.invalid\.length/);
assert.match(actions, /campaigns-add-recipients-invalid/);
assert.match(actions, /multiline: true/);
assert.match(actions, /await window\.CampStudio\.monitor\.load\(\);/);
assert.match(modal, /options\.multiline === true/);
assert.match(modal, /<textarea class="gb-modal-input gb-modal-textarea"/);
assert.match(modal, /gb-modal-textarea/);

// Campaigns HTML exposes the four explicit totals + refreshed cache busters.
for (const key of ["campaigns-table-queued", "campaigns-table-pending", "campaigns-table-failed", "campaigns-table-suppressed"]) {
  assert.ok(html.includes(`data-i18n="${key}"`), `campaigns.html has column ${key}`);
}
assert.ok(html.includes('colspan="15"'), "monitor loading row matches 15 columns");
assert.ok(html.includes("/suite/js/gb-modal.js?v=6"), "gb-modal cache busted");
assert.ok(html.includes("/suite/js/campaigns/04_monitor.js?v=5"), "monitor cache busted");
assert.ok(html.includes("/suite/js/campaigns/05_actions.js?v=4"), "actions cache busted");
assert.ok(html.includes("/suite/campaigns/campaigns-studio.css?v=3"), "studio CSS cache busted");
assert.ok(recovery.includes("cell.colSpan = 15"), "recovery loading row matches 15 columns");

for (const locale of ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"]) {
  const catalog = read(`botlib/locales/${locale}/ui-apps-runtime.ftl`);
  for (const key of ["campaigns-action-pause", "campaigns-action-resume", "campaigns-action-stop",
    "campaigns-add-recipients", "campaigns-add-recipients-prompt", "campaigns-recipients-added",
    "campaigns-add-recipients-failed", "campaigns-control-failed", "campaigns-add-recipients-invalid",
    "campaigns-table-queued", "campaigns-table-pending", "campaigns-table-failed", "campaigns-table-suppressed"]) {
    assert.ok(new RegExp(`^${key} = .+`, "m").test(catalog), `${locale} has ${key}`);
  }
}

(async () => {
  const added = [];
  let loads = 0;
  let promptOptions = null;
  let promptValue = "";
  const ctx = {
    console,
    Promise,
    window: null,
    document: {
      getElementById() { return null; },
      createElement() { return { style: {}, className: "", textContent: "", innerHTML: "", classList: { toggle() {} } }; },
      querySelector() { return null; },
    },
  };
  ctx.window = ctx;
  ctx.window.GBModal = {
    prompt(message, options) {
      promptOptions = options || {};
      return Promise.resolve(promptValue);
    },
  };
  ctx.window.CampStudio = {
    actions: {},
    state: {},
    api: {
      async addRecipients(id, payload) {
        added.push({ id, payload });
        return { added: payload.emails.length, skipped: 0 };
      },
    },
    monitor: { async load() { loads += 1; } },
  };
  vm.runInNewContext(actions, ctx, { filename: "05_actions.js" });

  const parsed = ctx.campaignsParseEmails(
    "a@example.com\n b@example.com, c@example.com; d@example.com\t e@example.com"
  );
  assert.strictEqual(JSON.stringify(parsed.emails), JSON.stringify([
    "a@example.com", "b@example.com", "c@example.com", "d@example.com", "e@example.com",
  ]));
  assert.strictEqual(parsed.invalid.length, 0);

  const malformed = ctx.campaignsParseEmails("a@example.comb@example.com\nnot-an-email");
  assert.strictEqual(malformed.emails.length, 0);
  assert.strictEqual(JSON.stringify(malformed.invalid), JSON.stringify(["a@example.comb@example.com", "not-an-email"]));

  promptValue = "one@example.com\ntwo@example.com, three@example.com";
  await ctx.window.CampStudio.actions.addRecipients("camp%2F1");
  assert.strictEqual(promptOptions.multiline, true, "Add recipients requests a multi-line textarea prompt");
  assert.strictEqual(added.length, 1);
  assert.strictEqual(added[0].id, "camp/1");
  assert.strictEqual(JSON.stringify(added[0].payload.emails), JSON.stringify(["one@example.com", "two@example.com", "three@example.com"]));
  assert.strictEqual(loads, 1, "adding recipients reloads the monitor and recipient summaries");

  promptValue = "good@example.com bad-address";
  await ctx.window.CampStudio.actions.addRecipients("camp/1");
  assert.strictEqual(added.length, 1, "malformed input never reaches the server API");
  assert.strictEqual(loads, 1, "malformed input does not reload");

  console.log("issue 4640 campaign long-running, recipients and UAT counters: PASS");
})().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
