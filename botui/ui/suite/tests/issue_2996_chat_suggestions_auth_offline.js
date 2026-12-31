"use strict";
/* #2996 — offline Chat suggestion rendering + cookie-session route auth checks.
 *
 * Covers the two live UAT findings:
 *   1. #suggestions stayed empty because a complete frame with no answer text
 *      (the server's start-of-conversation suggestions frame) returned before
 *      suggestions were rendered. Chips must render when available and an
 *      honest empty state must render when the bot offers none.
 *   2. /api/conversations/<sid>/autotasks and /api/user/workspace/tabs
 *      rejected HttpOnly cookie sessions with 401 because they parsed only
 *      Authorization: Bearer.
 *
 * No server, browser or cargo runs here.
 * Run: node botui/ui/suite/tests/issue_2996_chat_suggestions_auth_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

function makeElement(tag) {
  const el = {
    tagName: String(tag || "div").toUpperCase(),
    className: "",
    children: [],
    _html: "",
    _attrs: {},
    _classes: new Set(),
    textContent: "",
    classList: {
      add(name) { el._classes.add(name); },
      remove(name) { el._classes.delete(name); },
      contains(name) { return el._classes.has(name); },
    },
    setAttribute(name, value) { el._attrs[name] = String(value); },
    getAttribute(name) { return el._attrs[name] == null ? null : el._attrs[name]; },
    appendChild(child) { el.children.push(child); return child; },
  };
  Object.defineProperty(el, "innerHTML", {
    get() { return el._html; },
    set(value) { el._html = String(value); el.children = []; },
  });
  return el;
}

const suggestionsEl = makeElement("div");
const doc = {
  getElementById(id) { return id === "suggestions" ? suggestionsEl : null; },
  createElement(tag) { return makeElement(tag); },
};

const win = {
  console,
  document: doc,
  ChatState: {
    isStreaming: false,
    currentStreamingContent: "",
    currentReasoning: "",
    streamingBuffer: "",
    lastCompletedTurn: null,
  },
  gbT(key, fallback) {
    return key === "chat-no-suggestions-available"
      ? "No suggestions available"
      : (fallback == null ? key : fallback);
  },
};
win.window = win;
win.globalThis = win;
vm.createContext(win);
vm.runInContext(read("botui/ui/suite/chat/chat-suggestions.js"), win, {
  filename: "chat-suggestions.js",
});
vm.runInContext(read("botui/ui/suite/chat/messages/70_stream.js"), win, {
  filename: "70_stream.js",
});

// 1. A content-less complete frame must still render available suggestion chips.
win.processMessage({
  message_type: 2,
  is_complete: true,
  content: "",
  suggestions: ["Check inventory", { text: "Create report" }],
  switchers: [],
});
assert.strictEqual(suggestionsEl.children.length, 2, "suggestion chips rendered");
assert.strictEqual(suggestionsEl.children[0].className, "suggestion-chip");
assert.strictEqual(suggestionsEl.children[0].textContent, "Check inventory");
assert.strictEqual(suggestionsEl.children[1].textContent, "Create report");
assert(
  suggestionsEl.classList.contains("has-bot-suggestions"),
  "container marks bot suggestions visible"
);

// 2. No available suggestions must show an honest localized state, not blank UI.
win.processMessage({
  message_type: 2,
  is_complete: true,
  content: "",
  suggestions: [],
  switchers: [],
});
assert.strictEqual(suggestionsEl.children.length, 1, "single empty-state element");
assert.strictEqual(suggestionsEl.children[0].className, "suggestions-empty-state");
assert.strictEqual(
  suggestionsEl.children[0].textContent,
  "No suggestions available",
  "honest localized empty state"
);
assert(
  !suggestionsEl.classList.contains("has-bot-suggestions"),
  "empty state is not treated as chips"
);

// 3. Server contract: start suggestions frame is always sent (even empty) and
//    content-less bots without start.bas still emit it on connect.
const wsSuggestions = read("botserver/src/core/bot/ws/suggestions.rs");
assert(
  wsSuggestions.includes("Always send the start frame (even empty)"),
  "ws suggestions always sends the start frame"
);
assert(
  /"suggestions": suggestions,[\s\S]*"switchers": switchers,/.test(wsSuggestions),
  "start frame carries suggestions and switchers"
);
const wsMessage = read("botserver/src/core/bot/ws/message.rs");
assert(
  /if ast_content\.is_empty\(\) \{\s*send_start_suggestions\(/.test(wsMessage),
  "connect path sends suggestions even without start.bas"
);

// 4. Cookie-session auth contract for both failing chat routes.
const anonymousAuth = read("botserver/src/main_module/routes/anonymous_auth.rs");
assert(
  anonymousAuth.includes("pub(crate) fn credential_from_headers"),
  "shared header/cookie credential helper exists"
);
const credentialBody = anonymousAuth.slice(
  anonymousAuth.indexOf("pub(crate) fn credential_from_headers"),
  anonymousAuth.indexOf("/// The caller's credential: `Authorization: Bearer` first")
);
assert(credentialBody.includes("AUTHORIZATION"), "checks Authorization first");
assert(credentialBody.includes("COOKIE"), "falls back to Cookie header");
assert(credentialBody.includes("gb-access-token"), "reads HttpOnly session cookie");

const workspaceTabs = read("botserver/src/main_module/routes/workspace_tabs.rs");
assert(
  workspaceTabs.includes("credential_from_headers"),
  "workspace tabs use the shared cookie-capable credential resolver"
);
assert(
  !/\.strip_prefix\("Bearer "\)/.test(workspaceTabs),
  "workspace tabs no longer parse only a Bearer header"
);
const autotasks = read("botserver/src/main_module/routes/conversation_autotasks/mod.rs");
assert(
  autotasks.includes("credential_from_headers"),
  "conversation autotasks use the shared cookie-capable credential resolver"
);
assert(
  !/\.strip_prefix\("Bearer "\)/.test(autotasks),
  "conversation autotasks no longer parse only a Bearer header"
);
assert(
  autotasks.includes("resolve_chat_user_uuid"),
  "autotasks use the same identity mapping as chat sessions"
);

// 5. The honest empty-state label already exists in every locale catalogue.
const locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
for (const locale of locales) {
  const catalog = read(`botlib/locales/${locale}/ui-chat.ftl`);
  assert(
    catalog.includes("chat-no-suggestions-available = "),
    `${locale} has chat-no-suggestions-available`
  );
}
const css = read("botui/ui/suite/chat/chat-message-states-message.css");
assert(css.includes(".suggestions-empty-state"), "empty-state CSS ships");

console.log("issue 2996 chat suggestions/auth offline: PASS");
