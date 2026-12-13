"use strict";
// Offline browser contract. Run with node tests/meet_invites.cjs.
const { chromium } = require("playwright");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const root = path.join(__dirname, "../ui/suite/meet");
const room = "00000000-0000-4000-8000-000000000001";
const api = "/api/meet/conversations";
const errors = [];
const requests = [];
let allow = false;
let invite;

(async () => {
    const browser = await chromium.launch({
        executablePath: process.env.CHROMIUM_PATH || undefined,
        args: ["--no-sandbox"]
    });
    try {
        const page = await browser.newPage({ viewport: { width: 390, height: 844 },
            permissions: ["clipboard-read", "clipboard-write"] });
        page.setDefaultTimeout(4000);
        page.on("pageerror", err => errors.push(err.message));
        await page.route("**/*", async route => {
            const req = route.request();
            const url = new URL(req.url());
            if (req.isNavigationRequest()) {
                return route.fulfill({ contentType: "text/html", body: '<div id="meetTplSlot1"></div>' });
            }
            if (!url.pathname.startsWith(api)) return route.abort();
            requests.push([url.pathname, req.method()]);
            if (url.pathname === api + "/invites/accept") {
                assert.equal(req.postDataJSON().token, "sample");
                return route.fulfill({ json: { conversation_id: room } });
            }
            assert.ok(url.pathname.startsWith(api + "/" + room + "/invites"));
            if (req.method() === "GET") return route.fulfill({ json: invite ? [invite] : [] });
            if (req.method() === "DELETE") {
                assert.ok(url.pathname.endsWith("/fixture"));
                invite = null;
                return route.fulfill({ json: { ok: true } });
            }
            assert.deepEqual(req.postDataJSON(), { invite_type: "link", role: "member", expires_in_seconds: 3600, max_uses: 1 });
            if (!allow) return route.fulfill({ status: 403, json: { error_code: "not_allowed" } });
            invite = { id: "fixture", conversation_id: room, token: "sample", uses: 0, max_uses: 1, role: "member" };
            return route.fulfill({ json: invite });
        });
        async function load(href) {
            await page.goto(href);
            await page.addStyleTag({ path: path.join(root, "meet-partials/02_control-btn-lg.css") });
            for (const file of ["meet-templates.js", "modules/50_panels.js", "modules/70_state.js", "modules/70_invites.js"]) {
                await page.addScriptTag({ path: path.join(root, file) });
            }
        }
        await load("https://test.invalid/suite/");
        await page.evaluate(id => {
            document.getElementById("room-id-input").value = id;
            window.prepareInviteModal();
            window.showModal("invite-modal");
        }, room);
        assert.ok((await page.inputValue("#meeting-link")).endsWith("#meetRoom=" + room));
        await page.click("#invite-modal button[type=submit]");
        await page.waitForSelector("#meet-invite-error:not(:empty)");
        assert.ok(await page.isVisible("#invite-modal"));
        allow = true;
        await page.click("#invite-modal button[type=submit]");
        await page.waitForSelector("#invite-modal", { state: "hidden" });
        await page.click("#meet-invite-created button");
        const link = await page.evaluate(() => navigator.clipboard.readText());
        assert.equal(link, "https://test.invalid/suite/?app=meet#meetInvite=sample");
        await page.evaluate(() => { window.prepareInviteModal(); window.showModal("invite-modal"); });
        await page.click("#meet-invite-list button");
        await page.waitForSelector("#meet-invite-list button", { state: "detached" });
        assert.equal(invite, null);
        await load(link);
        await page.fill("#user-name", "Tester");
        await page.evaluate(() => {
            document.querySelector("#meeting-code").form.addEventListener("submit", event => {
                event.preventDefault();
                document.body.dataset.join = document.querySelector("#meeting-code").value;
            });
        });
        await page.click("#join-modal button[type=submit]");
        await page.waitForFunction(id => document.body.dataset.join === id, room);
        assert.deepEqual(errors, []);
        assert.ok(requests.every(([url]) => !url.includes("sample")));
        console.log("PASS Meet link, denied send, create, copy, revoke and recipient join with mocked endpoints");
    } finally {
        await browser.close();
    }
})().catch(error => { console.error(error); process.exitCode = 1; });
