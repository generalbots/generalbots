"use strict";

// Offline browser contract. Run with node tests/meet_invites.cjs.
// Drives Chrome/Firefox over its DevTools (CDP) endpoint; no Playwright.
// With no browser on the endpoint the contract reports SKIP (exit 4).
const assert = require("node:assert/strict");
const http = require("node:http");
const path = require("node:path");
const contract = require("./lib/browser_contract.cjs");

const root = path.join(__dirname, "../ui/suite/meet");
const room = "00000000-0000-4000-8000-000000000001";
const api = "/api/meet/conversations";
const acceptPath = api + "/invites/accept";
const invitesBase = api + "/" + room + "/invites";
const pageHtml = '<div id="meetTplSlot1"></div>';

function serve() {
  return new Promise((resolve, reject) => {
    const server = http.createServer((request, response) => {
      response.writeHead(200, { "content-type": "text/html; charset=utf-8" });
      response.end(pageHtml);
    });
    server.on("error", reject);
    server.listen(0, "127.0.0.1", () => resolve(server));
  });
}

// Runs inside the page: replaces fetch and the clipboard with deterministic
// stubs and records every request so the Node assertions can inspect them.
function installMock(args) {
  const mock = (window.__meetMock = {
    allow: false,
    room: args.room,
    invite: null,
    requests: [],
    accepted: null,
    created: null,
    clipboard: "",
  });
  const reply = (body, status) => new Response(JSON.stringify(body), {
    status: status || 200,
    headers: { "content-type": "application/json" },
  });
  window.fetch = async (url, options) => {
    const settings = options || {};
    const target = new URL(String(url), location.href);
    const method = settings.method || "GET";
    const body = settings.body ? JSON.parse(settings.body) : null;
    mock.requests.push([target.pathname, method]);
    if (target.pathname === args.acceptPath) {
      mock.accepted = body;
      return reply({ conversation_id: mock.room });
    }
    if (method === "GET") {
      if (!target.pathname.startsWith(args.invitesBase)) return reply({ error_code: "not_found" }, 404);
      return reply(mock.invite ? [mock.invite] : []);
    }
    if (method === "DELETE") {
      if (!target.pathname.endsWith("/fixture")) return reply({ error_code: "not_found" }, 404);
      mock.invite = null;
      return reply({ ok: true });
    }
    if (!target.pathname.endsWith("/invites")) return reply({ error_code: "not_found" }, 404);
    mock.created = body;
    if (!mock.allow) return reply({ error_code: "not_allowed" }, 403);
    mock.invite = {
      id: "fixture", conversation_id: mock.room, token: "sample",
      uses: 0, max_uses: 1, role: "member",
    };
    return reply(mock.invite);
  };
  Object.defineProperty(navigator, "clipboard", {
    configurable: true,
    value: {
      writeText: async (text) => { mock.clipboard = String(text); },
      readText: async () => mock.clipboard,
    },
  });
}

async function load(page, href) {
  await page.goto(href);
  await page.evaluate(installMock, { room, api, acceptPath, invitesBase });
  await page.addStyleTag({ path: path.join(root, "meet-partials/02_control-btn-lg.css") });
  for (const file of ["meet-templates.js", "modules/50_panels.js", "modules/70_state.js", "modules/70_invites.js"]) {
    await page.addScriptTag({ path: path.join(root, file) });
  }
}

contract.runContract("Meet link, denied send, create, copy, revoke and recipient join with mocked endpoints", async ({ page }) => {
  page.setDefaultTimeout(4000);
  const server = await serve();
  const origin = "http://127.0.0.1:" + server.address().port;
  try {
    await load(page, origin + "/suite/");
    await page.evaluate((id) => {
      document.getElementById("room-id-input").value = id;
      window.prepareInviteModal();
      window.showModal("invite-modal");
    }, room);
    assert.ok((await page.inputValue("#meeting-link")).endsWith("#meetRoom=" + room));

    await page.click("#invite-modal button[type=submit]");
    await page.waitForSelector("#meet-invite-error:not(:empty)");
    assert.ok(await page.isVisible("#invite-modal"));
    assert.deepEqual(await page.evaluate(() => window.__meetMock.created),
      { invite_type: "link", role: "member", expires_in_seconds: 3600, max_uses: 1 });

    await page.evaluate(() => { window.__meetMock.allow = true; });
    await page.click("#invite-modal button[type=submit]");
    await page.waitForSelector("#invite-modal", { state: "hidden" });
    await page.click("#meet-invite-created button");
    const link = await page.evaluate(() => navigator.clipboard.readText());
    assert.equal(link, origin + "/suite/?app=meet#meetInvite=sample");

    await page.evaluate(() => { window.prepareInviteModal(); window.showModal("invite-modal"); });
    await page.click("#meet-invite-list button");
    await page.waitForSelector("#meet-invite-list button", { state: "detached" });
    assert.equal(await page.evaluate(() => window.__meetMock.invite), null);

    await load(page, link);
    await page.fill("#user-name", "Tester");
    await page.evaluate(() => {
      document.querySelector("#meeting-code").form.addEventListener("submit", (event) => {
        event.preventDefault();
        document.body.dataset.join = document.querySelector("#meeting-code").value;
      });
    });
    await page.click("#join-modal button[type=submit]");
    await page.waitForFunction((id) => document.body.dataset.join === id, room, { timeout: 6000 });
    assert.deepEqual(await page.evaluate(() => window.__meetMock.accepted), { token: "sample" });
    assert.deepEqual(page.errors, []);
    const requests = await page.evaluate(() => window.__meetMock.requests);
    assert.ok(requests.every(([url]) => !url.includes("sample")));
  } finally {
    await new Promise((resolve) => server.close(resolve));
  }
}).catch((error) => { console.error(error); process.exitCode = 1; });
