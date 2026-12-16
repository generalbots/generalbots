"use strict";

/*
 * #3556 — offline self-test for the Playwright-free browser-contract bootstrap.
 * It never launches a browser: a fake DevTools HTTP + WebSocket server proves
 * detection, the raw CDP client, the page API and the launch/skip/assertion
 * classification with throwaway servers in this process.
 */

const assert = require("node:assert/strict");
const crypto = require("node:crypto");
const http = require("node:http");

const harness = require("./browser_contract.cjs");

const WS_GUID = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";
let passed = 0;
let failed = 0;

function check(condition, label) {
  if (condition) {
    passed += 1;
    console.log("[PASS] " + label);
  } else {
    failed += 1;
    console.error("[FAIL] " + label);
  }
}

function writeFrame(socket, text) {
  const payload = Buffer.from(text, "utf8");
  let header;
  if (payload.length < 126) {
    header = Buffer.from([0x81, payload.length]);
  } else {
    header = Buffer.alloc(4);
    header[0] = 0x81;
    header[1] = 126;
    header.writeUInt16BE(payload.length, 2);
  }
  socket.write(Buffer.concat([header, payload]));
}

function readFrames(socket, onText) {
  let buffer = Buffer.alloc(0);
  socket.on("data", (chunk) => {
    buffer = Buffer.concat([buffer, chunk]);
    for (;;) {
      if (buffer.length < 2) return;
      const opcode = buffer[0] & 0x0f;
      const masked = (buffer[1] & 0x80) !== 0;
      let length = buffer[1] & 0x7f;
      let offset = 2;
      if (length === 126) {
        if (buffer.length < 4) return;
        length = buffer.readUInt16BE(2);
        offset = 4;
      } else if (length === 127) {
        if (buffer.length < 10) return;
        length = Number(buffer.readBigUInt64BE(2));
        offset = 10;
      }
      const maskSize = masked ? 4 : 0;
      if (buffer.length < offset + maskSize + length) return;
      const payload = Buffer.from(buffer.subarray(offset + maskSize, offset + maskSize + length));
      if (masked) {
        const mask = buffer.subarray(offset, offset + 4);
        for (let i = 0; i < payload.length; i += 1) payload[i] ^= mask[i & 3];
      }
      buffer = buffer.subarray(offset + maskSize + length);
      if (opcode === 0x8) {
        socket.end();
        return;
      }
      if (opcode === 0x1) onText(payload.toString("utf8"));
    }
  });
}

function startFakeCdp() {
  const state = { commands: [], upgrades: 0 };
  const server = http.createServer((request, response) => {
    const path = new URL(request.url, "http://127.0.0.1").pathname;
    const port = server.address().port;
    const json = (body, status) => {
      response.writeHead(status || 200, { "content-type": "application/json" });
      response.end(JSON.stringify(body));
    };
    if (path === "/json/version") {
      return json({ Browser: "Chrome/999.0.0.0", ProtocolVersion: "1.3", webSocketDebuggerUrl: `ws://127.0.0.1:${port}/devtools/browser/fake` });
    }
    if (path === "/json/list") {
      return json([{ id: "tab-1", type: "page", url: "about:blank", webSocketDebuggerUrl: `ws://127.0.0.1:${port}/devtools/page/tab-1` }]);
    }
    if (path === "/json/new") {
      return json({ id: "tab-2", type: "page", url: "about:blank", webSocketDebuggerUrl: `ws://127.0.0.1:${port}/devtools/page/tab-2` });
    }
    return json({}, 404);
  });
  server.on("upgrade", (request, socket) => {
    state.upgrades += 1;
    const accept = crypto.createHash("sha1").update(request.headers["sec-websocket-key"] + WS_GUID).digest("base64");
    socket.write("HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"
      + `Sec-WebSocket-Accept: ${accept}\r\n\r\n`);
    socket.on("error", () => {});
    readFrames(socket, (text) => {
      const message = JSON.parse(text);
      state.commands.push(message.method);
      const result = message.method === "Runtime.evaluate"
        ? { result: { type: "string", value: "fake-eval" } }
        : {};
      writeFrame(socket, JSON.stringify({ id: message.id, result }));
    });
  });
  return new Promise((resolve) => {
    server.listen(0, "127.0.0.1", () => resolve({ server, state }));
  });
}

