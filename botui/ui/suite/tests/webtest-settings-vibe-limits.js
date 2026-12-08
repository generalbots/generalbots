"use strict";
/* Stub-DOM proof for Settings → Vibe → Vibe limits (#3246).
 *
 * The panel half of the feature: `settings-vibe-limits.js` must load the limits
 * the server stores, PUT exactly the documented bodies, refuse an out-of-range
 * value client-side (showing the ceiling) and restore the previous values when a
 * save fails. The ceilings it mirrors are read from the Rust source in this same
 * run, so a drifted constant fails the test instead of shipping a panel that
 * promises more than the server accepts.
 *
 *   node botui/ui/suite/tests/webtest-settings-vibe-limits.js
 */

var fs = require("fs");
var path = require("path");
var vm = require("vm");
var stub = require("./settings-panel-stub-dom.js");

var SUITE = path.resolve(__dirname, "..");
var SETTINGS = path.join(SUITE, "settings");
var LOCALES = path.resolve(SUITE, "..", "..", "..", "botlib", "locales");
var BOTVIBE = path.resolve(SUITE, "..", "..", "..", "botserver", "crates", "botvibe", "src");
var LOCALE_IDS = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

var PASS = 0;
var FAIL = 0;
function check(name, condition, detail) {
  if (condition) { PASS++; console.log("[PASS] " + name); }
  else { FAIL++; console.log("[FAIL] " + name + (detail ? " — " + detail : "")); }
}
function read(file) { return fs.readFileSync(file, "utf8"); }
function lineCount(file) { return read(file).split(/\r?\n/).length; }

function rustNumber(file, name) {
  var src = read(path.join(BOTVIBE, file));
  var found = new RegExp("pub const " + name + ":[^=]*=\\s*([0-9.* ]+);").exec(src);
  if (!found) { return null; }
  return found[1].split("*").reduce(function (total, part) {
    return total * Number(part.trim());
  }, 1);
}

/* ── Sandbox ─────────────────────────────────────────────────────────────── */

var dom = stub.makeDom();
var body = dom.body;
/* The panel arrives inside #vibe-section of 04_integrations_billing.html. */
body.innerHTML = '<section id="vibe-section">' +
  read(path.join(SETTINGS, "partials", "21_vibe_limits.html")) + "</section>";

var ORG = { max_projects_per_kind: 2, run_timeout_secs: 600, llm_cost_per_1m_tokens: 0 };
var PROJECT = { max_projects_per_kind: 2, run_timeout_secs: 900, llm_cost_per_1m_tokens: 3.5 };
var mode = { orgPut: "ok", projectPut: "ok", projectsEmpty: false };
var calls = [];

function answer(status, payload) {
  return {
    ok: status >= 200 && status < 300,
    status: status,
    json: function () { return Promise.resolve(payload); }
  };
}
function echo(body_) {
  return answer(200, {
    success: true,
    policy: {
      max_projects_per_kind: body_.max_projects_per_kind === undefined ? ORG.max_projects_per_kind : body_.max_projects_per_kind,
      run_timeout_secs: body_.run_timeout_secs,
      llm_cost_per_1m_tokens: body_.llm_cost_per_1m_tokens
    },
    error: null
  });
}
function fetchMock(url, options) {
  var request = { url: String(url), options: options || {} };
  calls.push(request);
  var method = request.options.method || "GET";
  var pathOnly = request.url.split("?")[0];
  if (method === "PUT" && pathOnly === "/api/vibe/policy") {
    var orgBody = JSON.parse(request.options.body);
    if (mode.orgPut === "refuse") {
      return Promise.resolve(answer(200, { success: false, policy: null, error: "max_projects_per_kind must be between 1 and 100" }));
    }
    if (mode.orgPut === "forbidden") {
      return Promise.resolve(answer(403, { success: false, policy: null, error: "forbidden: org admin role required" }));
    }
    return Promise.resolve(echo(orgBody));
  }
  if (method === "PUT" && /^\/api\/vibe\/projects\/[^/]+\/limits$/.test(pathOnly)) {
    var projectBody = JSON.parse(request.options.body);
    if (mode.projectPut === "forbidden") {
      return Promise.resolve(answer(403, { success: false, policy: null, error: "forbidden" }));
    }
    PROJECT.run_timeout_secs = projectBody.run_timeout_secs;
    PROJECT.llm_cost_per_1m_tokens = projectBody.llm_cost_per_1m_tokens;
    return Promise.resolve(answer(200, { success: true, policy: PROJECT, error: null }));
  }
  if (method === "GET" && pathOnly === "/api/vibe/projects") {
    return Promise.resolve(answer(200, {
      success: true,
      project: null,
      projects: mode.projectsEmpty ? [] : [{ id: "project-1", name: "Demo project", branch_id: "branch-1" }]
    }));
  }
  if (method === "GET" && pathOnly === "/api/vibe/policy") {
    return Promise.resolve(answer(200, { success: true, policy: ORG, error: null }));
  }
  if (method === "GET" && pathOnly === "/api/vibe/projects/project-1/limits") {
    return Promise.resolve(answer(200, { success: true, policy: PROJECT, error: null }));
  }
  return Promise.resolve(answer(404, { success: false, policy: null, error: "not found" }));
}

