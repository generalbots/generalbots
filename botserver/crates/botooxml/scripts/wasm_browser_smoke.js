#!/usr/bin/env node
"use strict";
// Real headless-browser Worker proof for the built botooxml WASM module
// (R07 #4711). Serves only the built artifact, the existing bridge/worker JS
// and the smoke page on loopback, drives an already-started Chrome over CDP
// (same google-chrome --headless=new pattern as CI app smoke) and reports the
// page assertions. No npm packages and no fake WebAssembly are used.

const { readFileSync, statSync } = require("node:fs");
const { createServer } = require("node:http");
const path = require("node:path");

const SCRIPT_DIR = __dirname;
const REPO_ROOT = path.resolve(SCRIPT_DIR, "../../../..");
const JS_DIR = path.join(REPO_ROOT, "botui", "ui", "suite", "js");
const SUITE_DIR = path.join(REPO_ROOT, "botui", "ui", "suite");
const MIME = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".json": "application/json; charset=utf-8",
  ".svg": "image/svg+xml",
  ".wasm": "application/wasm",
  ".ico": "image/x-icon",
  ".png": "image/png",
  ".woff": "font/woff",
  ".woff2": "font/woff2",
  ".ttf": "font/ttf",
};

function fail(message) {
  throw new Error(message);
}

function resolveWasmPath() {
  const explicit = process.argv[2];
  if (!explicit) fail("usage: wasm_browser_smoke.js <botooxml.wasm> <cdp-url>");
  return path.resolve(explicit);
}

function resolveCdpUrl() {
  const explicit = process.argv[3];
  if (!explicit) fail("usage: wasm_browser_smoke.js <botooxml.wasm> <cdp-url>");
  return explicit.replace(/\/+$/, "");
}

function readAsset(file) {
  try {
    return readFileSync(file);
  } catch (error) {
    fail(`cannot read ${file}: ${error.message}`);
  }
}

function buildRoutes(wasmPath) {
  const wasmBytes = readAsset(wasmPath);
  if (wasmBytes.length < 8 || wasmBytes[0] !== 0x00 || wasmBytes[1] !== 0x61 ||
      wasmBytes[2] !== 0x73 || wasmBytes[3] !== 0x6d) {
    fail(`artifact is not a WebAssembly binary: ${wasmPath}`);
  }
  const pageHtml = [
    "<!doctype html>",
    "<meta charset=\"utf-8\">",
    "<link rel=\"icon\" href=\"data:,\">",
    "<title>botooxml browser smoke</title>",
    "<script src=\"/office-botooxml-wire.js\"></script>",
    "<script src=\"/office-botooxml-bridge-codec.js\"></script>",
    "<script src=\"/office-botooxml-bridge.js\"></script>",
    "<script src=\"/office-botooxml-worker-transport.js\"></script>",
    "<script src=\"/wasm_browser_smoke_page.js\"></script>",
  ].join("\n");
  const routes = new Map([
    ["/smoke.html", { type: "text/html; charset=utf-8", body: Buffer.from(pageHtml) }],
    ["/botooxml.wasm", { type: "application/wasm", body: wasmBytes }],
    ["/wasm_browser_smoke_page.js", {
      type: "text/javascript; charset=utf-8",
      body: readAsset(path.join(SCRIPT_DIR, "wasm_browser_smoke_page.js")),
    }],
    ["/office-botooxml-worker.js", {
      type: "text/javascript; charset=utf-8",
      body: readAsset(path.join(JS_DIR, "office-botooxml-worker.js")),
    }],
  ]);
  for (const name of [
    "office-botooxml-wire.js",
    "office-botooxml-bridge-codec.js",
    "office-botooxml-bridge.js",
    "office-botooxml-worker-transport.js",
  ]) {
    routes.set(`/${name}`, {
      type: "text/javascript; charset=utf-8",
      body: readAsset(path.join(JS_DIR, name)),
    });
  }
  const shellDoc = {
    id: "doc-shell", title: "Shell Document",
    content: "<p>Draft</p>", version: 1,
  };
  const shellFragment = [
    "<div class=\"docs-pages\" data-pages=\"1\">",
    "<article class=\"docs-doc-view\" contenteditable=\"true\" spellcheck=\"true\" ",
    "data-doc-id=\"doc-shell\" data-page-h=\"1123\" ",
    "style=\"width:794px;min-height:1123px;padding:96px;\"><p>Draft</p></article></div>",
  ].join("");
  const json = (value) => ({
    type: "application/json; charset=utf-8",
    body: Buffer.from(JSON.stringify(value)),
  });
  const html = (value) => ({
    type: "text/html; charset=utf-8",
    body: Buffer.from(value),
  });
  const saved = {
    success: true, id: shellDoc.id, version: 2, previous_version: 1,
    title: shellDoc.title, fidelity: "preserved",
  };
  routes.set("/api/auth", json({
    is_authenticated: true, user_id: "r07-shell", bot_name: "default",
  }));
  routes.set("/api/docs/list", json([{ id: shellDoc.id, title: shellDoc.title }]));
  routes.set("/api/docs/load", json(shellDoc));
  routes.set("/api/docs/new", json(shellDoc));
  routes.set("/api/docs/save", json(saved));
  routes.set("/api/docs/autosave", json(saved));
  routes.set("/suite/docs/fragments/view", html(shellFragment));
  routes.set("/suite/docs/fragments/doc-list", html(
    `<button type="button" class="dc-file-row" data-doc-id="${shellDoc.id}">${shellDoc.title}</button>`
  ));
  return routes;
}

