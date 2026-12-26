#!/usr/bin/env node
"use strict";
// #4775 — main feed/community/announcement reads only; no post or reaction.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const ROOT = path.resolve(__dirname, "../../../..");
const read = (p) => fs.readFileSync(path.join(ROOT, p), "utf8");

function fixture(locale = {}) {
    const content = {
        innerHTML: "", isConnected: true, analytics: false,
        querySelector(selector) { return selector === "[data-analytics-view]" && this.analytics ? {} : null; },
    };
    const document = {
        currentScript: null, activeElement: null,
        querySelector: (selector) => selector === "#social-content" ? content : null,
        querySelectorAll: () => [],
        getElementById: () => null,
        createElement() {
            return {
                set textContent(s) {
                    this.innerHTML = String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
                },
            };
        },
    };
    const window = { gbT: (key, fallback) => locale[key] || fallback };
    let reply;
    const requests = [];
    const context = vm.createContext({
        window, document, console: { error() {} },
        fetch: async (url, options) => {
            assert.ok(["/api/social/feed", "/api/social/communities", "/api/social/announcements"].includes(url), "fixture allows only main Social read routes");
            assert.ok(!options || !options.method || options.method === "GET", "only synthetic GET is allowed");
            requests.push(url);
            if (reply.reject) throw new Error("synthetic transport error");
            return { ok: reply.status >= 200 && reply.status < 300, status: reply.status, async json() {
                if (reply.badJson) throw new Error("synthetic parse error");
                return reply.body;
            } };
        },
    });
    vm.runInContext(read("botui/ui/suite/social/social.js"), context, { filename: "social.js" });
    return {
        content, requests,
        async show(fn, value, guard, analytics = false) {
            content.analytics = analytics;
            content.innerHTML = "previous rendered view";
            reply = value;
            window[fn](guard);
            for (let i = 0; i < 12; i++) await Promise.resolve();
            return content.innerHTML;
        },
    };
}

async function main() {
    const sample = fixture();
    let passed = 0;
    const check = (condition, message) => { assert.ok(condition, message); passed++; };
    const views = [
        { fn: "showFeed", valid: { posts: [{ author_name: "Synthetic author", content: "Synthetic feed" }] },
            empty: { posts: [] }, item: "Synthetic feed", emptyText: "No posts yet", error: "Could not load feed." },
        { fn: "showCommunities", valid: [{ name: "Synthetic community", description: "Synthetic group" }],
            empty: [], item: "Synthetic community", emptyText: "No communities yet.", error: "Could not load communities." },
        { fn: "showAnnouncements", valid: [{ author: { name: "Synthetic author" }, content: "Synthetic notice" }],
            empty: [], item: "Synthetic notice", emptyText: "No announcements yet.", error: "Could not load announcements." },
    ];
    for (const view of views) {
        let result = await sample.show(view.fn, { status: 200, body: view.valid });
        check(result.includes(view.item), view.fn + " valid response renders record");
        result = await sample.show(view.fn, { status: 200, body: view.empty });
        check(result.includes(view.emptyText), view.fn + " explicit empty success");
        for (const status of [401, 403, 429, 503]) {
            result = await sample.show(view.fn, { status, body: { error: "synthetic refusal" } });
            check(result.includes(view.error) && !result.includes(view.emptyText), view.fn + " HTTP " + status + " is unavailable, not empty");
            check(!result.includes("synthetic refusal"), view.fn + " raw server error not shown");
        }
        result = await sample.show(view.fn, { status: 503, body: view.valid });
        check(result.includes(view.error) && !result.includes(view.item), view.fn + " a non-2xx response is not a successful view");
        for (const body of [null, {}, { error: "bad payload" }]) {
            result = await sample.show(view.fn, { status: 200, body });
            check(result.includes(view.error) && !result.includes(view.emptyText), view.fn + " malformed 200 payload fails honestly");
        }
        result = await sample.show(view.fn, { status: 200, badJson: true });
        check(result.includes(view.error), view.fn + " bad JSON error");
        result = await sample.show(view.fn, { reject: true });
        check(result.includes(view.error), view.fn + " transport rejection");
        result = await sample.show(view.fn, { status: 503, body: {} }, undefined, true);
        check(!result.includes(view.error) && !result.includes(view.emptyText), view.fn + " existing analytics guard protects view from late error");
    }
    check((await sample.show("showFeed", { status: 503, body: {} }, () => false)) === "previous rendered view", "existing guarded feed request ignores late error");
    const translated = fixture({ "gb-state-error-title": "Não foi possível carregar este conteúdo" });
    check((await translated.show("showFeed", { status: 503, body: {} })).includes("Não foi possível carregar este conteúdo"), "existing localized error key is used");
    for (const locale of ["en", "pt-BR", "es", "fr", "de", "it", "ja", "ko", "ru", "zh-CN"]) {
        check(read("botlib/locales/" + locale + "/common.ftl").includes("gb-state-error-title = "), locale + " error key exists");
    }
    console.log("issue 4775 Social read states: " + passed + " checks PASS; " + sample.requests.length + " synthetic GET requests");
}
main().catch((error) => { console.error(error); process.exitCode = 1; });
