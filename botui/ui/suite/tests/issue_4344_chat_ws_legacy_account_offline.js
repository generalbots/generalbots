"use strict";
/* #4344/#4302 — Chat welcome binding must accept legacy frames without a
 * separate account_id (compared to user_id), reject mismatches with a valid
 * browser close code (4000-4999, never 1008), and preserve modern checks.
 * Run: node botui/ui/suite/tests/issue_4344_chat_ws_legacy_account_offline.js */
var fs = require("fs");
var path = require("path");
var vm = require("vm");
var assert = require("assert");

var ROOT = process.env.GB_SRC_ROOT || path.resolve(__dirname, "../../../..");
var wsSource = fs.readFileSync(path.join(ROOT, "botui/ui/suite/chat/chat-websocket_b.js"), "utf8");
var multiSource = fs.readFileSync(path.join(ROOT, "botui/ui/suite/chat/modules/multichat/04_socket.js"), "utf8");
var passed = 0;

function fail(message) { throw new Error(message); }
function check(cond, message) { if (!cond) fail(message); passed += 1; }

function makeContext() {
  var created = [];
  function FakeWebSocket(url) {
    this.url = url;
    this.readyState = 1;
    this.closeCalls = [];
    created.push(this);
  }
  FakeWebSocket.OPEN = 1;
  FakeWebSocket.prototype.close = function (code, reason) {
    this.closeCalls.push([code, reason]);
    if (code !== 1000 && !(code >= 3000 && code <= 4999)) {
      var error = new Error("InvalidAccessError: close code " + code);
      error.name = "InvalidAccessError";
      throw error;
    }
    this.readyState = 3;
  };
  var listeners = {};
  var timers = [];
  var ctx = {
    console: console,
    JSON: JSON,
    Object: Object,
    String: String,
    Date: Date,
    Math: Math,
    RegExp: RegExp,
    encodeURIComponent: encodeURIComponent,
    URLSearchParams: URLSearchParams,
    setTimeout: function (fn) { timers.push(fn); return timers.length; },
    clearTimeout: function () {},
    window: null,
    WebSocket: FakeWebSocket,
    WS_BASE_URL: "wss://",
    CHAT_CONNECT_TIMEOUT_MS: 12000,
    chatDialSeq: 0,
    ChatState: {
      pendingSocket: null, ws: null, offlineQueue: [], pendingSend: null, pendingText: "",
      currentSessionId: "sess-1", currentUserId: "acct-uuid", currentBotId: "bot-1",
      currentBotName: "default", chatAccountId: "acct-uuid", reconnectAttempts: 0,
      lastFrameAt: 0, botUnavailable: false, botUnavailableFor: null
    },
    location: { host: "pragmatismo.generalbots.org", protocol: "https:" },
    __GB_SESSION__: { user_id: "acct-uuid" },
    document: { getElementById: function () { return null; }, querySelector: function () { return null; } },
    addEventListener: function (name, fn) { listeners[name] = fn; },
    updateConnectionStatus: function () {},
    probeBotAccess: function () {},
    clearChatConnectTimeout: function () {},
    showBotUnavailable: function () {},
    showAuthRequired: function () {},
    showProbeError: function () {},
    flushQueued: function () {},
    announceConnection: function () {},
    applyThemeData: function () {},
    setChatStatus: function () {},
    notifySteering: function () {},
    MessageType: { USER: 1, BOT_RESPONSE: 2, UI_ACTION: 3 },
    _created: created, _timers: timers
  };
  ctx.window = ctx;
  ctx.globalThis = ctx;
  vm.createContext(ctx);
  vm.runInContext(wsSource, ctx, { filename: "chat-websocket_b.js" });
  return ctx;
}

function dialAndFrame(frame) {
  var ctx = makeContext();
  vm.runInContext("dialChatSocket(chatDialSeq)", ctx);
  var ws = ctx._created[ctx._created.length - 1];
  check(!!ws, "WebSocket created");
  var thrown = null;
  try {
    ws.onmessage({ data: JSON.stringify(frame) });
  } catch (error) { thrown = error; }
  return { ctx: ctx, ws: ws, thrown: thrown };
}

// 1. Legacy server (production 88d60463): no account_id key, user_id equals auth account.
var legacy = dialAndFrame({ type: "connected", session_id: "sess-1", user_id: "acct-uuid", bot_id: "bot-1" });
check(!legacy.thrown, "legacy welcome does not throw invalid close code: " + (legacy.thrown && legacy.thrown.message));
check(legacy.ws.closeCalls.length === 0, "legacy welcome is accepted without close");
check(legacy.ctx.ChatState.ws === legacy.ws, "legacy welcome binds ChatState.ws");
check(legacy.ctx.ChatState.pendingSocket === null, "legacy welcome clears pendingSocket");

// 2. Legacy frame with a different conversation user must still be rejected safely.
var legacyMismatch = dialAndFrame({ type: "connected", session_id: "sess-1", user_id: "other-user", bot_id: "bot-1" });
check(!legacyMismatch.thrown, "legacy mismatch close uses valid browser code: " + (legacyMismatch.thrown && legacyMismatch.thrown.message));
check(legacyMismatch.ws.closeCalls.length === 1, "legacy mismatch closes socket once");
check(legacyMismatch.ws.closeCalls[0][0] === 4008, "legacy mismatch uses valid 4008 close code");
check(legacyMismatch.ctx.ChatState.ws === null, "legacy mismatch never binds ChatState.ws");

// 3. Modern frame with matching separate account_id is accepted.
var modern = dialAndFrame({ type: "connected", session_id: "sess-1", user_id: "bot-user-uuid", bot_id: "bot-1", account_id: "acct-uuid" });
check(!modern.thrown && modern.ws.closeCalls.length === 0 && modern.ctx.ChatState.ws === modern.ws,
  "modern matching account_id welcome accepted");

// 4. Modern frame with explicit mismatched/null account_id is rejected with valid code.
var modernMismatch = dialAndFrame({ type: "connected", session_id: "sess-1", user_id: "acct-uuid", bot_id: "bot-1", account_id: null });
check(!modernMismatch.thrown && modernMismatch.ws.closeCalls.length === 1 &&
  modernMismatch.ws.closeCalls[0][0] === 4008 && modernMismatch.ctx.ChatState.ws === null,
  "modern explicit null account_id mismatch rejected with 4008");

// 5. No invalid application close code remains in either socket module.
check(multiSource.indexOf("close(1008") === -1, "multichat no longer calls close(1008)");
check(wsSource.indexOf("close(1008") === -1, "main chat no longer calls close(1008)");

console.log("issue 4344/4302 chat websocket legacy account compatibility: PASS (" + passed + " checks)");
