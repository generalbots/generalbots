#!/usr/bin/env node
"use strict";
/*
 * #2996 — offline Meet notifications route/client regression.
 *
 * Live UAT opened /meet and recorded GET /api/meet/notifications?unread=true
 * returning 404 "No route matches this path." The server only mounted the
 * legacy /api/meet/mentions feed plus room-scoped notification routes, while
 * 75_attention.js polled the unmounted aggregate path. This checks both sides:
 *   - the aggregate alias and canonical feed routes stay mounted;
 *   - the notifications module requests a mounted feed and uses the mounted
 *     room-scoped read route, updating badge/state from the response.
 *
 * No server, browser, cargo or live UAT claim is involved.
 * Run: node scripts/tests/issue_2996_meet_notifications_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
let checks = 0;
function ok(condition, message) {
  assert(condition, `meet notifications offline: ${message}`);
  checks += 1;
}
function tokens(text, wanted, prefix) {
  for (const token of wanted) ok(text.includes(token), `${prefix}: ${token}`);
}

const configure = read("botserver/crates/botmeet/src/configure.rs");
tokens(
  configure,
  [
    '"/api/meet/mentions"',
    '"/api/meet/mentions/:id/read"',
    '"/api/meet/notifications"',
    '"/api/meet/notifications/:id/read"',
    "get(conversation_message_handlers::list_mentions)",
    "post(conversation_message_handlers::read_mention)",
    '&format!("{base}/:id/notifications")',
    '&format!("{base}/:id/notifications/:notification_id/read")',
    'for base in ["/conversations", "/api/meet/conversations"]',
  ],
  "Meet notification route wiring"
);
ok(
  configure.includes(
    '"/api/meet/notifications",\n            get(conversation_message_handlers::list_mentions),'
  ),
  "aggregate GET feed is mounted on /api/meet/notifications"
);

const attention = read("botui/ui/suite/meet/modules/75_attention.js");
const legacyMentions = read("botui/ui/suite/meet/modules/71b_mentions.js");
const state = read("botui/ui/suite/meet/modules/70_state.js");
tokens(
  attention,
  [
    'MM.request("/api/meet/mentions?unread=true")',
    'MM.base +',
    '"/notifications/" +',
    "encodeURIComponent(item.id)",
    '"/read"',
  ],
  "notifications panel client"
);
ok(
  !attention.includes("/api/meet/notifications"),
  "client no longer polls the unmounted /api/meet/notifications path"
);
tokens(
  legacyMentions,
  ['MM.request("/api/meet/mentions?unread=true")', '"/api/meet/mentions/"'],
  "legacy mentions module shares the mounted feed"
);
tokens(
  state,
  ['MM.base = "/api/meet/conversations"'],
  "room-scoped base path"
);

// Exercise loadNotifications and openNotification against a fake transport.
const requests = [];
const badge = { textContent: "", hidden: true };
const panel = { hidden: true, innerHTML: "", children: [], appendChild() {} };
const doc = {
  hidden: false,
  getElementById(id) {
    if (id === "mm-mentions-count") return badge;
    if (id === "mm-mentions-panel") return panel;
    return null;
  },
  createElement() {
    return {
      className: "",
      textContent: "",
      type: "",
      setAttribute() {},
      addEventListener() {},
      appendChild() {},
    };
  },
};
const notifications = [
  {
    id: "11111111-1111-4111-8111-111111111111",
    conversation_id: "22222222-2222-4222-8222-222222222222",
    conversation_name: "General",
    message_id: "33333333-3333-4333-8333-333333333333",
    kind: "mention",
    sender_name: "Eric",
  },
];
const win = {
  console,
  Promise,
  JSON,
  Date,
  Array,
  Object,
  String,
  encodeURIComponent,
  document: doc,
  addEventListener() {},
  removeEventListener() {},
  fetch() {
    throw new Error("bare fetch must not be used");
  },
  GBSession: {
    credentialVersion() {
      return 1;
    },
    fetch(url, init) {
      requests.push({ url, method: (init && init.method) || "GET" });
      if (url === "/api/meet/mentions?unread=true") {
        return Promise.resolve({
          ok: true,
          status: 200,
          json: () => Promise.resolve(notifications),
        });
      }
      if (
        url ===
        "/api/meet/conversations/22222222-2222-4222-8222-222222222222/notifications/" +
          "11111111-1111-4111-8111-111111111111/read"
      ) {
        return Promise.resolve({
          ok: true,
          status: 200,
          json: () => Promise.resolve({ success: true }),
        });
      }
      return Promise.resolve({
        ok: false,
        status: 404,
        json: () => Promise.resolve({ error: "not_found" }),
      });
    },
  },
};
win.window = win;
win.globalThis = win;
vm.createContext(win);
vm.runInContext(state, win, { filename: "70_state.js" });
vm.runInContext(attention, win, { filename: "75_attention.js" });
const MM = win.GBMeetMessaging;
ok(MM.base === "/api/meet/conversations", "client base path is set");

(async () => {
  const items = await MM.loadNotifications();
  ok(requests.length === 1, "one notification feed request");
  ok(
    requests[0].url === "/api/meet/mentions?unread=true" && requests[0].method === "GET",
    "feed request uses mounted legacy feed route"
  );
  ok(items.length === 1 && MM.state.notifications.length === 1, "notifications state filled");
  ok(badge.textContent === "1" && badge.hidden === false, "notification badge shows unread count");

  let selectedRoom = null;
  let closed = false;
  MM.closeMentions = () => {
    closed = true;
  };
  MM.selectRoom = (roomId) => {
    selectedRoom = roomId;
    return Promise.resolve();
  };
  MM.openNotification(notifications[0]);
  ok(
    requests[1].url ===
      "/api/meet/conversations/22222222-2222-4222-8222-222222222222/notifications/" +
        "11111111-1111-4111-8111-111111111111/read" &&
      requests[1].method === "POST",
    "mark-read posts to mounted room-scoped notification route"
  );
  ok(closed && selectedRoom === notifications[0].conversation_id, "click closes panel and selects room");
  ok(MM.state.notifications.length === 0 && badge.hidden === true, "read notification leaves local state");

  const html = read("botui/ui/suite/meet/meet.html");
  ok(html.includes("/suite/meet/modules/75_attention.js?v=3"), "meet shell busts attention module cache");
  console.log(`issue 2996 meet notifications offline: PASS checks=${checks}`);
})().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
