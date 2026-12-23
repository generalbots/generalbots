#!/usr/bin/env node
"use strict";
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

const html = read("botui/ui/suite/tasks/tasks.html");
const bootPos = html.indexOf("/suite/tasks/tasks-standalone-boot.js");
const intentPos = html.indexOf("/suite/tasks/tasks-intent-security.js");
assert.ok(bootPos >= 0, "tasks.html loads standalone boot");
assert.ok(intentPos > bootPos, "standalone boot runs before Tasks modules");
assert.match(html, /id="task-list"/);
assert.match(html, /id="task-deadline-section"/);
assert.match(html, /id="task-redistribute-modal"/);
const boot = read("botui/ui/suite/tasks/tasks-standalone-boot.js");
assert.match(boot, /window\.htmx/);
assert.match(boot, /\/suite\/js\/vendor\/htmx\.min\.js/);
assert.match(boot, /\/suite\/js\/htmx-auth\.js/);
assert.match(boot, /app\.id = "window-tasks"/);
assert.match(boot, /body > \.gb-state/);
assert.match(boot, /htmx\.process\(document\.body\)/);
assert.match(boot, /window\.gbLog/);

const decisions = read("botui/ui/suite/tasks/tasks-scoped-decisions.js");
const match = decisions.match(/function authHeaders\(extra\) \{[\s\S]*?\n\}/);
assert.ok(match, "global authHeaders present");
const doc = {
  cookie: "csrf_token=abc%20123; other=1",
  addEventListener: function () {},
  getElementById: function () { return null; },
  querySelectorAll: function () { return []; },
};
const win = { document: doc };
const ctx = { window: win, document: doc, Object: Object, Array: Array, String: String, decodeURIComponent: decodeURIComponent };
vm.runInNewContext(match[0] + "; window.authHeaders = authHeaders;", ctx);
const h1 = win.authHeaders({ "Content-Type": "application/json" });
assert.strictEqual(h1["X-CSRF-Token"], "abc 123");
assert.strictEqual(h1["Content-Type"], "application/json");
win.GBSecurity = { buildAuthHeaders: (base) => Object.assign({}, base, { Authorization: "Bearer test.jwt.token" }) };
const h2 = win.authHeaders({});
assert.strictEqual(h2.Authorization, "Bearer test.jwt.token");
assert.strictEqual(h2["X-CSRF-Token"], "abc 123");

const deadline = read("botui/ui/suite/tasks/tasks-deadline-response.js");
assert.match(deadline, /\/api\/tasks\/" \+ encodeURIComponent\(state\.taskId\) \+ "\/deadline\/respond"/);
assert.match(deadline, /expected_updated_at: state\.task/);
const reminders = read("botui/ui/suite/tasks/tasks-reminders.js");
assert.match(reminders, /\/deadline\/policy/);
assert.match(reminders, /data-gb-reminder-action="pause"/);
assert.match(reminders, /host\.id = "task-deadline-panel"/);
const redistribution = read("botui/ui/suite/tasks/tasks-redistribution.js");
assert.match(redistribution, /\/redistribution-preview/);
assert.match(redistribution, /\/redistribution-execute/);
assert.match(redistribution, /request_id: state\.requestId/);
assert.match(redistribution, /expected_updated_at: state\.task\.updated_at/);

console.log("issue 4301 Tasks standalone route and auth headers offline: PASS");
