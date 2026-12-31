#!/usr/bin/env node
"use strict";

/* #4756 — scoped sample alert timeline, metadata-only snapshots, logs,
   baseline metrics and fixture-only actions are readable and localized. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const ROOT = path.resolve(__dirname, "../../../../..");
function read(relative) { return fs.readFileSync(path.join(ROOT, relative), "utf8"); }

const backend = read("botserver/crates/botmonitoring/src/fixture_activity.rs");
const tile = read("botserver/crates/botmonitoring/src/tile_drilldown.rs");
assert.match(backend, /alert_events: vec!/);
assert.match(backend, /status: "firing"/);
assert.match(backend, /status: "resolved"/);
assert.match(backend, /has_image: false/);
assert.match(backend, /baseline_metrics: vec!/);
assert.match(backend, /logs: vec!/);
assert.match(backend, /\/api\/monitoring\/live\/fixture\/activity/);
assert.match(backend, /\/api\/monitoring\/live\/fixture\/alerts\/:event_id\/action/);
const scope = read("botserver/crates/botmonitoring/src/fixture.rs");
assert.match(scope, /user\.is_authenticated\(\)/);
for (const claim of ["org", "user_id"]) {
  assert.ok(scope.includes("tenant::" + claim + "_from_request(headers)"));
}
const governance = read("botserver/src/main_module/routes/feature_merge_platform/governance.rs");
const resolver = governance.slice(governance.indexOf("fn fixture_branch("), governance.indexOf("fn active_session_count("));
assert.match(scope, /state\.fixture_branch\(headers, org\)/);
assert.match(scope, /id != user\.user_id/);
assert.match(scope, /user\.organization_id\.is_some_and/);
assert.match(resolver, /tenant::branch_from_request\(headers, &mut conn\)/);
assert.match(resolver, /scope\.allowed\.then_some\(branch_id\)/);
assert.doesNotMatch(scope + backend + tile + resolver, /from_headers|x-tenant|x-branch/i);
assert.equal((backend.match(/MonitoringScope::verified/g) || []).length, 2);
assert.match(tile, /MonitoringScope::verified/);
assert.match(tile, /Err\(_\) => \(Vec::new\(\), None\)/);
assert.match(backend, /Role::Admin \| Role::SuperAdmin/);
assert.match(backend, /event\.status != "firing"/);
assert.match(tile, /pub fixture_activity: Option<FixtureActivity>/);

class Node {
  constructor(tag) {
    this.tag = tag;
    this.children = [];
    this.attrs = {};
    this._text = "";
    this.hidden = false;
    this.disabled = false;
  }
  appendChild(child) { this.children.push(child); return child; }
  replaceChildren(...children) { this.children = children; }
  setAttribute(name, value) { this.attrs[name] = String(value); }
  getAttribute(name) { return this.attrs[name] || null; }
  addEventListener(name, callback) { this["on" + name] = callback; }
  set textContent(value) { this._text = String(value); this.children = []; }
  get textContent() { return this._text + this.children.map(child => child.textContent).join(""); }
  querySelector(selector) {
    if (selector === "[data-fixture-activity-content]") return this.content || null;
    if (selector === "[data-fixture-activity-status]") return this.status || null;
    return null;
  }
}
const host = new Node("section");
host.content = new Node("div");
host.status = new Node("p");
const panel = { querySelector(selector) { return selector === "[data-drilldown-fixture-activity]" ? host : null; } };
let actionRequest;
const context = {
  window: {
    gbT(_key, fallback) { return fallback; },
    GBSession: { async fetch(url, options) {
      actionRequest = { url, options };
      return { ok: true, json: async () => ({ id: "alert-a", status: "acknowledged", acted_at: "2026-12-30T12:00:00Z" }) };
    } },
  },
  document: { cookie: "csrf_token=sample-csrf", createElement(tag) { return new Node(tag); } },
  Promise,
  Date,
  encodeURIComponent,
};
vm.runInNewContext(read("botui/ui/suite/monitoring/live-drilldown-fixture.js"), context);
const activity = {
  alert_rules: [{ id: "rule-a", name_key: "monitoring-fixture-rule-latency", name: "Rule", enabled: true }],
  alert_events: [{ id: "alert-a", status: "firing", title_key: "title", message_key: "message", started_at: "2026-12-20T09:00:00Z" }],
  snapshots: [{ id: "snapshot-a", label_key: "snapshot", captured_at: "2026-12-20T09:00:00Z", has_image: false }],
  baseline_metrics: [{ id: "cpu", label_key: "cpu", value: 42, unit: "%" }],
  logs: [{ id: "log-a", at: "2026-12-20T09:00:00Z", level: "warn", service: "sample-monitor", message_key: "log" }],
};
context.window.GBMonitoringFixtureActivity.render(panel, activity);
assert.equal(host.hidden, false);
assert.match(host.content.textContent, /Sample rules/);
assert.match(host.content.textContent, /Sample alert timeline/);
assert.match(host.content.textContent, /Sample snapshots/);
assert.match(host.content.textContent, /Sample baseline metrics/);
assert.match(host.content.textContent, /Sample logs/);
const button = new Node("button");
button.attrs["data-fixture-event-id"] = "alert-a";
button.attrs["data-fixture-action"] = "acknowledge";
host.onclick({ target: { closest(selector) { return selector === "[data-fixture-action]" ? button : null; } } });

const localeKeys = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const keySet = source => source.split(/\r?\n/).map(line => /^([a-z0-9-]+)\s*=/.exec(line)).filter(Boolean).map(match => match[1]).sort();
const englishKeys = keySet(read("botlib/locales/en/monitoring.ftl"));
for (const locale of localeKeys) {
  assert.deepEqual(keySet(read(`botlib/locales/${locale}/monitoring.ftl`)), englishKeys, `${locale} catalog parity`);
}

setImmediate(() => {
  assert.equal(actionRequest.url, "/api/monitoring/live/fixture/alerts/alert-a/action");
  assert.equal(actionRequest.options.method, "POST");
  assert.deepEqual(JSON.parse(actionRequest.options.body), { action: "acknowledge" });
  assert.equal(actionRequest.options.headers["X-CSRF-Token"], "sample-csrf");
  assert.equal(activity.alert_events[0].status, "acknowledged");
  assert.match(host.status.textContent, /Sample alert updated/);
  context.window.GBMonitoringFixtureActivity.render(panel, null);
  assert.equal(host.hidden, true);
  assert.equal(host.content.textContent, "");
  assert.equal(host.status.textContent, "");
  assert.equal(host.__monitoringFixtureActivity, null);
  console.log("issue 4756 Monitoring fixture activity offline: PASS");
});
