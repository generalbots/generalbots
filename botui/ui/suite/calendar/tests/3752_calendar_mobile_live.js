#!/usr/bin/env node
"use strict";

/*
 * #3752 — live 390/360 check for the Calendar mobile contract.
 *
 * This is the browser companion to 3752_calendar_mobile_test.js. It serves the
 * shipped suite statically, launches a local Chromium/Chrome/Brave, emulates a
 * phone, and measures the real header actions, the off-canvas drawer and the
 * month grid. It does not need botserver or an authenticated session: the
 * layout is the target, and the calendar fetches simply render their offline
 * state.
 *
 * Usage:
 *   node botui/ui/suite/calendar/tests/3752_calendar_mobile_live.js
 *   CHROME_BIN=/usr/bin/brave-browser node .../3752_calendar_mobile_live.js
 *   CDP_URL=http://127.0.0.1:9222 node .../3752_calendar_mobile_live.js
 *
 * Exit codes: 0 pass, 1 geometry failure, 2 no local browser.
 */

const fs = require("node:fs");
const http = require("node:http");
const net = require("node:net");
const os = require("node:os");
const path = require("node:path");
const { spawn, execFileSync } = require("node:child_process");

const ROOT = path.resolve(__dirname, "../../../../..");
const UI_ROOT = path.join(ROOT, "botui", "ui");
const SHOT_DIR = "/tmp/opencode";
const MIME = {
  ".html": "text/html; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".svg": "image/svg+xml",
  ".png": "image/png",
  ".woff2": "font/woff2",
};
const checks = [];

function check(condition, label, detail) {
  checks.push({ label, pass: !!condition, detail: detail === undefined ? "" : String(detail) });
  console.log((condition ? "PASS " : "FAIL ") + label + (detail === undefined ? "" : " :: " + JSON.stringify(detail)));
}

function freePort() {
  return new Promise((resolve, reject) => {
    const server = net.createServer();
    server.on("error", reject);
    server.listen(0, "127.0.0.1", () => {
      const port = server.address().port;
      server.close(() => resolve(port));
    });
  });
}

function startStatic() {
  return new Promise((resolve) => {
    const server = http.createServer((req, res) => {
      const raw = decodeURIComponent(String(req.url).split("?")[0]);
      const rel = raw === "/" ? "/suite/calendar/calendar.html" : raw;
      const file = path.resolve(UI_ROOT, "." + rel);
      if (!file.startsWith(UI_ROOT + path.sep)) {
        res.writeHead(403);
        res.end("forbidden");
        return;
      }
      fs.readFile(file, (error, data) => {
        if (error) {
          res.writeHead(404);
          res.end("not found");
          return;
        }
        const type = MIME[path.extname(file)] || "application/octet-stream";
        let body = data;
        // The standalone route is a fragment in production; the desktop shell
        // supplies the viewport meta. Wrap it here so a direct static check
        // measures the same 390px layout instead of the 980px default.
        if (path.extname(file) === ".html") {
          body = Buffer.from("<!doctype html><html><head><meta charset=\"utf-8\">" +
            "<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">" +
            "<style>html,body{height:100%;margin:0}#calendar-app{height:100%}</style>" +
            "</head><body>" + String(data) + "</body></html>");
        }
        res.writeHead(200, { "Content-Type": type });
        res.end(body);
      });
    });
    server.listen(0, "127.0.0.1", () => resolve({ server, port: server.address().port }));
  });
}

function findBrowser() {
  if (process.env.CHROME_BIN) return process.env.CHROME_BIN;
  for (const name of ["brave-browser", "google-chrome", "google-chrome-stable", "chromium", "chromium-browser"]) {
    try {
      return execFileSync("sh", ["-c", "command -v " + name], { encoding: "utf8" }).trim();
    } catch (_error) {
      // try the next local browser
    }
  }
  return "";
}

