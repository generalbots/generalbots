"use strict";

/*
 * Minimal Chrome/Firefox DevTools (CDP) client built on Node built-ins only:
 * `node:http` for the JSON discovery endpoints and the raw WebSocket client in
 * cdp_ws.cjs for the protocol itself.
 *
 * No Playwright/Puppeteer/Selenium and no npm dependency. Every failure carries
 * a `.code` so the harness can tell "no browser running" (skip) apart from a
 * genuine assertion failure.
 */

const http = require("node:http");
const { CdpSocket, failure } = require("./cdp_ws.cjs");

function httpJson(url, options) {
  const settings = options || {};
  const target = new URL(url);
  const timeout = settings.timeout || 2000;
  return new Promise((resolve, reject) => {
    const request = http.request({
      host: target.hostname,
      port: target.port || 80,
      path: target.pathname + target.search,
      method: settings.method || "GET",
      timeout,
      headers: { accept: "application/json" },
    }, (response) => {
      const chunks = [];
      response.on("data", (chunk) => chunks.push(chunk));
      response.on("end", () => {
        const text = Buffer.concat(chunks).toString("utf8");
        if (response.statusCode !== 200) {
          reject(failure(`HTTP_${response.statusCode}`, `${settings.method || "GET"} ${target.pathname} returned ${response.statusCode}`));
          return;
        }
        try {
          resolve(JSON.parse(text));
        } catch (error) {
          reject(failure("NOT_JSON", `${target.pathname} did not answer with JSON`, error));
        }
      });
    });
    request.on("timeout", () => {
      request.destroy(failure("TIMEOUT", `${target.pathname} timed out after ${timeout} ms`));
    });
    request.on("error", reject);
    request.end();
  });
}

class CdpConnection {
  constructor(socket) {
    this.socket = socket;
    this.nextId = 1;
    this.pending = new Map();
    this.listeners = new Map();
    socket.onMessage((text) => this.dispatch(text));
    socket.onClose(() => this.failAll());
  }

  static async connect(url, timeoutMs) {
    return new CdpConnection(await CdpSocket.connect(url, timeoutMs));
  }

  dispatch(text) {
    let message;
    try {
      message = JSON.parse(text);
    } catch (error) {
      return;
    }
    if (message.id && this.pending.has(message.id)) {
      const pending = this.pending.get(message.id);
      this.pending.delete(message.id);
      clearTimeout(pending.timer);
      if (message.error) {
        pending.reject(failure("CDP_ERROR", `${pending.method}: ${message.error.message || "protocol error"}`, message.error));
      } else {
        pending.resolve(message.result || {});
      }
      return;
    }
    if (message.method) {
      (this.listeners.get(message.method) || []).forEach((handler) => handler(message.params || {}));
    }
  }

  failAll() {
    this.pending.forEach((pending) => {
      clearTimeout(pending.timer);
      pending.reject(failure("CDP_CLOSED", `${pending.method}: the browser connection closed`));
    });
    this.pending.clear();
  }

  send(method, params, timeoutMs) {
    if (this.socket.closed) return Promise.reject(failure("CDP_CLOSED", `${method}: the browser connection is closed`));
    const id = this.nextId;
    this.nextId += 1;
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        this.pending.delete(id);
        reject(failure("CDP_TIMEOUT", `${method} timed out after ${timeoutMs || 15000} ms`));
      }, timeoutMs || 15000);
      this.pending.set(id, { method, resolve, reject, timer });
      this.socket.sendText(JSON.stringify({ id, method, params: params || {} }));
    });
  }

  on(method, handler) {
    const list = this.listeners.get(method) || [];
    list.push(handler);
    this.listeners.set(method, list);
    return () => {
      const remaining = (this.listeners.get(method) || []).filter((entry) => entry !== handler);
      this.listeners.set(method, remaining);
    };
  }

  once(method, timeoutMs) {
    return new Promise((resolve, reject) => {
      const off = this.on(method, (params) => {
        clearTimeout(timer);
        off();
        resolve(params);
      });
      const timer = setTimeout(() => {
        off();
        reject(failure("CDP_TIMEOUT", `${method} did not fire within ${timeoutMs || 15000} ms`));
      }, timeoutMs || 15000);
    });
  }

  close() {
    this.socket.close();
  }
}

function endpointUrl(endpoint, path) {
  return String(endpoint).replace(/\/+$/, "") + path;
}

async function detectBrowser(env) {
  const source = env || process.env;
  const endpoint = String(source.GB_CDP_ENDPOINT || "http://127.0.0.1:9222").replace(/\/+$/, "");
  let version;
  try {
    version = await httpJson(endpointUrl(endpoint, "/json/version"), { timeout: 2000 });
  } catch (error) {
    throw failure("CDP_ENDPOINT_UNREACHABLE", `no Chrome/Firefox DevTools endpoint at ${endpoint} (${error.code || error.message})`, error);
  }
  const browser = typeof version.Browser === "string" ? version.Browser : "";
  const socket = typeof version.webSocketDebuggerUrl === "string" ? version.webSocketDebuggerUrl : "";
  if (!socket.startsWith("ws://") || !/chrome|firefox|edg\//i.test(browser)) {
    throw failure("CDP_NOT_BROWSER", `${endpoint} answered but is not a Chrome/Firefox DevTools endpoint`);
  }
  return {
    endpoint,
    browser,
    version,
    webSocketDebuggerUrl: socket,
    family: /firefox/i.test(browser) ? "firefox" : "chrome",
  };
}

async function listTargets(endpoint) {
  const targets = await httpJson(endpointUrl(endpoint, "/json/list"), { timeout: 2000 });
  if (!Array.isArray(targets)) throw failure("CDP_TARGETS", `${endpoint}/json/list did not return an array`);
  return targets;
}

async function createTarget(endpoint, url) {
  const path = `/json/new?${encodeURIComponent(url)}`;
  try {
    const target = await httpJson(endpointUrl(endpoint, path), { method: "PUT", timeout: 3000 });
    if (target && target.webSocketDebuggerUrl) return target;
  } catch (error) {
    if (!/^HTTP_40[45]$/.test(error.code || "")) throw error;
  }
  return httpJson(endpointUrl(endpoint, path), { timeout: 3000 });
}

async function closeTarget(endpoint, id) {
  if (!id) return;
  try {
    await httpJson(endpointUrl(endpoint, `/json/close/${encodeURIComponent(id)}`), { timeout: 2000 });
  } catch (error) {
    return;
  }
}

module.exports = {
  CdpConnection,
  closeTarget,
  createTarget,
  detectBrowser,
  failure,
  httpJson,
  listTargets,
};
