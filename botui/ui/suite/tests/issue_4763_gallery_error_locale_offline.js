"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const test = require("node:test");
const source = fs.readFileSync(path.join(__dirname, "../photos/photos.js"), "utf8");
const labels = {
    "error-http-401": "Autenticação necessária. Por favor, faça login.",
    "error-http-403": "Você não tem permissão para acessar este recurso.",
    "error-http-503": "Serviço temporariamente indisponível. Por favor, tente novamente mais tarde.",
    "photos-drive-error": "Não foi possível acessar seu Drive.",
    "photos-empty": "Nenhuma imagem encontrada.",
    "photos-loading": "Carregando suas imagens.",
    "photos-retry": "Tentar novamente",
};

function fixture() {
    const grid = { innerHTML: "" };
    const count = { textContent: "prior" };
    const retry = { addEventListener(type, handler) { if (type === "click") this.click = handler; } };
    const nodes = { "#photosGrid": grid, "#photosCount": count, "#photosRetry": retry };
    const root = { isConnected: true, querySelector(selector) { return nodes[selector] || null; } };
    const document = { readyState: "loading", querySelector: () => root, addEventListener() {} };
    const window = { gbT: (key, fallback) => labels[key] || fallback };
    let response;
    const calls = [];
    const context = vm.createContext({
        document, window,
        fetch(url, options) {
            assert.match(url, /^\/api\/files\/list\?scope=user&_/);
            assert.equal(options.method, undefined);
            calls.push(url);
            return response;
        },
    });
    vm.runInContext(source, context);
    return { grid, count, retry, calls,
        start(value) { response = value; root.gbPhotos.load(); },
        reload(value) { response = value; retry.click(); },
        settle: () => new Promise(resolve => setImmediate(resolve)),
    };
}
const http = (status, payload = []) => Promise.resolve({
    status, ok: status >= 200 && status < 300, json: async () => payload,
});
function error(f, label) {
    assert.match(f.grid.innerHTML, /role="alert"/);
    assert.ok(f.grid.innerHTML.includes(label), f.grid.innerHTML);
    assert.ok(f.grid.innerHTML.includes(labels["photos-retry"]));
    assert.equal(f.count.textContent, "");
    assert.doesNotMatch(f.grid.innerHTML, /Drive listing failed|Failed to fetch|synthetic raw secret|Nenhuma imagem encontrada/);
}

test("401 listing failure is localized without exposing raw error", async () => {
    const f = fixture(); f.start(http(401)); await f.settle();
    error(f, labels["error-http-401"]);
});
test("403 listing failure is localized and remains an error", async () => {
    const f = fixture(); f.start(http(403)); await f.settle();
    error(f, labels["error-http-403"]);
});
test("429 and 503 map to existing temporary-unavailability text", async () => {
    for (const status of [429, 503]) {
        const f = fixture(); f.start(http(status)); await f.settle();
        error(f, labels["error-http-503"]);
    }
});
test("other HTTP listing errors present the generic Drive failure", async () => {
    const f = fixture(); f.start(http(500)); await f.settle();
    error(f, labels["photos-drive-error"]);
});
test("network/parse failure cannot display raw exception text", async () => {
    for (const response of [
        Promise.reject(new TypeError("Failed to fetch synthetic raw secret")),
        Promise.resolve({ status: 200, ok: true, json: async () => { throw new Error("synthetic raw secret"); } }),
    ]) {
        const f = fixture(); f.start(response); await f.settle();
        error(f, labels["photos-drive-error"]);
    }
});
test("retry after failed listing recovers to genuine localized empty state", async () => {
    const f = fixture(); f.start(http(503)); await f.settle();
    f.reload(http(200)); await f.settle();
    assert.match(f.grid.innerHTML, /role="status"/);
    assert.ok(f.grid.innerHTML.includes(labels["photos-empty"]));
    assert.doesNotMatch(f.grid.innerHTML, /role="alert"/);
    assert.equal(f.calls.length, 2);
});
test("late failed listing cannot overwrite a newer successful empty state", async () => {
    const f = fixture();
    let rejectOld;
    f.start(new Promise((resolve, reject) => { rejectOld = reject; }));
    f.start(http(200)); await f.settle();
    rejectOld(new Error("synthetic raw secret")); await f.settle();
    assert.ok(f.grid.innerHTML.includes(labels["photos-empty"]));
    assert.doesNotMatch(f.grid.innerHTML, /role="alert"/);
});
