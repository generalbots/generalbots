"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");
const window = {};
vm.runInNewContext(fs.readFileSync(__dirname + "/../products/products-catalog-access.js", "utf8"), {window});

async function check(roles, live, expected, ok = true) {
    let access;
    const notice = {hidden: true, textContent: "Fallback"};
    const catalog = {
        querySelector: () => notice,
        setAttribute: (key, value) => {
            assert.equal(key, "data-catalog-access");
            access = value;
        }
    };
    window.fetch = async (url, options) => {
        assert.equal(url, "/api/auth/me");
        assert.equal(options.cache, "no-store");
        return {ok, json: async () => ({roles})};
    };
    window.gbT = key => key === "products-create-admin-required" ? "Localized" : "";
    await window.GBProductsCatalogAccess({querySelector: () => catalog}, () => live);
    assert.equal(access, expected);
    assert.equal(notice.hidden, expected !== "read");
    if (expected === "read") assert.equal(notice.textContent, "Localized");
}

(async () => {
    await check(["user"], true, "read");
    await check(["manager"], true, "read");
    await check(["user", "admin"], true, "write");
    await check(["SuperAdmin"], true, "write");
    await check(["super_admin"], true, "write");
    await check(["user"], false, undefined);
    await check(null, true, undefined);
    await check(["user"], true, undefined, false);
    console.log("PASS catalog roles, translated notice, stale window and failed identity lookup");
})().catch(error => { console.error(error); process.exitCode = 1; });
