#!/usr/bin/env node
"use strict";

/*
 * #3363 — offline harness for the Campaign Studio controller.
 *
 * Loads the real `js/campaigns` modules (state → monitor → actions) into a vm
 * sandbox, then installs `campaigns/campaigns-recovery.js` on top, so a test
 * observes the shipped behaviour without a server or a browser.
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const mini = require("./mini_dom.js");
const { appRoot, element, escapeHtml, t } = require("./offline_utils.js");

const SUITE = path.resolve(__dirname, "..", "..", "ui", "suite");
const src = (relative) => fs.readFileSync(path.join(SUITE, relative), "utf8");

function campaignFixture() {
    return [{
        id: "c1", name: "Spring launch", campaign_type: "email", status: "draft",
        created_at: "2026-12-01T10:00:00Z", metrics: { sent: 3, approval: { state: "none" } },
    }];
}

function bootCampaigns(options) {
    const document = mini.createDocument();
    const root = appRoot(document, "campaigns");
    const body = document.createElement("tbody");
    body.setAttribute("id", "studio-monitor-body");
    body.innerHTML = '<tr><td colspan="11">Loading campaigns…</td></tr>';
    root.appendChild(body);
    const totals = document.createElement("div");
    totals.setAttribute("id", "studio-monitor-totals");
    root.appendChild(totals);
    const status = element(document, "p", "campaigns-status");
    status.setAttribute("role", "status");
    status.setAttribute("aria-live", "polite");
    const dialog = element(document, "div", "studio-publish-dialog"); dialog.style.display = "flex";
    const publishStatus = element(document, "div", "studio-publish-status"); publishStatus.style.display = "none";
    const publishBtn = element(document, "button", "studio-publish-btn");
    const listSel = document.createElement("select");
    listSel.setAttribute("id", "studio-publish-list");
    listSel.value = "list-1";
    root.appendChild(listSel);
    const channel = document.createElement("input");
    channel.setAttribute("data-publish-channel", "email");
    channel.checked = true;
    root.appendChild(channel);
    const ack = document.createElement("input");
    ack.setAttribute("id", "studio-publish-live-ack");
    ack.checked = true;
    root.appendChild(ack);

    const state = { warns: [], posts: [], listCalls: 0, publishCalls: 0 };
    const handlers = {
        list: async () => campaignFixture(),
        instagram: async () => ({ campaigns: [] }),
        recipients: async () => ({ recipients: 5, excluded: 0 }),
        fetch: async (url) => (/\/api\/instagram\/campaigns$/.test(url)
            ? { ok: true, json: async () => ({ campaigns: [] }) }
            : { ok: true, json: async () => ({}) }),
    };
    const sandbox = {
        document, Intl, Date, Math, JSON, Promise,
        console: { log() {}, info() {}, warn(m) { state.warns.push(String(m)); }, error() {} },
        setTimeout() { return 0; }, clearTimeout() {}, setInterval() { return 0; }, clearInterval() {},
        localStorage: { getItem() { return null; }, setItem() {}, removeItem() {} },
        sessionStorage: { getItem() { return null; }, setItem() {}, removeItem() {} },
        escapeHtml, gbT: t,
    };
    sandbox.window = sandbox;
    sandbox.fetch = (url, init) => handlers.fetch(url, init || {});
    const context = vm.createContext(sandbox);
    vm.runInContext(src("js/campaigns/01_state.js"), context, { filename: "js/campaigns/01_state.js" });
    vm.runInContext(src("js/campaigns/04_monitor.js"), context, { filename: "js/campaigns/04_monitor.js" });
    vm.runInContext(src("js/campaigns/05_actions.js"), context, { filename: "js/campaigns/05_actions.js" });

    const cs = sandbox.CampStudio;
    cs.api.list = () => { state.listCalls += 1; return handlers.list(); };
    cs.api.listInstagram = () => handlers.instagram();
    cs.api.recipients = () => handlers.recipients();
    const h = {
        cs, root, body, status, dialog, publishStatus, publishBtn, state, document, sandbox,
        setList(fn) { handlers.list = fn; },
        setInstagram(fn) { handlers.instagram = fn; },
        setFetch(fn) { handlers.fetch = fn; },
    };
    if (options && options.beforeRecovery) options.beforeRecovery(h);
    vm.runInContext(src("campaigns/campaigns-recovery.js"), context, { filename: "campaigns/campaigns-recovery.js" });
    return h;
}

module.exports = { bootCampaigns, campaignFixture };
