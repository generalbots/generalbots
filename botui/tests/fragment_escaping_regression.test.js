"use strict";

/* Follow-up to #3625: static guard for the HTML fragments fixed in this pass.
 *
 * These assertions are intentionally narrow. They pin the escaping call that
 * keeps a known stored, user-controlled field out of the rendered markup — the
 * payloads are exercised end-to-end by the crate unit tests; this file makes a
 * silent removal of the call fail in the normal `npm test` run.
 */

const fs = require("fs");
const path = require("path");

const ROOT = path.join(__dirname, "..", "..");
const BOTSERVER = path.join(ROOT, "botserver");

let passed = 0;
let failed = 0;

function check(condition, label) {
  if (condition) {
    passed++;
  } else {
    failed++;
    console.error("FAIL " + label);
  }
}

function source(relative) {
  return fs.readFileSync(path.join(BOTSERVER, relative), "utf8");
}

const GUARDS = [
  [
    "crates/botsettings/src/settings_oauth/oauth_accounts_list.rs",
    ["html_escape(display)", "html_escape(email)", "html_escape(provider)"],
  ],
  [
    "crates/botemail/src/handlers/htmx/search_emails_htmx.rs",
    [
      "html_escape(query)",
      "html_escape(&row.from_address)",
      "html_escape(&row.subject)",
    ],
  ],
  [
    "crates/botattendant/src/ui/sessions.rs",
    [
      "html_escape(&customer_name)",
      "html_escape(&subject_text)",
      "html_escape(&message_text)",
      "html_escape(&name)",
    ],
  ],
  [
    "crates/botanalytics/src/goals_ui.rs",
    ["html_escape(title)", "html_escape(status)", "html_escape(&note_text)"],
  ],
  [
    "crates/botanalytics/src/reports/billing_payments.rs",
    ["html_escape(&p.payer)", "html_escape(&p.method)", "html_escape(&r.label)"],
  ],
  [
    "crates/botsettings/src/admin_dashboard/bots.rs",
    ["html_escape(&bot.name)", "html_escape(&desc)"],
  ],
  [
    "crates/botsettings/src/admin_dashboard/audit.rs",
    ["html_escape(&actor)", "html_escape(&detail_display)"],
  ],
  [
    "crates/botsettings/src/admin_dashboard/teams.rs",
    ["html_escape(&user.name)", "html_escape(&bot.name)", "let desc = html_escape"],
  ],
  [
    "crates/botsettings/src/admin_dashboard/activity.rs",
    ["html_escape(&row.title)", "html_escape(&detail)"],
  ],
  [
    "crates/botsettings/src/admin_dashboard/invitations.rs",
    ["html_escape(&invite.email)", "html_escape(&invite.role)"],
  ],
  [
    "crates/botcompliance/src/code_scanner/to_html.rs",
    ["html_escape(&issue.file_path)", "html_escape(&issue.description)"],
  ],
  [
    "crates/botmonitoring/src/health_panel.rs",
    ["html_escape(&alert.rule_name)", "html_escape(&dep.name)"],
  ],
  [
    "crates/botsettings/src/settings_billing.rs",
    ["html_escape(&p.plan)", "html_escape(&r.number)"],
  ],
  [
    "crates/botdesigner/src/workflow_canvas.rs",
    ["html_escape(&code)", "escAnalysis(a.metadata.name)"],
  ],
];

for (const [relative, needles] of GUARDS) {
  const text = source(relative);
  for (const needle of needles) {
    check(text.includes(needle), relative + " keeps " + needle);
  }
}

if (failed > 0) {
  console.error(failed + " test(s) failed, " + passed + " passed");
  process.exit(1);
}
console.log(passed + " test(s) passed");
