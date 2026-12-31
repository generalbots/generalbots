"use strict";

/* Exercise the actual built-in Node starter over loopback. A blank brief
 * does not need an installed package, a VM, a provider, or a deployment. */
const test = require("node:test");
const assert = require("node:assert/strict");
const http = require("node:http");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const { once } = require("node:events");

test("blank Node starter serves its health probe and page on the requested port", { timeout: 5000 }, async t => {
  const templates = fs.readFileSync(path.resolve(__dirname,
    "../../../../botserver/crates/botvibe/src/templates.rs"), "utf8");
  const entry = templates.match(/const NODE_INDEX_JS: &str = r#"([\s\S]*?)"#;/);
  assert.ok(entry, "built-in Node entry exists");
  let server;
  const localHttp = {
    createServer(handler) {
      assert.equal(server, undefined, "only one server is created");
      server = http.createServer(handler);
      t.after(() => {
        server.closeAllConnections();
        server.close();
      });
      const listen = server.listen.bind(server);
      server.listen = (port, ready) => {
        assert.equal(port, 0, "starter respects PORT including ephemeral port selection");
        return listen(port, "127.0.0.1", ready);
      };
      return server;
    },
  };
  vm.runInNewContext(entry[1], {
    process: { env: { PORT: "0" } },
    require(name) {
      assert.equal(name, "http", "no dependency installation required");
      return localHttp;
    },
  }, { filename: "index.js", timeout: 1000 });
  await once(server, "listening");
  const origin = "http://127.0.0.1:" + server.address().port;
  const health = await fetch(origin + "/health", { signal: AbortSignal.timeout(1500) });
  assert.equal(health.status, 200);
  assert.deepEqual(await health.json(), { status: "ok" });
  const page = await fetch(origin, { signal: AbortSignal.timeout(1500) });
  assert.equal(page.status, 200);
  assert.match(page.headers.get("content-type"), /^text\/html/);
  assert.match(await page.text(), /<h1>Vibe Node<\/h1>/);
});
