"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const source = require("node:fs").readFileSync(require.resolve("../vibe/vibe-websocket.js"), "utf8");
const flush = () => new Promise(setImmediate);

function fixture(status = 200) {
  const owner = { isConnected: true };
  const timers = new Map(), sockets = [], snapshots = [], replay = [], writes = [];
  let dispose;
  const ctx = {
    location: { host: "localhost", protocol: "http:" },
    document: { getElementById: () => owner },
    window: {
      GBAppLifecycle: { instanceId: () => "vibe", onDispose: (_, fn) => { dispose = fn; } },
      VibeRun: { onProgress: e => replay.push(e.run_id) }
    },
    WebSocket: class {
      constructor() { sockets.push(this); }
      close() { this.onclose({ code: 1000 }); }
    },
    gbStoreGet: () => [{ at: Date.now(), event: { run_id: "reviewed" } }],
    localStorage: { setItem: key => writes.push(key) },
    setTimeout: (fn, ms) => { timers.set(fn, ms); return fn; },
    clearTimeout: fn => timers.delete(fn),
    setVibeStatus() {},
    loadAll: () => snapshots.push("run"),
    loadRuns: () => snapshots.push("history"),
    loadSessions: () => snapshots.push("sessions"),
    vibeAuthFetch: async () => ({ status, ok: status === 200,
      json: async () => ({ is_authenticated: true, user_id: "a", session_id: "test" }) })
  };
  require("node:vm").runInNewContext(source, ctx);
  ctx.connectVibeWs();
  return { ctx, timers, sockets, snapshots, replay, writes, owner, dispose,
    async tick() {
      const fn = timers.keys().next().value;
      timers.delete(fn);
      fn();
      await flush();
    } };
}

test("one dropped connection refreshes the current snapshot without replaying events twice", async () => {
  const h = fixture();
  h.ctx.connectVibeWs();
  await flush();
  assert.equal(h.sockets.length, 1);
  const first = h.sockets[0];
  first.onopen();
  first.onerror();
  first.onclose({ code: 1006 });
  first.onclose({ code: 1006 });
  assert.deepEqual([...h.timers.values()], [1000]);
  await h.tick();
  h.sockets[1].onopen();
  first.onclose({ code: 1006 });
  assert.equal(h.timers.size, 0);
  assert.deepEqual(h.snapshots, ["run", "history", "sessions", "run", "history", "sessions"]);
  assert.deepEqual(h.replay, ["reviewed"]);
  assert.deepEqual(h.writes, []);
});

test("transient failures back off, and disposal cancels recovery", async () => {
  const h = fixture(503);
  await flush();
  for (const delay of [1000, 2000, 4000, 8000, 16000, 30000, 30000]) {
    assert.deepEqual([...h.timers.values()], [delay]);
    await h.tick();
  }
  h.dispose();
  assert.equal(h.timers.size, 0);
});

test("closing the window during auth or before retry prevents a late connection", async () => {
  const h = fixture();
  h.dispose();
  await flush();
  assert.equal(h.sockets.length, 0);
  const next = fixture();
  await flush();
  next.sockets[0].onclose({ code: 1006 });
  next.owner.isConnected = false;
  await next.tick();
  assert.equal(next.sockets.length, 1);
});

test("access denials and normal shutdown never start a retry loop", async () => {
  for (const status of [401, 403]) {
    const h = fixture(status);
    await flush();
    assert.equal(h.timers.size + h.sockets.length, 0);
  }
  for (const code of [1000, 1008, 4401, 4403]) {
    const h = fixture();
    await flush();
    h.sockets[0].onclose({ code });
    assert.equal(h.timers.size, 0);
  }
});

test("proxy upgrades followed by immediate disconnects keep backing off until a gateway frame", async () => {
  const h = fixture();
  await flush();
  for (const delay of [1000, 2000, 4000, 8000, 16000, 30000, 30000]) {
    const socket = h.sockets.at(-1);
    socket.onopen();
    socket.onclose({ code: 1006 });
    assert.deepEqual([...h.timers.values()], [delay]);
    await h.tick();
  }
  const recovered = h.sockets.at(-1);
  recovered.onopen();
  recovered.onmessage({ data: JSON.stringify({ type: "connected" }) });
  recovered.onclose({ code: 1006 });
  assert.deepEqual([...h.timers.values()], [1000]);
  assert.deepEqual(h.replay, ["reviewed"]);
});
