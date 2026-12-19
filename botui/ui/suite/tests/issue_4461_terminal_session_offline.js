#!/usr/bin/env node
"use strict";

/*
 * #4461 — A transport acknowledgement must not be presented as a ready shell.
 *
 * This is an offline source contract test. The runtime fixture is deliberately
 * not started here: it belongs to UAT where the terminal websocket and VM can
 * be controlled safely.
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");

const source = fs.readFileSync(
  path.resolve(__dirname, "../js/terminal-session.js"),
  "utf8"
);

const connected = source.match(/if \(message\.type === "connected"\) \{([\s\S]*?)\n\s*\}/);
assert.ok(connected, "terminal session handles transport connected messages");
assert.ok(!/tab\.state\s*=\s*["']connected["']/.test(connected[1]),
  "transport connected does not claim that the shell is ready");
assert.ok(/disableStdin\s*=\s*true/.test(connected[1]),
  "stdin remains disabled until the structured ready state arrives");
assert.ok(/stateName === "ready"/.test(source),
  "the structured ready state is the only readiness transition");

console.log("issue_4461_terminal_session_offline: 4 checks passed");
