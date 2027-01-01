"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const source = fs.readFileSync(path.join(__dirname, "../retail/retail.js"), "utf8");
const render = source.slice(source.indexOf("function renderBranches()"), source.indexOf("function renderStock()"));
const locales = path.resolve(__dirname, "../../../../botlib/locales");
for (const locale of ["en", "pt-BR", "fr", "de", "es", "it", "ru", "ja", "ko", "zh-CN"]) {
    const common = fs.readFileSync(path.join(locales, locale, "common.ftl"), "utf8");
    const edit = common.match(/^action-edit\s*=\s*(.+)$/m)[1].trim();
    const table = {querySelectorAll: () => []};
    vm.runInNewContext(render + "\nrenderBranches();", {
        document: {getElementById: () => table},
        state: {branches: [{id: "sample", status: "active"}]},
        label: (key, fallback) => key === "action-edit" ? edit : fallback,
        escapeHtml: String,
        money: String,
        metricMoney: String
    });
    assert.match(table.innerHTML, /data-i18n="action-edit"/);
    assert.ok(table.innerHTML.includes('data-retail-edit-branch="sample">' + edit + '</button>'), locale);
}
console.log("PASS Retail branch edit action in ten locales");