function suiteRoute(pathname) {
  let relative;
  try {
    relative = decodeURIComponent(pathname.slice("/suite/".length));
  } catch (_) {
    return null;
  }
  const file = path.resolve(SUITE_DIR, relative);
  if (!file.startsWith(SUITE_DIR + path.sep)) return null;
  try {
    if (!statSync(file).isFile()) return null;
  } catch (_) {
    return null;
  }
  return {
    type: MIME[path.extname(file).toLowerCase()] || "application/octet-stream",
    body: readAsset(file),
  };
}

function startServer(routes) {
  const server = createServer((request, response) => {
    if (request.method !== "GET" && request.method !== "HEAD" &&
        request.method !== "POST") {
      response.writeHead(405, { "content-type": "text/plain; charset=utf-8" });
      response.end("method not allowed");
      return;
    }
    if (request.method === "POST") request.resume();
    const pathname = (request.url || "/").split("?")[0];
    let route = routes.get(pathname);
    if (!route && pathname.startsWith("/suite/")) route = suiteRoute(pathname);
    if (!route) {
      response.writeHead(404, { "content-type": "text/plain; charset=utf-8" });
      response.end("not found");
      return;
    }
    response.writeHead(200, {
      "content-type": route.type,
      "content-length": route.body.length,
      "cache-control": "no-store",
    });
    if (request.method === "HEAD") response.end();
    else response.end(route.body);
  });
  return new Promise((resolve, reject) => {
    server.once("error", reject);
    server.listen(0, "127.0.0.1", () => {
      const address = server.address();
      if (!address || typeof address === "string") {
        reject(new Error("server did not bind a TCP port"));
        return;
      }
      resolve({ server, port: address.port });
    });
  });
}

async function cdpJson(url, method) {
  let response;
  try {
    response = await fetch(url, { method });
  } catch (error) {
    fail(`CDP HTTP ${url} failed: ${error.message}`);
  }
  if (!response.ok) fail(`CDP HTTP ${url} returned ${response.status}`);
  return response.json();
}

