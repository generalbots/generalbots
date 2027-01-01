#!/usr/bin/env node
"use strict";
/* Offline guard: Retail, HR, Products, XRM, Billing, Banking and Project
 * phone/coarse layouts keep interactive controls at or above 44px. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const root = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(root, rel), "utf8");

const apps = [
  {
    name: "Retail",
    files: ["botui/ui/suite/retail/retail.css"],
    selectors: [".retail-btn", ".retail-tab", ".retail-table select", ".retail-scope-field select", ".retail-modal-actions .retail-btn"]
  },
  {
    name: "HR",
    files: ["botui/ui/suite/hr/hr.css", "botui/ui/suite/hr/hr-frame.css"],
    selectors: [".tab", ".btn-secondary", ".btn-outline", ".search-input", ".filter-select", "input"]
  },
  {
    name: "Products",
    files: ["botui/ui/suite/products/products-responsive.css"],
    selectors: [".products-tab", ".list-filters select", ".products-search input", ".products-modal"]
  },
  {
    name: "XRM",
    files: [
      "botui/ui/suite/xrm/xrm-workspace.css",
      "botui/ui/suite/xrm/xrm-editor.css",
      "botui/ui/suite/xrm/xrm-campaigns.css",
      "botui/ui/suite/xrm/xrm-relationships.css",
      "botui/ui/suite/xrm/xrm-pipeline-partials/03_stage_move.css"
    ],
    selectors: [".xrm-container", ".xrm-record-actions button", "#xp-editor", ".xr-wrap", ".cp-toolbar", ".xrm-stage-select"]
  },
  {
    name: "Billing",
    files: ["botui/ui/suite/billing/billing.css", "botui/ui/suite/billing/billing-balance.css"],
    selectors: [".billing-container", ".action-btn", ".billing-tab", ".billing-modal", ".billing-balance-close", ".form-btn"]
  },
  {
    name: "Banking",
    files: ["botui/ui/suite/banking/banking.css"],
    selectors: [".banking-tab", ".banking-filter-select", ".banking-import-label", ".report-card-actions a", ".banking-orders-close", ".banking-modal"]
  },
  {
    name: "Project",
    files: ["botui/ui/suite/project/project-mobile.css"],
    selectors: [".project-app", ".project-tracking-toolbar .btn-secondary", ".gantt-table-row", "button", "select", "textarea"]
  }
];

for (const app of apps) {
  const source = app.files.map(read).join("\n");
  assert(/@media\s*\(max-width:\s*(?:767|768)px\)[^{]*\{[\s\S]*?min-height:\s*44px/.test(source),
    `${app.name} declares a phone/coarse 44px touch-target block`);
  assert(/pointer:\s*coarse/.test(source),
    `${app.name} covers coarse pointers`);
  for (const selector of app.selectors) {
    assert(source.includes(selector), `${app.name} touch rule covers ${selector}`);
  }
}
// Fixed-height desktop rules in late XRM files must be overridden on phones.
const xrmEditor = read("botui/ui/suite/xrm/xrm-editor.css");
assert(/@media\s*\(max-width:\s*768px\),\s*\(pointer:\s*coarse\)\s*\{[\s\S]*?#xp-editor\s+:is\(input,\s*select,\s*button\)\s*\{\s*min-height:\s*44px/s.test(xrmEditor),
  "XRM editor overrides its 42px controls on phones");
const xrmRelationships = read("botui/ui/suite/xrm/xrm-relationships.css");
assert(/@media\s*\(max-width:\s*768px\),\s*\(pointer:\s*coarse\)\s*\{[\s\S]*?\.xr-wrap\s+:is\(input,\s*select,\s*textarea,\s*button\)/s.test(xrmRelationships),
  "XRM relationships overrides its 36/30/28px controls on phones");
const xrmCampaigns = read("botui/ui/suite/xrm/xrm-campaigns.css");
assert(/@media\s*\(max-width:\s*768px\),\s*\(pointer:\s*coarse\)\s*\{[\s\S]*?\.cp-toolbar\s+:is\(select,\s*input,\s*button\)/s.test(xrmCampaigns),
  "XRM campaign toolbar overrides its 38px controls on phones");
const billingBalance = read("botui/ui/suite/billing/billing-balance.css");
assert(/\.billing-balance-close\s*\{[^}]*width:\s*44px;[^}]*height:\s*44px/s.test(billingBalance),
  "Billing balance close meets 44px on phones");
const projectMobile = read("botui/ui/suite/project/project-mobile.css");
assert(/\.project-app\s+\.project-tracking-toolbar\s+\.btn-secondary\s*\{\s*height:\s*44px;\s*min-height:\s*44px;/s.test(projectMobile),
  "Project tracking toolbar overrides its 30px buttons on phones");

console.log("mobile_touch_targets_offline: all checks passed");
