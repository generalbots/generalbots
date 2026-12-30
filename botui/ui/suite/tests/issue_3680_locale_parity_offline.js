"use strict";
/* #3680 — new Mail/Calendar/Chat/work-item keys exist in all 10 locale catalogs.
 * Run: node botui/ui/suite/tests/issue_3680_locale_parity_offline.js */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const ROOT = path.resolve(__dirname, "../../../..");
const locales = ["en", "de", "es", "fr", "it", "ja", "ko", "pt-BR", "ru", "zh-CN"];
const files = {
  "email.ftl": [
    "mail-followup-from-email", "mail-followup-participants",
    "mail-followup-participants-empty", "mail-rail-resize-label",
    "mail-rail-resize-hint", "mail-draft-minimized-label"
  ],
  "ui-productivity.ftl": [
    "calendar-share-permission-read", "calendar-read-only-reason",
    "calendar-review-title", "calendar-review-no-send",
    "calendar-review-old-time", "calendar-review-proposed-time",
    "calendar-review-timezone", "calendar-review-organizer",
    "calendar-review-organizer-unknown", "calendar-review-attendees-label",
    "calendar-review-attendees", "calendar-review-attendees-none",
    "calendar-review-confirm", "calendar-review-cancel",
    "calendar-ask-chat-question"
  ],
  "ui-chat.ftl": [
    "chat-conversation-search-label", "chat-conversation-search-placeholder",
    "chat-conversation-search-loading", "chat-conversation-search-empty",
    "chat-conversation-search-failed", "chat-conversation-search-open"
  ],
  "entity-chat.ftl": [
    "work-item-source-chip-label", "work-item-source-mail",
    "work-item-source-calendar", "work-item-return",
    "work-item-remove", "work-item-removed", "work-item-returned",
    "work-item-return-unavailable"
  ]
};
for (const loc of locales) {
  for (const [file, keys] of Object.entries(files)) {
    const text = fs.readFileSync(path.join(ROOT, "botlib/locales", loc, file), "utf8");
    for (const key of keys) {
      assert(new RegExp("^" + key.replace(/[-/\\^$*+?.()|[\]{}]/g, "\\$&") + "\\s*=", "m").test(text),
        `${loc}/${file} missing ${key}`);
    }
  }
}
console.log("issue 3680 locale key parity: PASS");