async function waitForJson(url, timeoutMs) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    try {
      const response = await fetch(url);
      if (response.ok) return await response.json();
    } catch (_error) {
      // browser not listening yet
    }
    await new Promise((resolve) => setTimeout(resolve, 150));
  }
  throw new Error("timed out waiting for " + url);
}

function connectCdp(wsUrl) {
  return new Promise((resolve, reject) => {
    const socket = new WebSocket(wsUrl);
    const pending = new Map();
    let nextId = 1;
    socket.onopen = () => resolve({
      send(method, params) {
        return new Promise((res, rej) => {
          const id = nextId++;
          pending.set(id, { res, rej });
          socket.send(JSON.stringify({ id, method, params: params || {} }));
        });
      },
      close() { socket.close(); },
    });
    socket.onerror = (event) => reject(new Error("CDP socket error: " + (event && event.message)));
    socket.onmessage = (event) => {
      const message = JSON.parse(String(event.data));
      if (!message.id || !pending.has(message.id)) return;
      const entry = pending.get(message.id);
      pending.delete(message.id);
      if (message.error) entry.rej(new Error(message.error.message || "CDP error"));
      else entry.res(message.result);
    };
  });
}

async function evaluate(cdp, expression) {
  const result = await cdp.send("Runtime.evaluate", {
    expression,
    returnByValue: true,
    awaitPromise: true,
  });
  if (result.exceptionDetails) {
    throw new Error(result.exceptionDetails.text || "evaluation failed");
  }
  return result.result ? result.result.value : undefined;
}

const GEOMETRY = `(() => {
  const rect = (selector) => {
    const element = document.querySelector(selector);
    if (!element) return null;
    const box = element.getBoundingClientRect();
    return {
      left: box.left, right: box.right, top: box.top, bottom: box.bottom,
      width: box.width, height: box.height,
      visible: box.width > 0 && box.height > 0 && getComputedStyle(element).visibility !== "hidden"
    };
  };
  const sidebar = document.getElementById("calendar-sidebar");
  const headerToggle = document.getElementById("calendar-menu-toggle");
  const monthView = document.getElementById("month-view");
  const monthGrid = document.getElementById("month-grid");
  const grid = document.getElementById("calendar-grid");
  return {
    viewport: { width: innerWidth, height: innerHeight },
    toggle: rect("#calendar-menu-toggle"),
    newEvent: rect("#new-event-btn"),
    findSlot: rect("#calendar-find-slot"),
    sidebar: rect("#calendar-sidebar"),
    toggleOutsideSidebar: !!sidebar && !!headerToggle && !sidebar.contains(headerToggle),
    sidebarInert: !!(sidebar && sidebar.inert),
    toggleExpanded: headerToggle ? headerToggle.getAttribute("aria-expanded") : null,
    monthView: monthView ? { scrollHeight: monthView.scrollHeight, clientHeight: monthView.clientHeight } : null,
    monthGrid: monthGrid ? { scrollHeight: monthGrid.scrollHeight, clientHeight: monthGrid.clientHeight } : null,
    grid: grid ? { scrollHeight: grid.scrollHeight, clientHeight: grid.clientHeight } : null,
    modalOpen: !document.getElementById("event-modal").classList.contains("hidden"),
    freeSlotOpen: !document.getElementById("calendar-free-slot-modal").classList.contains("hidden")
  };
})()`;

async function measure(cdp) {
  await evaluate(cdp, `document.querySelector('[data-view="month"]').click(); true`);
  await new Promise((resolve) => setTimeout(resolve, 150));
  return evaluate(cdp, GEOMETRY);
}