function deadPort() {
  return new Promise((resolve) => {
    const server = http.createServer();
    server.listen(0, "127.0.0.1", () => {
      const port = server.address().port;
      server.close(() => resolve(port));
    });
  });
}

(async () => {
  const fake = await startFakeCdp();
  const endpoint = "http://127.0.0.1:" + fake.server.address().port;
  try {
    const dead = await deadPort();
    await assert.rejects(
      harness.detectBrowser({ GB_CDP_ENDPOINT: "http://127.0.0.1:" + dead }),
      (error) => error.kind === "launch" && error.code === "CDP_ENDPOINT_UNREACHABLE",
    );
    check(true, "a closed port is a typed no-browser skip");

    const plain = http.createServer((request, response) => {
      response.writeHead(404, { "content-type": "text/html" });
      response.end("<h1>Not Found</h1>");
    });
    await new Promise((resolve) => plain.listen(0, "127.0.0.1", resolve));
    await assert.rejects(
      harness.detectBrowser({ GB_CDP_ENDPOINT: "http://127.0.0.1:" + plain.address().port }),
      (error) => error.code === "CDP_ENDPOINT_UNREACHABLE",
    );
    await new Promise((resolve) => plain.close(resolve));
    check(true, "a non-DevTools HTTP service on the port is a typed no-browser skip");

    const found = await harness.detectBrowser({ GB_CDP_ENDPOINT: endpoint });
    check(found.browser === "Chrome/999.0.0.0" && found.family === "chrome",
      "a DevTools endpoint is detected with its browser id");

    process.env.GB_CDP_ENDPOINT = endpoint;
    const page = await harness.openPage();
    check(await page.evaluate("1 + 1") === "fake-eval", "the raw CDP client evaluates in a page target");
    check(fake.state.commands.indexOf("Page.enable") !== -1 && fake.state.commands.indexOf("Runtime.enable") !== -1,
      "the page enables the Page and Runtime domains");
    check(fake.state.upgrades === 1, "the WebSocket handshake reached the DevTools socket");
    await page.close();

    const outcome = await harness.runContract("offline fake contract", async ({ page: contractPage }) => {
      assert.equal(await contractPage.evaluate("document.title"), "fake-eval");
    });
    check(outcome.status === "passed" && process.exitCode === harness.EXIT_OK,
      "runContract reports PASS with a reachable browser");

    process.env.GB_CDP_ENDPOINT = "http://127.0.0.1:" + dead;
    const skipped = await harness.runContract("missing browser contract", async () => {
      throw new Error("the contract body must not run without a browser");
    });
    check(skipped.status === "skipped" && process.exitCode === harness.EXIT_SKIP,
      "runContract reports SKIP when no browser is running");
    delete process.env.GB_CDP_ENDPOINT;
  } finally {
    await new Promise((resolve) => fake.server.close(resolve));
  }

  check(harness.EXIT_SKIP === 4 && harness.EXIT_OK === 0, "skip and pass have separate exit codes");
  check(harness.isNoBrowser(new harness.LaunchFailure("CDP_ENDPOINT_UNREACHABLE", "x")) === true,
    "an unreachable endpoint is a no-browser skip");
  check(harness.isNoBrowser(new harness.LaunchFailure("CDP_TAB_LIMIT", "x")) === false,
    "a tab-limit failure is a launch failure, not a skip");
  const assertion = new Error("expected true");
  check(harness.classifyFailure(assertion) === "assertion", "ordinary errors stay assertions");
  check(harness.classifyFailure(new harness.LaunchFailure("X", "no browser")) === "launch",
    "LaunchFailure is classified as a launch problem");
  check(/^FAIL expected true/.test(harness.formatFailure(assertion)), "assertion output starts with FAIL");
  check(/^LAUNCH-FAIL X: no browser/.test(harness.formatFailure(new harness.LaunchFailure("X", "no browser"))),
    "launch output starts with LAUNCH-FAIL and the code");

  console.log((failed ? "FAILED " : "OK ") + passed + " passed, " + failed + " failed");
  process.exit(failed ? 1 : 0);
})().catch((error) => {
  console.error(error);
  process.exit(1);
});
