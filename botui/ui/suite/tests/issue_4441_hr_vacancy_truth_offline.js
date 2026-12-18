"use strict";
/* #4441 — internal HR vacancies must not masquerade as public postings or
 * invent pipeline evidence. Run with Node, no server or customer data. */
var fs = require("fs");
var path = require("path");
var repo = path.resolve(__dirname, "../../../../");
var ui = fs.readFileSync(path.join(repo, "botui/ui/suite/hr/modules/04_recruitment.js"), "utf8");
var store = fs.readFileSync(path.join(repo, "botserver/crates/bothr/src/recruitment_store.rs"), "utf8");
var publish = fs.readFileSync(path.join(repo, "botserver/crates/bothr/src/recruitment_publish.rs"), "utf8");
var handler = fs.readFileSync(path.join(repo, "botserver/crates/bothr/src/handlers.rs"), "utf8");
var checks = 0;
function assert(ok, message) {
  checks += 1;
  if (!ok) throw new Error(message);
}

assert(/visibility:\s*isPublic \? ['"]public['"] : ['"]internal['"]/.test(ui),
  "HR derives visibility from the server-confirmed public state");
assert(/public_state:\s*job\.public_state/.test(ui) && /public_url:\s*typeof job\.public_url/.test(ui),
  "public state and URL are carried only when supplied by the API");
assert(/hr-vacancy-internal-note-public/.test(ui) && /Save internal vacancy/.test(ui),
  "create dialog clearly states that it saves an internal vacancy");
assert(/\"pipeline\":\s*\{[\s\S]*\"applied\": applied,[\s\S]*\"screening\": Value::Null,[\s\S]*\"interview\": Value::Null,[\s\S]*\"hired\": Value::Null/.test(publish),
  "server marks unsupported pipeline stages unavailable rather than zero");
assert(/data-state=\"\$\{state\}\"/.test(ui) && /status-unavailable/.test(ui),
  "pipeline UI distinguishes measured and unavailable values");
assert(/clean_department/.test(handler) && /VACANCY_DEPARTMENTS/.test(fs.readFileSync(path.join(repo, "botserver/crates/bothr/src/recruitment.rs"), "utf8")),
  "server validates the selected department against the supported vacancy set");
assert(/const publicHint = job\.visibility === ['"]public['"]/.test(ui) &&
  /Internal only — no public page/.test(ui),
  "internal details explain that no public page exists until explicit publication");
assert(/published_at\.is_some\(\)[\s\S]*closed_at\.is_none\(\)[\s\S]*public_slug/.test(store),
  "server exposes public visibility only for a live published vacancy");
console.log("issue_4441_hr_vacancy_truth_offline: " + checks + " checks passed");