var sandbox = {
  console: console,
  document: dom.document,
  fetch: fetchMock,
  Promise: Promise,
  Math: Math,
  Number: Number,
  String: String,
  Object: Object,
  Array: Array,
  JSON: JSON,
  RegExp: RegExp,
  Date: Date,
  isFinite: isFinite,
  localStorage: { getItem: function () { return ""; }, setItem: function () {} },
  sessionStorage: { getItem: function () { return ""; }, setItem: function () {} }
};
sandbox.window = { gbT: function (key, fallback, params) {
  var text = fallback == null ? key : String(fallback);
  Object.keys(params || {}).forEach(function (name) {
    text = text.replace(new RegExp("\\{\\s*\\$?" + name + "\\s*\\}", "g"), String(params[name]));
  });
  return text;
} };
vm.createContext(sandbox);
vm.runInContext(read(path.join(SETTINGS, "settings-vibe-limits.js")), sandbox, {
  filename: "settings-vibe-limits.js"
});

function settle(rounds) {
  var left = rounds || 40;
  return new Promise(function (resolve) {
    (function tick() { if (left-- <= 0) { return resolve(); } setImmediate(tick); })();
  });
}
function field(name) { return dom.document.getElementById(name); }
function putCalls() {
  return calls.filter(function (call) { return call.options.method === "PUT"; });
}
function lastPut() {
  var list = putCalls();
  return list.length ? list[list.length - 1] : null;
}

/* ── Ceilings mirrored from the Rust source ──────────────────────────────── */

var V = sandbox.window.GBSettingsVibeLimits;
check("GBSettingsVibeLimits published", !!V);
check("loadVibeLimitsPanel hook published", typeof sandbox.window.loadVibeLimitsPanel === "function");
check("cap ceiling matches policy.rs", V.CEILING.cap.min === rustNumber("policy.rs", "MIN_PROJECTS_PER_KIND") &&
  V.CEILING.cap.max === rustNumber("policy.rs", "MAX_PROJECTS_PER_KIND_LIMIT"),
  JSON.stringify(V.CEILING.cap) + " vs rust " + rustNumber("policy.rs", "MAX_PROJECTS_PER_KIND_LIMIT"));
check("timeout ceiling matches policy.rs", V.CEILING.timeout.min === rustNumber("policy.rs", "MIN_RUN_TIMEOUT_SECS") &&
  V.CEILING.timeout.max === rustNumber("policy.rs", "MAX_RUN_TIMEOUT_SECS"),
  JSON.stringify(V.CEILING.timeout) + " vs rust " + rustNumber("policy.rs", "MAX_RUN_TIMEOUT_SECS"));
check("defaults match settings.rs", V.DEFAULTS.max_projects_per_kind === rustNumber("settings.rs", "MAX_PROJECTS_PER_KIND") &&
  V.DEFAULTS.run_timeout_secs === rustNumber("settings.rs", "RUN_TIMEOUT_SECS") &&
  V.DEFAULTS.llm_cost_per_1m_tokens === rustNumber("settings.rs", "LLM_COST_PER_1M_TOKENS"),
  JSON.stringify(V.DEFAULTS));
check("checkField refuses 101", V.checkField("cap", "101").ok === false);
check("checkField accepts 100", V.checkField("cap", "100").value === 100);
check("checkField refuses 86401", V.checkField("timeout", "86401").ok === false);
check("checkField refuses a negative price", V.checkField("price", "-1").ok === false);
check("checkField refuses a fraction of a project", V.checkField("cap", "2.5").ok === false);
check("checkField refuses text", V.checkField("timeout", "ten").ok === false);

/* ── Harness body ────────────────────────────────────────────────────────── */

