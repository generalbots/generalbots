#!/usr/bin/env node
"use strict";

/*
 * #4640 — open-ended campaigns stay active across queue drains, append-only
 * recipients are deduped without deleting history, pending rows are processed
 * in stable order, mid-run edits create a new content revision, and the
 * Campaigns monitor exposes pause/resume/stop/Add recipients.
 * Run: node botui/ui/suite/tests/issue_4640_campaign_long_running_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

const worker = read("botserver/crates/botmarketing/src/campaign/worker.rs");
const recipients = read("botserver/crates/botmarketing/src/campaign_recipients.rs");
const routes = read("botserver/crates/botmarketing/src/routes.rs");
const lib = read("botserver/crates/botmarketing/src/lib.rs");
const campaigns = read("botserver/crates/botmarketing/src/campaigns.rs");
const state = read("botui/ui/suite/js/campaigns/01_state.js");
const monitor = read("botui/ui/suite/js/campaigns/04_monitor.js");
const actions = read("botui/ui/suite/js/campaigns/05_actions.js");

// Worker: open-ended mode + stable queued ordering + terminal status persistence.
assert.match(worker, /marketing_campaigns::ends_at/);
assert.match(worker, /let open_ended = ends_at\s*\.map\(\|end\| end > Utc::now\(\)\)\s*\.unwrap_or\(true\);/);
assert.match(worker, /if open_ended \{[\s\S]*?current_status\.as_deref\(\) != Some\("running"\)/);
assert.match(worker, /else \{\s*self\.set_campaign_status\(id, "completed"\)/);
assert.match(worker, /marketing_recipients::status\s*\.eq\("queued"\)\s*\.or\(marketing_recipients::status\.is_null\(\)\)/);
assert.match(worker, /\.order\(\(\s*marketing_recipients::created_at\.asc\(\),\s*marketing_recipients::id\.asc\(\),?\s*\)\)/);
assert.ok(!worker.includes("if idx < start_offset as usize"), "positional offset skip is removed");
assert.match(worker, /async fn mark_recipient_status/);
assert.match(worker, /self\.mark_recipient_status\(campaign_id, \*recipient_id, &terminal_status\)/);

// Append-only recipients endpoint.
assert.match(lib, /pub mod campaign_recipients;/);
assert.match(routes, /get\(crate::campaign_approval::campaign_recipients\)\.post\(crate::campaign_recipients::add_recipients\)/);
assert.match(recipients, /pub struct AddRecipientsRequest/);
assert.match(recipients, /fn normalize_email\(raw: &str\)/);
assert.match(recipients, /value\.to_lowercase\(\)/);
assert.match(recipients, /let mut seen: HashSet<String> = existing_emails/);
assert.match(recipients, /if !seen\.insert\(email\.clone\(\)\)/);
assert.ok(!/diesel::delete\(/.test(recipients), "append-only recipients never delete existing rows");
assert.match(recipients, /"recipients_added"/);
assert.match(recipients, /Some\("completed" \| "stopped" \| "sent"\)/);
assert.match(recipients, /marketing_recipients::status\.eq\("queued"\)/);

// Mid-run content edit creates a revision and resets approval.
assert.match(campaigns, /"content_revision"/);
assert.match(campaigns, /"content_versions"/);
assert.match(campaigns, /"approval": "pending"/);
assert.match(campaigns, /stored\["approval"\] = serde_json::json!\(\{"state": "none"\}\);/);

// UI API + controls.
assert.match(state, /async addRecipients\(id, payload\)/);
assert.match(state, /this\.baseUrl \+ "\/" \+ id \+ "\/recipients"/);
assert.match(state, /async control\(id, action\)/);
assert.match(state, /\/control\/" \+ encodeURIComponent\(action\)/);
assert.match(monitor, /pause: \["controlCampaign"/);
assert.match(monitor, /resume: \["controlCampaign"/);
assert.match(monitor, /stop: \["controlCampaign"/);
assert.match(monitor, /addRecipients: \["addRecipients"/);
assert.match(monitor, /monitorActionButton\("addRecipients"\)/);
assert.match(actions, /async controlCampaign\(id, action\)/);
assert.match(actions, /async addRecipients\(id\)/);

for (const locale of ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"]) {
  const catalog = read(`botlib/locales/${locale}/ui-apps-runtime.ftl`);
  for (const key of ["campaigns-action-pause", "campaigns-action-resume", "campaigns-action-stop",
    "campaigns-add-recipients", "campaigns-add-recipients-prompt", "campaigns-recipients-added",
    "campaigns-add-recipients-failed", "campaigns-control-failed"]) {
    assert.ok(new RegExp(`^${key} = .+`, "m").test(catalog), `${locale} has ${key}`);
  }
}

console.log("issue 4640 campaign long-running and append-only recipients: PASS");
