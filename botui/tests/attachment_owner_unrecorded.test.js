"use strict";

// #3644 follow-up — static guard for the attachment ownership contract.
//
// The preview route must keep answering 404 (never 200 with bytes) for an
// unowned file, and the chat surfaces must explain the fail-closed case from
// the `X-GB-Attachment-Status` header instead of showing a mute error. This is
// a source-level check: no server, database, Drive or browser is involved.

const fs = require("fs");
const path = require("path");

const ROOT = path.join(__dirname, "..", "..");
const ROUTE = path.join(
  ROOT,
  "botserver",
  "src",
  "main_module",
  "routes",
  "chat_history",
  "attachment.rs"
);
const CHANNEL = path.join(
  ROOT,
  "botserver",
  "src",
  "main_module",
  "routes",
  "channel_support.rs"
);
const SURFACES = [
  path.join(ROOT, "botui", "ui", "suite", "chat", "messages", "40_artifact.js"),
  path.join(
    ROOT,
    "botui",
    "ui",
    "suite",
    "chat",
    "assistant-parity",
    "05_attach_panel.js"
  ),
  path.join(
    ROOT,
    "botui",
    "ui",
    "suite",
    "assistant",
    "modules",
    "13_attachpanel.js"
  ),
  path.join(
    ROOT,
    "botui",
    "ui",
    "suite",
    "drive",
    "modules",
    "05_files_conversation.js"
  ),
];
const LOCALES = [
  "en",
  "it",
  "ru",
  "pt-BR",
  "es",
  "fr",
  "de",
  "ja",
  "ko",
  "zh-CN",
];
const KEY = "chat-attachment-owner-unrecorded";

let failed = 0;
function requireText(file, needles, label) {
  const text = fs.readFileSync(file, "utf8");
  for (const needle of needles) {
    if (!text.includes(needle)) {
      failed += 1;
      console.error(
        "FAIL " + label + ": " + path.relative(ROOT, file) + " misses " + needle
      );
    }
  }
}

requireText(
  ROUTE,
  [
    'X-GB-Attachment-Status',
    '"owner-unrecorded"',
    "StatusCode::NOT_FOUND",
    "attachment_owner_matches",
  ],
  "preview fail-closed"
);
requireText(
  CHANNEL,
  ["attachment_owner_token", "attachment_owner_path", "inbox_upload_name"],
  "channel owner write"
);
for (const surface of SURFACES) {
  requireText(
    surface,
    ["X-GB-Attachment-Status", KEY],
    "chat explanation"
  );
}
for (const locale of LOCALES) {
  requireText(
    path.join(ROOT, "botlib", "locales", locale, "ui-chat.ftl"),
    [KEY + " ="],
    "catalog " + locale
  );
}

if (failed) {
  console.error(failed + " attachment-owner guard failure(s)");
  process.exit(1);
}
console.log("attachment owner guard: OK");
