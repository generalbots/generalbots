"use strict";
/* #4450 — offline guards for the mobile gaps observed in the 42-app sweep:
 * - People clipped its closed off-canvas detail panel (696px document at 360px)
 * - Automations showed `{count} schedules` and called an unguarded gbFormatDateTime
 * - Retail showed `Stock readings to verify: {count}` when the gbT fallback ran
 * - Research standalone page referenced htmx without loading it
 * Run: node botui/ui/suite/tests/issue_4450_mobile_gaps_offline.js */
var h = require("./shared_ui_harness");
var test = h.test, assert = h.assert;
var fs = require("fs");
var path = require("path");
var peopleCss = h.src("people/people-layout-search.css");
var autoState = h.src("automations/automations-state.js");
var autoRender = h.src("automations/automations-render.js");
var retailJs = h.src("retail/retail.js");
var researchHtml = h.src("research/research.html");
var fraudHtml = h.src("fraud/fraud.html");
var taxHtml = h.src("tax/tax.html");
var sidebar = fs.readFileSync(path.resolve(__dirname, "../js/sidebar_a_core.js"), "utf8");
var registry = fs.readFileSync(path.resolve(__dirname, "../js/window-manager/01_registry.js"), "utf8");
var agentPlan = fs.readFileSync(path.resolve(__dirname, "../../../../botserver/src/apps/agent_plan_handler.rs"), "utf8");

test("People clips the closed off-canvas detail panel to the phone width", function () {
  var container = peopleCss.match(/\.people-container\s*\{[\s\S]*?\}/);
  assert(container, "people container rule exists");
  assert(/overflow:\s*hidden;/.test(container[0]), "container clips off-canvas overflow");
  assert(/max-width:\s*100%;/.test(container[0]), "container is capped to its viewport width");
});

test("Automations interpolates fallback labels", function () {
  assert(/function autoInterpolate\(text, params\)/.test(autoState), "interpolator exists");
  assert(/autoInterpolate\(String\(text\), params\)/.test(autoState), "autoT applies params to gbT/fallback text");
});

test("Automations guards gbFormatDateTime when the shared helper is absent", function () {
  assert(/typeof window\.gbFormatDateTime === "function"/.test(autoRender) &&
    /d\.toLocaleString\(\)/.test(autoRender),
    "autoFmtWhen guards the formatter and keeps a fallback");
});

test("Retail interpolates fallback labels", function () {
  assert(/function retailInterpolate\(text,params\)/.test(retailJs), "Retail interpolator exists");
  assert(/retailInterpolate\(String\(text\),params\)/.test(retailJs), "Retail label applies params to fallback");
  assert(/window\.gbT\?window\.gbT\(key,fallback,params\):fallback/.test(retailJs),
    "Retail still delegates to gbT when available");
});

test("Research loads htmx before its inline controller", function () {
  var htmx = researchHtml.indexOf('/suite/js/vendor/htmx.min.js');
  var inline = researchHtml.indexOf('/suite/research/research-inline.js');
  assert(htmx >= 0, "Research references the vendored htmx");
  assert(inline > htmx, "htmx loads before research-inline.js");
});

test("Fraud and Tax direct pages load shared formatters before their controllers", function () {
  var fraudShared = fraudHtml.indexOf('/suite/js/gb-shared_b.js');
  var fraudTables = fraudHtml.indexOf('/suite/fraud/fraud-tables.js');
  assert(fraudShared >= 0 && fraudTables > fraudShared,
    "Fraud loads gb-shared_b before fraud-tables.js");
  var taxShared = taxHtml.indexOf('/suite/js/gb-shared_b.js');
  var taxJs = taxHtml.indexOf('/suite/tax/tax.js');
  assert(taxShared >= 0 && taxJs > taxShared,
    "Tax loads gb-shared_b before tax.js");
});

test("Admin shell role follows /api/auth/me roles", function () {
  assert(/user\.roles\.indexOf\("admin"\) !== -1/.test(sidebar), "sidebar maps admin role into session");
  assert(/window\.WindowManager\.revalidateAppAccess\(\)/.test(sidebar), "role refresh revalidates app access");
  assert(/function hasAdminRole\(role\)/.test(registry), "registry defines hasAdminRole");
  assert(/Array\.isArray\(session\.roles\) && session\.roles\.some\(hasAdminRole\)/.test(registry),
    "canSeeAdminApps accepts session roles");
});

test("Migration is compiled in every build so the shell opens its real route", function () {
  assert(/"migration"\s*=>\s*true|\|\s*"migration"\s*\|/.test(agentPlan),
    "is_app_compiled includes migration");
  assert(/id: "migration"[^\n]*hxGet: "\/suite\/migration\/migration\.html"/.test(registry),
    "registry points Migration at its real page");
});

h.finish();