function connectCdp(wsUrl, timeoutMs = 90000) {
  return new Promise((resolve, reject) => {
    let socket;
    try {
      socket = new WebSocket(wsUrl);
    } catch (error) {
      reject(new Error(`CDP websocket creation failed: ${error.message}`));
      return;
    }
    let nextId = 1;
    const pending = new Map();
    const eventWaiters = new Map();
    const exceptions = [];
    let opened = false;
    const openTimer = setTimeout(() => {
      if (!opened) {
        try { socket.close(); } catch (_) {}
        reject(new Error("CDP websocket open timed out"));
      }
    }, 15000);

    function send(method, params = {}) {
      if (socket.readyState !== WebSocket.OPEN) {
        return Promise.reject(new Error(`CDP websocket is not open for ${method}`));
      }
      const id = nextId;
      nextId += 1;
      return new Promise((resolveSend, rejectSend) => {
        const timer = setTimeout(() => {
          pending.delete(id);
          rejectSend(new Error(`CDP ${method} timed out`));
        }, timeoutMs);
        pending.set(id, { resolve: resolveSend, reject: rejectSend, timer });
        socket.send(JSON.stringify({ id, method, params }));
      });
    }

    function waitForEvent(method, timeout = 30000) {
      return new Promise((resolveEvent, rejectEvent) => {
        const timer = setTimeout(() => {
          eventWaiters.delete(method);
          rejectEvent(new Error(`CDP event ${method} timed out`));
        }, timeout);
        eventWaiters.set(method, { resolve: resolveEvent, reject: rejectEvent, timer });
      });
    }

    socket.addEventListener("open", () => {
      opened = true;
      clearTimeout(openTimer);
      resolve({ send, waitForEvent, exceptions, close: () => socket.close() });
    });
    socket.addEventListener("error", () => {
      clearTimeout(openTimer);
      if (!opened) reject(new Error("CDP websocket connection failed"));
      for (const entry of pending.values()) {
        clearTimeout(entry.timer);
        entry.reject(new Error("CDP websocket errored"));
      }
      pending.clear();
      for (const waiter of eventWaiters.values()) {
        clearTimeout(waiter.timer);
        waiter.reject(new Error("CDP websocket errored"));
      }
      eventWaiters.clear();
    });
    socket.addEventListener("close", () => {
      clearTimeout(openTimer);
      if (!opened) reject(new Error("CDP websocket closed before open"));
      for (const entry of pending.values()) {
        clearTimeout(entry.timer);
        entry.reject(new Error("CDP websocket closed"));
      }
      pending.clear();
      for (const waiter of eventWaiters.values()) {
        clearTimeout(waiter.timer);
        waiter.reject(new Error("CDP websocket closed"));
      }
      eventWaiters.clear();
    });
    socket.addEventListener("message", (event) => {
      let message;
      try {
        message = JSON.parse(typeof event.data === "string"
          ? event.data : Buffer.from(event.data).toString("utf8"));
      } catch (_) {
        return;
      }
      if (message.id !== undefined) {
        const entry = pending.get(message.id);
        if (!entry) return;
        pending.delete(message.id);
        clearTimeout(entry.timer);
        if (message.error) {
          entry.reject(new Error(message.error.message || "CDP command failed"));
        } else {
          entry.resolve(message.result || {});
        }
        return;
      }
      if (message.method === "Runtime.exceptionThrown") {
        exceptions.push(message.params && message.params.exceptionDetails);
      }
      const waiter = eventWaiters.get(message.method);
      if (waiter) {
        eventWaiters.delete(message.method);
        clearTimeout(waiter.timer);
        waiter.resolve(message.params || {});
      }
    });
  });
}

async function openPage(cdpUrl, url, preload) {
  const target = await cdpJson(`${cdpUrl}/json/new?about:blank`, "PUT");
  if (!target.webSocketDebuggerUrl || !target.id) {
    fail("CDP did not return a tab websocket URL/id");
  }
  const cdp = await connectCdp(target.webSocketDebuggerUrl);
  try {
    await cdp.send("Runtime.enable");
    await cdp.send("Page.enable");
    if (preload) {
      await cdp.send("Page.addScriptToEvaluateOnNewDocument", { source: preload });
    }
    const loaded = cdp.waitForEvent("Page.loadEventFired", 60000);
    await cdp.send("Page.navigate", { url });
    await loaded;
    return { targetId: target.id, cdp };
  } catch (error) {
    cdp.close();
    try { await fetch(`${cdpUrl}/json/close/${encodeURIComponent(target.id)}`); } catch (_) {}
    throw error;
  }
}

