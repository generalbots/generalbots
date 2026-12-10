"use strict";

// #3289 — the in-chat provider setup contract:
//   * cancel before submit never reaches the control plane;
//   * create is followed by POST .../test and the recorded last_test_status;
//   * the pending provider and original request survive a reload/OAuth return;
//   * a role gate runs before any credential field is rendered;
//   * connect.start no longer advertises a "leave chat" ui_hint.

const assert = require("assert");
const fs = require("fs");
const path = require("path");

const root = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(root, rel), "utf8");

const connect = read("botui/ui/suite/chat/chat-connect.js");
const forms = read("botui/ui/suite/chat/modules/72_surface_forms.js");
const flow = read("botui/ui/suite/chat/modules/72_surface_connect.js");
const context = read("botserver/crates/botintegrations/src/handlers_context.rs");
const command = read("botserver/src/core/bot/api_catalog/execute_integrations.rs");

assert.match(connect, /gb_connect_pending/);
assert.match(connect, /original_request/);
assert.match(connect, /original_request: connectOriginalRequest\(\)/);
assert.match(connect, /resumePendingConnect/);
assert.match(connect, /connectResumeInsertedFor/);
assert.match(connect, /window\.addMessage/);
assert.match(connect, /scheduleOAuthResume/);
assert.match(connect, /Object\.keys\(params\)\.forEach/);
assert.match(connect, /can_connect === false/);
assert.match(connect, /chat-connect-forbidden-role/);
assert.match(connect, /sendConnectContinuation/);

assert.match(forms, /data-gb-connect-cancel/);
assert.match(forms, /GBConnectFlow\.cancel/);
assert.match(forms, /chat-connect-cancelled/);

assert.match(flow, /\/test"/);
assert.match(flow, /last_test_status/);
assert.match(flow, /method: "DELETE"/);
assert.match(flow, /chat-connect-continue/);
assert.match(flow, /connectPendingState\(null\)/);
// #3289 — once the connection is created the Cancel control is hidden instead
// of staying visible with a handler that returns early.
assert.match(flow, /function connectComplete\(/);
assert.match(flow, /data-gb-connect-complete", "true"/);
assert.match(flow, /data-gb-connect-state", "connected"/);
assert.match(flow, /connectCancelControl\(form, false\)/);
assert.match(flow, /connectComplete\(card, form\)/);

assert.match(context, /fn can_connect/);
assert.match(context, /"can_connect": may_connect/);
assert.match(context, /"role": role/);
assert.ok(!command.includes("ui_hint"), "connect.start must not advertise a leave-chat ui_hint");
assert.match(command, /"connect_card": format!\("app:\/\/integrations\?provider=\{\}", item\.id\)/);

console.log("#3289 in-chat connect flow contract passed");