async function checkDesktop(cdp) {
  await cdp.send("Emulation.setDeviceMetricsOverride", {
    width: 1200, height: 800, deviceScaleFactor: 1, mobile: false,
  });
  await cdp.send("Page.navigate", { url: "http://127.0.0.1:" + globalThis.__calendarPort + "/suite/calendar/calendar.html" });
  await pageReady(cdp);
  await evaluate(cdp, `document.querySelector('[data-view="month"]').click(); true`);
  await new Promise((resolve) => setTimeout(resolve, 150));
  const geometry = await evaluate(cdp, `(() => {
    const app = document.getElementById("calendar-app");
    const sidebar = document.getElementById("calendar-sidebar");
    const slot = document.getElementById("calendar-mobile-action-slot");
    const newEvent = document.getElementById("new-event-btn");
    const box = sidebar.getBoundingClientRect();
    return {
      compact: app.classList.contains("calendar-compact"),
      sidebarVisible: box.left >= 0 && box.width > 100,
      actionsInSidebar: sidebar.contains(newEvent),
      actionsInHeaderSlot: slot.contains(newEvent),
      toggle: !!document.getElementById("calendar-menu-toggle")
    };
  })()`);
  check(!geometry.compact, "desktop: the compact contract is not applied");
  check(geometry.sidebarVisible, "desktop: the sidebar stays in the layout", geometry);
  check(geometry.actionsInSidebar && !geometry.actionsInHeaderSlot,
    "desktop: New Event stays in the sidebar", geometry);
  check(geometry.toggle, "desktop: the header still offers the collapse toggle");
}

async function pageReady(cdp) {
  const deadline = Date.now() + 10000;
  while (Date.now() < deadline) {
    const ready = await evaluate(cdp, "document.readyState === 'complete' && !!window.CalendarSidebar");
    if (ready) return;
    await new Promise((resolve) => setTimeout(resolve, 150));
  }
  throw new Error("calendar page did not finish booting");
}

async function checkPhone(cdp, width, height) {
  await cdp.send("Emulation.setDeviceMetricsOverride", {
    width, height, deviceScaleFactor: 1, mobile: true,
  });
  await cdp.send("Page.navigate", { url: "http://127.0.0.1:" + globalThis.__calendarPort + "/suite/calendar/calendar.html" });
  await pageReady(cdp);
  const geometry = await measure(cdp);

  check(geometry.toggleOutsideSidebar, width + "px: the toggle is outside the translated sidebar");
  check(geometry.toggle && geometry.toggle.visible &&
    geometry.toggle.left >= 0 && geometry.toggle.right <= width,
    width + "px: the sidebar toggle is in the viewport", geometry.toggle);
  for (const [name, action] of [["New Event", geometry.newEvent], ["Find a time", geometry.findSlot]]) {
    check(action && action.visible && action.left >= 0 && action.right <= width && action.bottom <= height,
      width + "px: " + name + " is fully in the viewport", action);
  }
  check(geometry.sidebar && geometry.sidebar.right <= 0.5,
    width + "px: the closed sidebar is off-canvas", geometry.sidebar);
  check(geometry.sidebarInert && geometry.toggleExpanded === "false",
    width + "px: closed drawer is inert and collapsed", { inert: geometry.sidebarInert, expanded: geometry.toggleExpanded });
  check(geometry.monthGrid && geometry.monthGrid.scrollHeight <= geometry.monthGrid.clientHeight + 1,
    width + "px: the month grid does not scroll internally",
    { grid: geometry.monthGrid });
  check(geometry.monthView && geometry.monthView.scrollHeight <= geometry.monthView.clientHeight + 1,
    width + "px: the month view fits its frame", { view: geometry.monthView });
  check(geometry.grid && geometry.grid.scrollHeight <= geometry.grid.clientHeight + 1,
    width + "px: the calendar container hides no row", { container: geometry.grid });

  await evaluate(cdp, `document.getElementById("new-event-btn").click(); true`);
  await new Promise((resolve) => setTimeout(resolve, 100));
  check(await evaluate(cdp, `!document.getElementById("event-modal").classList.contains("hidden")`),
    width + "px: New Event opens the real event modal");
  await evaluate(cdp, `document.querySelector("#event-modal .close-modal").click(); true`);

  await evaluate(cdp, `document.getElementById("calendar-find-slot").click(); true`);
  await new Promise((resolve) => setTimeout(resolve, 100));
  check(await evaluate(cdp, `!document.getElementById("calendar-free-slot-modal").classList.contains("hidden")`),
    width + "px: Find a time opens the shared free-slot modal");
  await evaluate(cdp, `document.querySelector("#calendar-free-slot-modal [data-free-slot-close]").click(); true`);

  await evaluate(cdp, `document.getElementById("calendar-menu-toggle").focus(); document.getElementById("calendar-menu-toggle").click(); true`);
  await new Promise((resolve) => setTimeout(resolve, 100));
  const opened = await evaluate(cdp, `(() => {
    const sidebar = document.getElementById("calendar-sidebar");
    const toggle = document.getElementById("calendar-menu-toggle");
    return {
      open: sidebar.classList.contains("open"),
      inert: sidebar.inert,
      expanded: toggle.getAttribute("aria-expanded"),
      focusInside: sidebar.contains(document.activeElement)
    };
  })()`);
  check(opened.open && opened.inert === false && opened.expanded === "true",
    width + "px: the header toggle opens the drawer", opened);
  check(opened.focusInside, width + "px: opening moves focus into the drawer", opened);
  await evaluate(cdp, `document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true })); true`);
  check(await evaluate(cdp, `!document.getElementById("calendar-sidebar").classList.contains("open")`),
    width + "px: Escape closes the drawer");

  try {
    fs.mkdirSync(SHOT_DIR, { recursive: true });
    const shot = await cdp.send("Page.captureScreenshot", { format: "png" });
    fs.writeFileSync(path.join(SHOT_DIR, "uat3752_live" + width + ".png"), Buffer.from(shot.data, "base64"));
  } catch (_error) {
    // screenshot is evidence, not the assertion
  }
}

