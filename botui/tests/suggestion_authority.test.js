"use strict";
// #3574 — assistant suggestions request an action; authority stays server-side.
// Run: node botui/tests/suggestion_authority.test.js

const fs = require("fs");
const path = require("path");

const ROOT = path.join(__dirname, "..");
const REPO = path.join(ROOT, "..");
const SUGGESTIONS = path.join(ROOT, "ui", "suite", "chat", "chat-suggestions.js");
const PRODUCER = path.join(
  REPO,
  "botserver",
  "crates",
  "botbasic_comms",
  "src",
  "keywords",
  "add_suggestion",
  "suggestions.rs",
);
const DIRECT = path.join(
  REPO,
  "botserver",
  "src",
  "core",
  "bot",
  "pipeline",
  "tool_exec",
  "direct.rs",
);
const SCRIPT = path.join(
  REPO,
  "botserver",
  "src",
  "core",
  "bot",
  "pipeline",
  "tool_exec",
  "script.rs",
);
const LEGACY = path.join(
  REPO,
  "botserver",
  "src",
  "core",
  "bot",
  "ws",
  "stream",
  "tool_call.rs",
);

let passed = 0;
let failed = 0;

function check(condition, label, extra) {
  if (condition) {
    passed++;
  } else {
    failed++;
    console.error("FAIL " + label + (extra ? "\n  " + extra : ""));
  }
}

function read(file) {
  return fs.readFileSync(file, "utf8");
}

function count(haystack, needle) {
  return haystack.split(needle).length - 1;
}

const ui = read(SUGGESTIONS);
const producer = read(PRODUCER);
const direct = read(DIRECT);
const script = read(SCRIPT);
const legacy = read(LEGACY);

// The chip renders text, never HTML from the suggestion payload.
check(
  ui.indexOf("chip.textContent = suggestion.text") !== -1,
  "suggestion label is rendered as text",
);
check(
  ui.indexOf("chip.innerHTML") === -1,
  "suggestion label is never injected as HTML",
);

// Only the invoke_tool branch may submit a tool execution (message_type 6).
check(
  count(ui, "message_type: 6") === 1,
  "exactly one branch submits a tool execution",
);
const invokeStart = ui.indexOf('if (actionData.type === "invoke_tool")');
const invokeEnd = ui.indexOf('} else if (actionData.type === "switch_context"');
const invokeBranch = ui.slice(invokeStart, invokeEnd);
check(invokeStart !== -1 && invokeEnd > invokeStart, "invoke_tool branch exists");
check(
  invokeBranch.indexOf("message_type: 6") !== -1,
  "message_type 6 lives only in the invoke_tool branch",
);
check(
  invokeBranch.indexOf("tool_name: actionData.tool") !== -1,
  "the tool name comes from the server action, not the label",
);
check(
  invokeBranch.indexOf("if (ChatState.ws && ChatState.ws.readyState === WebSocket.OPEN)") !== -1,
  "tool execution requires an open session socket",
);

// Every other action is a normal message; a suggestion cannot smuggle a tool
// name into the message body.
["switch_context", "send_message", "select_context"].forEach(function (kind) {
  const start = ui.indexOf('actionData.type === "' + kind + '"');
  check(start !== -1, "action " + kind + " is handled");
});
check(
  ui.indexOf("window.sendMessage(sugg.text)") !== -1,
  "plain suggestions send an ordinary user message",
);

// The backend gates both the chip and the model tool call on the session
// association before running any script.
[["direct", direct], ["script", script], ["legacy ws", legacy]].forEach(function (entry) {
  const name = entry[0];
  const src = entry[1];
  check(
    src.indexOf("tool_action_is_authorized") !== -1,
    name + " path uses the shared authority gate",
  );
  check(
    src.indexOf("is_tool_associated_with_session") !== -1,
    name + " path checks session association",
  );
  check(
    src.indexOf("is_tool_associated_with_session") <
      src.indexOf("tool_action_is_authorized"),
    name + " path reads the association before deciding",
  );
});
check(
  legacy.indexOf("#3574") !== -1,
  "legacy ws path records the #3574 authority decision",
);

// The producer only describes an action; it never asserts an authority grant.
check(
  producer.indexOf('"type": "invoke_tool"') !== -1,
  "producer emits an invoke_tool suggestion",
);
check(
  producer.indexOf("authorized") === -1 && producer.indexOf('"role"') === -1,
  "producer must not put an authority/role grant in the suggestion payload",
);

console.log(
  "suggestion_authority: " +
    (failed === 0
      ? "ALL PASS (" + passed + " checks)"
      : failed + " FAILED (" + passed + " passed)"),
);
process.exit(failed === 0 ? 0 : 1);
