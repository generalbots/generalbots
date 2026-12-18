"use strict";
/* #4449 — HR vacancy cards keep metadata and View reachable in compact frames.
 * Run: node botui/ui/suite/tests/issue_4449_hr_mobile_offline.js */
var fs = require("fs");
var path = require("path");
var root = path.resolve(__dirname, "..");
var css = fs.readFileSync(path.join(root, "hr", "hr-recruitment.css"), "utf8");
var moduleText = fs.readFileSync(path.join(root, "hr", "modules", "04_recruitment.js"), "utf8");
var checks = 0;
function assert(condition, message) {
  checks += 1;
  if (!condition) throw new Error(message);
}

assert(css.indexOf("container-type: inline-size") !== -1,
  "HR owns a container query so narrow suite windows are measured locally");
assert(/job-list\s*>\s*\.job-card[\s\S]*?flex-wrap:\s*wrap/.test(css),
  "vacancy cards wrap instead of forcing a single horizontal row");
assert(/\.job-title[\s\S]*?overflow-wrap:\s*anywhere/.test(css),
  "long Portuguese titles cannot widen the frame");
assert(/\.job-meta[\s\S]*?flex-wrap:\s*wrap/.test(css),
  "department, visibility and date metadata wrap independently");
assert(/@container hr \(max-width: 600px\)[\s\S]*?\.job-list\s*>\s*\.job-card[\s\S]*?flex-direction:\s*column/.test(css),
  "360–600px cards stack their primary content and actions");
assert(/\.job-actions[\s\S]*?flex-wrap:\s*wrap/.test(css) &&
  /\.btn-view[\s\S]*?flex:\s*1 1 auto/.test(css),
  "View remains a reachable, touch-sized action on narrow cards");
assert(/aria-label=\"\$\{escAttr\(viewLabel\)\}\"/.test(moduleText),
  "View keeps an accessible vacancy-specific label");
assert(/hr-vacancy-candidates/.test(moduleText) && /status-unavailable/.test(moduleText),
  "measured candidate counts and unavailable state remain explicit");
console.log("issue_4449_hr_mobile_offline: " + checks + " checks passed");