(async function run() {
  await sandbox.window.loadVibeLimitsPanel();
  await settle();

  /* 1 — the GET populates the fields. */
  check("panel loads the project list", field("vibe-limits-project").children.length === 1 &&
    field("vibe-limits-project").value === "project-1");
  var orgGet = calls.filter(function (call) { return call.url.indexOf("/api/vibe/policy?branch_id=branch-1") === 0; });
  check("branch policy read with the project's branch", orgGet.length === 1, JSON.stringify(calls.map(function (c) { return c.url; })));
  check("cap field populated from GET", field("vibe-limit-cap").value === "2", field("vibe-limit-cap").value);
  check("timeout field populated from GET", field("vibe-limit-timeout").value === "600", field("vibe-limit-timeout").value);
  check("price field populated from GET", field("vibe-limit-price").value === "0", field("vibe-limit-price").value);
  check("project timeout populated", field("vibe-project-timeout").value === "900", field("vibe-project-timeout").value);
  check("project price populated", field("vibe-project-price").value === "3.5", field("vibe-project-price").value);
  check("cap ceiling is shown", /between 1 and 100/.test(field("vibe-limit-cap-ceiling").textContent),
    field("vibe-limit-cap-ceiling").textContent);
  check("timeout ceiling is shown", /86400/.test(field("vibe-limit-timeout-ceiling").textContent),
    field("vibe-limit-timeout-ceiling").textContent);
  check("price ceiling is shown", /zero or more/.test(field("vibe-limit-price-ceiling").textContent),
    field("vibe-limit-price-ceiling").textContent);

  /* 2 — a changed value PUTs exactly the documented body. */
  field("vibe-limit-cap").value = "5";
  field("vibe-limits-save").click();
  await settle();
  var orgPut = lastPut();
  check("branch save PUTs /api/vibe/policy", orgPut && orgPut.url === "/api/vibe/policy", orgPut && orgPut.url);
  var orgSent = orgPut ? JSON.parse(orgPut.options.body) : null;
  check("branch body is the documented shape", JSON.stringify(orgSent) === JSON.stringify({
    branch_id: "branch-1", max_projects_per_kind: 5, run_timeout_secs: 600, llm_cost_per_1m_tokens: 0
  }), JSON.stringify(orgSent));
  check("saved cap is what the server stored", field("vibe-limit-cap").value === "5", field("vibe-limit-cap").value);
  check("status reports the save", /Branch limits saved/.test(field("vibe-limits-status").textContent),
    field("vibe-limits-status").textContent);
  check("no alert after a good save", field("vibe-limits-alert").hidden === true);

  /* 3 — a value above the ceiling is refused client-side, with the ceiling. */
  var putsBefore = putCalls().length;
  field("vibe-limit-cap").value = "500";
  field("vibe-limits-save").click();
  await settle();
  check("out-of-range save did not reach the server", putCalls().length === putsBefore,
    String(putCalls().length) + " vs " + putsBefore);
  check("out-of-range alert names the ceiling", field("vibe-limits-alert").hidden === false &&
    /100/.test(field("vibe-limits-alert").textContent), field("vibe-limits-alert").textContent);
  check("out-of-range field is marked invalid", field("vibe-limit-cap").getAttribute("aria-invalid") === "true");

  /* 4 — a failed save restores the previous values behind role=alert. */
  field("vibe-limit-cap").value = "7";
  field("vibe-limit-timeout").value = "1200";
  field("vibe-limit-price").value = "1.5";
  mode.orgPut = "refuse";
  field("vibe-limits-save").click();
  await settle();
  var alert = field("vibe-limits-alert");
  check("refused save shows role=alert", alert.getAttribute("role") === "alert" && alert.hidden === false);
  check("refused save explains itself", /Could not save the limits/.test(alert.textContent), alert.textContent);
  check("refused save restores the cap", field("vibe-limit-cap").value === "5", field("vibe-limit-cap").value);
  check("refused save restores the timeout", field("vibe-limit-timeout").value === "600", field("vibe-limit-timeout").value);
  check("refused save restores the price", field("vibe-limit-price").value === "0", field("vibe-limit-price").value);
  mode.orgPut = "forbidden";
  field("vibe-limits-save").click();
  await settle();
  check("403 names the admin rule", /organization admin/.test(field("vibe-limits-alert").textContent),
    field("vibe-limits-alert").textContent);
  mode.orgPut = "ok";

  /* 5 — the project endpoint gets only the run-scoped keys. */
  field("vibe-project-timeout").value = "1200";
  field("vibe-project-price").value = "2.25";
  field("vibe-limits-project-save").click();
  await settle();
  var projectPut = lastPut();
  check("project save PUTs the project limits path",
    projectPut && projectPut.url === "/api/vibe/projects/project-1/limits", projectPut && projectPut.url);
  var projectSent = projectPut ? JSON.parse(projectPut.options.body) : null;
  check("project body is the documented shape", JSON.stringify(projectSent) === JSON.stringify({
    run_timeout_secs: 1200, llm_cost_per_1m_tokens: 2.25
  }), JSON.stringify(projectSent));
  check("project save never sends the cap", projectSent && projectSent.max_projects_per_kind === undefined);
  check("project save never sends a branch", projectSent && projectSent.branch_id === undefined);
  check("saved project timeout is what the server stored", field("vibe-project-timeout").value === "1200",
    field("vibe-project-timeout").value);

  /* 5b — no project yet: defaults are shown read-only, no branch is invented. */
  mode.projectsEmpty = true;
  await sandbox.window.loadVibeLimitsPanel();
  await settle();
  var emptyPuts = putCalls().length;
  var policyGets = calls.filter(function (call) { return call.url.indexOf("/api/vibe/policy") === 0; });
  check("no project: select says so", field("vibe-limits-project").value === "" &&
    /No projects yet/.test(field("vibe-limits-project").children[0].textContent),
    field("vibe-limits-project").children[0].textContent);
  check("no project: policy read without a branch",
    policyGets.length && policyGets[policyGets.length - 1].url === "/api/vibe/policy",
    policyGets.length ? policyGets[policyGets.length - 1].url : "none");
  check("no project: defaults still populate", field("vibe-limit-cap").value === "2" &&
    field("vibe-limit-timeout").value === "600", field("vibe-limit-cap").value + "/" + field("vibe-limit-timeout").value);
  check("no project: status says the limits are the defaults",
    /No Vibe project yet/.test(field("vibe-limits-status").textContent), field("vibe-limits-status").textContent);
  field("vibe-limits-save").click();
  await settle();
  check("no project: save sends nothing", putCalls().length === emptyPuts);
  check("no project: alert explains why", field("vibe-limits-alert").hidden === false &&
    /No Vibe project yet/.test(field("vibe-limits-alert").textContent), field("vibe-limits-alert").textContent);
  mode.projectsEmpty = false;

  /* 6 — the shipped markup and the shipped loader. */
  var partial = read(path.join(SETTINGS, "partials", "21_vibe_limits.html"));
  var host = read(path.join(SETTINGS, "partials", "04_integrations_billing.html"));
  check("Vibe section chains the limits partial",
    host.indexOf("/suite/settings/partials/21_vibe_limits.html") >= 0);
  ["vibe-limits-card", "vibe-limit-cap", "vibe-limit-timeout", "vibe-limit-price", "vibe-limits-save",
    "vibe-limits-status", "vibe-limits-alert", "vibe-project-limits-card", "vibe-limits-project",
    "vibe-project-timeout", "vibe-project-price", "vibe-limits-project-save", "vibe-project-limits-status",
    "vibe-project-limits-alert"].forEach(function (name) {
    check("partial has #" + name, partial.indexOf('id="' + name + '"') >= 0);
  });
  check("both alert regions are role=alert", (partial.match(/role="alert"/g) || []).length === 2);
  check("admin scripts load the panel",
    read(path.join(SETTINGS, "partials", "05_admin_scripts.html")).indexOf("settings-vibe-limits.js") >= 0);

  /* 7 — i18n: every key the panel asks for exists in all ten catalogs. */
  var used = {};
  var moduleSrc = read(path.join(SETTINGS, "settings-vibe-limits.js"));
  var re = /(settings-vibe-limits-[a-z-]+)/g;
  var hit;
  while ((hit = re.exec(moduleSrc))) { used[hit[1]] = true; }
  while ((hit = re.exec(partial))) { used[hit[1]] = true; }
  check("panel asks for 20+ keys", Object.keys(used).length >= 20, String(Object.keys(used).length));
  LOCALE_IDS.forEach(function (locale) {
    var catalog = read(path.join(LOCALES, locale, "ui-settings.ftl"));
    var missing = Object.keys(used).filter(function (key) {
      return catalog.indexOf("\n" + key + " = ") < 0 && catalog.indexOf("^" + key + " = ") < 0;
    });
    check("locale " + locale + " has all " + Object.keys(used).length + " keys", missing.length === 0, missing.join(", "));
  });

  /* 8 — house rules. */
  [["settings-vibe-limits.js", path.join(SETTINGS, "settings-vibe-limits.js")],
    ["partials/21_vibe_limits.html", path.join(SETTINGS, "partials", "21_vibe_limits.html")],
    ["partials/04_integrations_billing.html", path.join(SETTINGS, "partials", "04_integrations_billing.html")]]
    .forEach(function (pair) {
      var count = lineCount(pair[1]);
      check("under 450 lines: " + pair[0], count < 450, String(count));
      check("no CDN link: " + pair[0], !/(https?:)?\/\/(cdn|unpkg|jsdelivr)/i.test(read(pair[1])));
    });

  console.log("=".repeat(64));
  console.log("TOTAL: " + (PASS + FAIL) + " | PASS: " + PASS + " | FAIL: " + FAIL);
  console.log("=".repeat(64));
  process.exitCode = FAIL === 0 ? 0 : 1;
})();
