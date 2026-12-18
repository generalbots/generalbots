"use strict";
/* #4407 — XRM Won This Month uses one calendar-month boundary for HTML and
 * JSON readers. Source-level regression guard; run with Node. */
var fs = require("fs");
var path = require("path");
var repo = path.resolve(__dirname, "../../../../");
var period = fs.readFileSync(path.join(repo, "botserver/crates/botxrm/src/reporting_period.rs"), "utf8");
var stats = fs.readFileSync(path.join(repo, "botserver/crates/botxrm/src/ui/fragments/stats.rs"), "utf8");
var handler = fs.readFileSync(path.join(repo, "botserver/crates/botxrm/src/handlers/xrm.rs"), "utf8");
var checks = 0;
function assert(ok, message) {
  checks += 1;
  if (!ok) throw new Error(message);
}

assert(/month_start_utc/.test(period) && /reporting_timezone/.test(period),
  "calendar boundary uses the existing reporting timezone with UTC fallback");
assert(/month_start_utc[\s\S]*?year\(\)[\s\S]*?month\(\)[\s\S]*?1/.test(period),
  "month start is constructed from calendar year/month, not a fixed day duration");
assert(/closed_at\.ge\(month_start\)/.test(stats) && /closed_at\.le\(upper\)/.test(stats),
  "won-month query includes the month start and excludes future closes");
assert(/month_to_date_bounds\(&mut conn, branch_id, &headers, now\)/.test(handler),
  "JSON stats reader uses the shared month-to-date bounds");
assert(/load_won_month_deal_money\(&mut conn, branch_id, month_start, month_upper\)/.test(handler),
  "JSON and HTML readers feed the same filtered won rows");
assert(/won\.eq\(true\)/.test(stats) && /branch_id\.eq\(branch_id\)/.test(stats),
  "only won deals from the authorized branch are counted");
assert(/leap_february_and_adjacent_months_have_their_own_start/.test(period) &&
  /non_utc_reporting_zone_uses_its_local_midnight/.test(period),
  "regressions cover leap February and non-UTC local midnight");
console.log("issue_4407_xrm_calendar_month_offline: " + checks + " checks passed");