(async function main() {
  const existing = process.env.CDP_URL;
  let browser;
  let server;
  let cdp;
  try {
    const staticServer = await startStatic();
    server = staticServer.server;
    globalThis.__calendarPort = staticServer.port;

    let version;
    if (existing) {
      version = await waitForJson(existing.replace(/\/$/, "") + "/json/version", 5000);
    } else {
      const binary = findBrowser();
      if (!binary) {
        console.log("SKIP calendar-mobile-live: no Chromium/Chrome/Brave found");
        process.exitCode = 2;
        return;
      }
      const port = await freePort();
      const profile = fs.mkdtempSync(path.join(os.tmpdir(), "gb-cal-3752-"));
      browser = spawn(binary, [
        "--headless=new",
        "--no-sandbox",
        "--disable-gpu",
        "--disable-dev-shm-usage",
        "--no-first-run",
        "--remote-debugging-port=" + port,
        "--remote-allow-origins=*",
        "--user-data-dir=" + profile,
        "about:blank",
      ], { stdio: "ignore" });
      version = await waitForJson("http://127.0.0.1:" + port + "/json/version", 10000);
      browser.__profile = profile;
    }

    const base = existing ? existing.replace(/\/$/, "") : "http://127.0.0.1:" + new URL(version.webSocketDebuggerUrl).port;
    const target = await fetch(base + "/json/new?about:blank", { method: "PUT" }).then((r) => r.json());
    cdp = await connectCdp(target.webSocketDebuggerUrl);
    await cdp.send("Page.enable");
    await cdp.send("Runtime.enable");

    await checkPhone(cdp, 390, 844);
    await checkPhone(cdp, 360, 800);
    await checkDesktop(cdp);

    const failed = checks.filter((item) => !item.pass);
    console.log("calendar-mobile-live: " + (checks.length - failed.length) + "/" + checks.length + " passed");
    if (failed.length) {
      process.exitCode = 1;
      failed.forEach((item) => console.error("FAILED " + item.label + " " + item.detail));
    }
  } finally {
    if (cdp) cdp.close();
    if (server) server.close();
    if (browser) {
      browser.kill("SIGTERM");
      if (browser.__profile) fs.rmSync(browser.__profile, { recursive: true, force: true });
    }
  }
})().catch((error) => {
  console.error("FAIL calendar-mobile-live", error && error.stack ? error.stack : error);
  process.exitCode = 1;
});