async function closePage(cdpUrl, page) {
  if (!page) return;
  page.cdp.close();
  try {
    await fetch(`${cdpUrl}/json/close/${encodeURIComponent(page.targetId)}`);
  } catch (_) {}
}

async function takeProof(page, expression, label) {
  const evaluated = await page.cdp.send("Runtime.evaluate", {
    expression, awaitPromise: true, returnByValue: true,
  });
  if (evaluated.exceptionDetails) {
    const detail = evaluated.exceptionDetails.exception &&
      evaluated.exceptionDetails.exception.description
      ? evaluated.exceptionDetails.exception.description : evaluated.exceptionDetails.text;
    fail(`${label} evaluation failed: ${detail}`);
  }
  const result = evaluated.result && evaluated.result.value;
  if (!result || result.status !== "pass" || !Array.isArray(result.checks)) {
    const message = result && result.error ? result.error : JSON.stringify(result);
    fail(`${label} failed: ${message}`);
  }
  if (page.cdp.exceptions.length > 0) {
    fail(`${label} reported ${page.cdp.exceptions.length} uncaught exception(s)`);
  }
  console.log(`${label}: OK (${result.checks.length} checks)`);
  for (const message of result.checks) console.log(`  [PASS] ${message}`);
  return result;
}

async function main() {
  const wasmPath = resolveWasmPath();
  const cdpUrl = resolveCdpUrl();
  const routes = buildRoutes(wasmPath);
  const { server, port } = await startServer(routes);
  const shellScript = readAsset(path.join(SCRIPT_DIR, "wasm_app_shell_smoke_page.js"))
    .toString("utf8");
  let page = null;
  try {
    page = await openPage(cdpUrl, `http://127.0.0.1:${port}/smoke.html`);
    await takeProof(page,
      "window.__R07_BROWSER_SMOKE__ || Promise.reject(new Error(\"browser smoke page did not start\"))",
      "wasm-browser-smoke");
    await closePage(cdpUrl, page);
    page = null;
    const shellUrl = `http://127.0.0.1:${port}/suite/docs/docs.html?id=doc-shell`;
    const readyPreload = [
      'window.GB_BOTOOXML_WASM_URL = "/botooxml.wasm";',
      'window.__R07_APP_SHELL_MODE__ = "ready";',
      shellScript,
    ].join("\n");
    page = await openPage(cdpUrl, shellUrl, readyPreload);
    await takeProof(page,
      "window.__R07_APP_SHELL_SMOKE__ || Promise.reject(new Error(\"Docs app-shell smoke did not start\"))",
      "wasm-app-shell-smoke");
    await closePage(cdpUrl, page);
    page = null;
    const failedPreload = [
      'window.GB_BOTOOXML_WASM_URL = "/missing-botooxml.wasm";',
      'window.__R07_APP_SHELL_MODE__ = "failed";',
      shellScript,
    ].join("\n");
    page = await openPage(cdpUrl, shellUrl, failedPreload);
    await takeProof(page,
      "window.__R07_APP_SHELL_SMOKE__ || Promise.reject(new Error(\"failed-WASM Docs app-shell smoke did not start\"))",
      "wasm-app-shell-failed-wasm-smoke");
  } finally {
    await closePage(cdpUrl, page);
    await new Promise((resolve) => server.close(() => resolve()));
  }
}

main().catch((error) => {
  console.error(`wasm-browser-smoke: FAIL: ${error instanceof Error ? error.message : String(error)}`);
  process.exitCode = 1;
});
