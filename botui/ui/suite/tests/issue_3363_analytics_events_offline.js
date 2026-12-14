"use strict";

/*
 * #3363 — offline verification of two rows:
 *
 *   Analytics  analytics/analytics-ops.js:46-79,132
 *              analytics/analytics-docs-06-controller.js:119
 *              Every .analytics-tab has an accessible name and
 *              ArrowRight/ArrowLeft/Home/End switch tabs with aria-selected
 *              and a roving tabindex.
 *   Events     events/02_admin.js:8-25,60-90
 *              events/00_api.js:33
 *              events/99_init.js:65
 *              The admin DLQ/replay panel tells unavailable, empty, denied
 *              and loaded apart, and a replay is idempotent.
 *
 * The shipped modules run in the shared MiniNode DOM. No server, browser,
 * network or npm dependency is involved.
 *
 * Run: node botui/ui/suite/tests/issue_3363_analytics_events_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const SUITE = path.resolve(__dirname, "..");
const REPO = path.resolve(SUITE, "../../..");
const EN_LOCALES = path.join(REPO, "botlib/locales/en");

let passed = 0;
let failed = 0;

function check(condition, label, extra) {
    if (condition) passed += 1;
    else {
        failed += 1;
        console.error("FAIL " + label + (extra === undefined ? "" : "\n  " + extra));
    }
}

function src(relative) {
    return fs.readFileSync(path.join(SUITE, relative), "utf8");
}

function squash(text) {
    return String(text == null ? "" : text).replace(/\s+/g, " ").trim();
}

function flush(rounds) {
    let chain = Promise.resolve();
    for (let i = 0; i < (rounds || 8); i += 1) chain = chain.then(() => Promise.resolve());
    return chain;
}

function t(key, fallback, params) {
    let text = fallback === undefined ? key : String(fallback);
    Object.keys(params || {}).forEach((name) => {
        text = text.split("{" + name + "}").join(String(params[name]));
    });
    return text;
}

/* English catalogue, used exactly like js/i18n-elements.js does at runtime:
 * data-i18n fills the element text, data-i18n-aria-label fills aria-label. */
function englishCatalog() {
    const catalog = {};
    fs.readdirSync(EN_LOCALES).filter((file) => file.endsWith(".ftl")).forEach((file) => {
        fs.readFileSync(path.join(EN_LOCALES, file), "utf8").split(/\r?\n/).forEach((line) => {
            const match = /^([A-Za-z0-9_.-]+)\s*=\s*(.*)$/.exec(line);
            if (match) catalog[match[1]] = match[2];
        });
    });
    return catalog;
}

/* ── Analytics tablist ────────────────────────────────────────────────── */

function tabsMarkup() {
    const html = fs.readFileSync(path.join(SUITE, "analytics/analytics.html"), "utf8");
    const start = html.indexOf('<nav class="analytics-tabs"');
    const end = html.indexOf("</nav>", start);
    if (start === -1 || end === -1) throw new Error("analytics tablist not found");
    return html.slice(start, end + "</nav>".length);
}

function bootAnalytics() {
    const document = createDocument();
    document.body.innerHTML = tabsMarkup() +
        '<section class="analytics-pane active" id="analytics-product-pane"></section>' +
        '<section class="analytics-pane" id="analytics-operations-pane"></section>' +
        '<section class="analytics-pane" id="analytics-documents-pane"></section>';

    const statuses = [];
    const sandbox = {
        document,
        console: { log() {}, info() {}, warn() {}, error() {} },
        htmx: null,
        setInterval() { return 1; },
        clearInterval() {},
        fetch() { return Promise.resolve({ ok: false, status: 404 }); },
    };
    sandbox.window = sandbox;
    sandbox.addEventListener = function () {};
    const context = vm.createContext(sandbox);

    vm.runInContext(src("analytics/analytics-ops.js"), context, { filename: "analytics/analytics-ops.js" });
    vm.runInContext(src("analytics/analytics-docs-01-schema.js"), context, { filename: "analytics/analytics-docs-01-schema.js" });

    const docs = sandbox.AnalyticsDocs;
    docs.setStatus = (status) => statuses.push(status);
    docs.markAllTables = (status) => statuses.push("tables:" + status);
    docs.renderFreshness = () => {};
    docs.normalize = () => null;
    docs.exportCsv = () => {};

    vm.runInContext(src("analytics/analytics-docs-06-controller.js"), context, {
        filename: "analytics/analytics-docs-06-controller.js",
    });

    return {
        document,
        sandbox,
        docs,
        statuses,
        tabs() { return document.querySelectorAll(".analytics-tab"); },
    };
}

function testAnalyticsAccessibleNames() {
    const boot = bootAnalytics();
    const tabs = boot.tabs();
    const list = boot.document.querySelector(".analytics-tabs");
    const catalog = englishCatalog();

    check(tabs.length === 3, "the analytics tablist ships three tabs");
    check(!!list && list.getAttribute("role") === "tablist", "the tab container is a tablist");
    check(!!list && !!list.getAttribute("aria-label"), "the tablist itself has an accessible name");

    tabs.forEach((tab) => {
        const tabName = tab.dataset.tab;
        check(tab.getAttribute("role") === "tab", "tab " + tabName + " has role=tab");
        const controls = tab.getAttribute("aria-controls") || "";
        check(!!boot.document.getElementById(controls),
            "tab " + tabName + " points aria-controls at a pane");

        /* Accept the shipped accessible-name source: aria-label, literal text,
         * or a data-i18n key that the runtime catalogue resolves. */
        const key = tab.getAttribute("data-i18n") || "";
        const declared = (tab.getAttribute("aria-label") || "").trim() ||
            (tab.textContent || "").trim() || (catalog[key] ? key : "");
        check(declared.length > 0, "tab " + tabName + " declares an accessible name");
    });

    /* Apply the catalogue the way js/i18n-elements.js applies it. */
    tabs.forEach((tab) => {
        const key = tab.getAttribute("data-i18n");
        if (key && catalog[key]) tab.textContent = catalog[key];
        const ariaKey = tab.getAttribute("data-i18n-aria-label");
        if (ariaKey && catalog[ariaKey]) tab.setAttribute("aria-label", catalog[ariaKey]);
    });
    const names = tabs.map((tab) => squash(tab.getAttribute("aria-label") || tab.textContent));
    check(names.every((name) => name.length > 0), "every tab has a rendered accessible name");
    check(names.join("|") === "Product|Operations|Documents",
        "the rendered names are Product, Operations, Documents", names.join("|"));

    const selected = tabs.filter((tab) => tab.getAttribute("aria-selected") === "true");
    const inOrder = tabs.filter((tab) => tab.tabIndex === 0);
    check(selected.length === 1 && selected[0].dataset.tab === "product",
        "the product tab is the only selected tab at load");
    check(inOrder.length === 1 && inOrder[0] === selected[0],
        "the roving tabindex starts on the selected tab");
}

function press(tab, key) {
    let prevented = false;
    tab.dispatchEvent({
        type: "keydown",
        key,
        target: tab,
        preventDefault() { prevented = true; this.defaultPrevented = true; },
    });
    return prevented;
}

async function testAnalyticsKeyboard() {
    const boot = bootAnalytics();
    const byName = (name) => boot.tabs().filter((tab) => tab.dataset.tab === name)[0];

    function assertSelected(name, label) {
        const tabs = boot.tabs();
        const active = tabs.filter((tab) => tab.getAttribute("aria-selected") === "true");
        const inOrder = tabs.filter((tab) => tab.tabIndex === 0);
        const others = tabs.filter((tab) => tab !== (active[0] || null));
        check(active.length === 1 && active[0].dataset.tab === name,
            label + " selects the " + name + " tab");
        check(inOrder.length === 1 && inOrder[0] === active[0],
            label + " leaves a single tab in the roving tab order");
        check(boot.document.activeElement === active[0], label + " moves focus with the selection");
        check(active[0] && active[0].classList.contains("active"),
            label + " moves the active class");
        check(others.every((tab) => tab.getAttribute("aria-selected") === "false" && tab.tabIndex === -1),
            label + " clears aria-selected and tabindex on every other tab");
        const pane = boot.document.getElementById("analytics-" + name + "-pane");
        check(!!pane && pane.classList.contains("active"), label + " shows only the " + name + " pane");
    }

    check(press(byName("product"), "ArrowRight"), "ArrowRight is handled");
    await flush(10);
    assertSelected("operations", "ArrowRight from Product");

    check(press(byName("operations"), "ArrowRight"), "ArrowRight is handled on the middle tab");
    await flush(10);
    assertSelected("documents", "ArrowRight from Operations");

    check(press(byName("documents"), "ArrowRight"), "ArrowRight wraps from the last tab");
    await flush(10);
    assertSelected("product", "ArrowRight wrapping");

    check(press(byName("product"), "ArrowLeft"), "ArrowLeft wraps from the first tab");
    await flush(10);
    assertSelected("documents", "ArrowLeft wrapping");

    check(press(byName("operations"), "Home"), "Home is handled");
    await flush(10);
    assertSelected("product", "Home");

    check(press(byName("product"), "End"), "End is handled");
    await flush(10);
    assertSelected("documents", "End");

    const before = boot.tabs().map((tab) => tab.dataset.tab + ":" + tab.getAttribute("aria-selected")).join(",");
    check(!press(byName("product"), "a"), "an unhandled key is not prevented");
    check(boot.tabs().map((tab) => tab.dataset.tab + ":" + tab.getAttribute("aria-selected")).join(",") === before,
        "an unhandled key does not change the selection");

    /* The docs controller took over showAnalyticsTab, so the same key handler
     * now reaches the documents pane and starts its load. */
    check(boot.statuses.indexOf("empty") !== -1,
        "selecting Documents through the keyboard runs the docs controller load");
}

/* ── Events admin panel ───────────────────────────────────────────────── */

const EVENTS_HTML = fs.readFileSync(path.join(SUITE, "events/events.html"), "utf8");

function makeResponse(status, payload) {
    return {
        ok: status >= 200 && status < 300,
        status,
        json() { return Promise.resolve(payload); },
    };
}

function bootEvents(options) {
    const opts = options || {};
    const document = createDocument();
    document.body.innerHTML = EVENTS_HTML;
    if (opts.admin) document.body.classList.add("is-admin");

    const calls = [];
    const sandbox = {
        document,
        console: { log() {}, info() {}, warn() {}, error() {} },
        gbT: t,
    };
    sandbox.window = sandbox;
    sandbox.addEventListener = function () {};

    sandbox.fetch = function (url, request) {
        const method = (request && request.method) || "GET";
        calls.push({ url: String(url), method, body: request && request.body, options: request || {} });

        if (/\/api\/events\/dead-letters$/.test(url)) {
            if (opts.listNetworkError) return Promise.reject(new Error("network down"));
            if (opts.listStatus) return Promise.resolve(makeResponse(opts.listStatus, null));
            const value = typeof opts.list === "function" ? opts.list() : (opts.list || []);
            return Promise.resolve(makeResponse(200, value));
        }
        if (/\/api\/events\/replay$/.test(url)) {
            const value = typeof opts.replay === "function" ? opts.replay() : (opts.replay || { deduped: false });
            return Promise.resolve(makeResponse(200, value));
        }
        return Promise.reject(new Error("unexpected events request " + url));
    };

    const context = vm.createContext(sandbox);
    ["events/00_api.js", "events/01_contract.js", "events/02_admin.js"].forEach((file) => {
        vm.runInContext(src(file), context, { filename: file });
    });
    vm.runInContext(src("events/99_init.js"), context, { filename: "events/99_init.js" });

    return {
        document,
        sandbox,
        NS: sandbox.GBEvents,
        calls,
        app: document.getElementById("events-app"),
        dlqRows() { return document.querySelectorAll("#events-dlq tr"); },
        status() { return squash(document.getElementById("events-replay-status").textContent); },
        count() { return squash(document.getElementById("events-delivery-count").textContent); },
        button() { return document.getElementById("events-replay-btn"); },
    };
}

async function testEventsApiStatus() {
    function apiWith(fetchImpl) {
        const document = createDocument();
        document.body.innerHTML = '<div id="events-app"></div>';
        const sandbox = { document, console: { log() {}, warn() {}, error() {} } };
        sandbox.window = sandbox;
        sandbox.fetch = fetchImpl;
        vm.runInContext(src("events/00_api.js"), vm.createContext(sandbox), { filename: "events/00_api.js" });
        return sandbox.GBEvents.api;
    }

    const forbidden = apiWith(() => Promise.resolve(makeResponse(403, null)));
    try {
        await forbidden.list();
        check(false, "a 403 rejects the dead-letter list");
    } catch (error) {
        check(error.status === 403, "a 403 keeps its status on the error", String(error.status));
    }

    const unauthorized = apiWith(() => Promise.resolve(makeResponse(401, null)));
    try {
        await unauthorized.list();
        check(false, "a 401 rejects the dead-letter list");
    } catch (error) {
        check(error.status === 401, "a 401 keeps its status on the error", String(error.status));
    }

    const down = apiWith(() => Promise.resolve(makeResponse(503, null)));
    try {
        await down.list();
        check(false, "a 503 rejects the dead-letter list");
    } catch (error) {
        check(error.status === 503, "a 503 keeps its status on the error", String(error.status));
    }

    const offline = apiWith(() => Promise.reject(new Error("offline")));
    try {
        await offline.list();
        check(false, "a network failure rejects the dead-letter list");
    } catch (error) {
        check(error.status === 0, "a network failure is status 0, not a denial", String(error.status));
    }

    let seen = null;
    const replayApi = apiWith((url, request) => {
        seen = { url, request };
        return Promise.resolve(makeResponse(200, { deduped: false }));
    });
    const result = await replayApi.replay("evt_01:sub_9");
    check(seen && seen.url === "/api/events/replay", "replay posts to the replay route");
    check(seen && seen.request.method === "POST", "replay is a POST");
    check(seen && seen.request.body === JSON.stringify({ idempotency_key: "evt_01:sub_9" }),
        "replay sends exactly the idempotency key");
    check(result && result.deduped === false, "a fresh replay returns the server result");
}

async function testEventsPanelStates() {
    const states = {};

    /* Denied: no administrator and no AuthService helper. */
    let boot = bootEvents({ admin: false });
    await flush(6);
    let rows = boot.dlqRows();
    let cell = rows[0] && rows[0].children[0];
    check(boot.calls.length === 0, "the denied panel never calls the events service");
    check(rows.length === 1, "denied renders exactly one state row");
    check(!!cell && cell.getAttribute("role") === "status" && cell.getAttribute("aria-live") === "polite",
        "the denied state is announced as a live status");
    check(!!cell && /requires an administrator account/i.test(cell.textContent),
        "denied names the administrator requirement");
    check(boot.button().disabled === true, "denied disables replay");
    check(/requires an administrator account/i.test(boot.status()), "denied writes the reason to the status line");
    check(boot.app.dataset.source === "denied", "denied marks the panel source");
    states.denied = boot.status();

    /* Unavailable: an administrator, but the service fails. */
    boot = bootEvents({ admin: true, listStatus: 503 });
    await flush(6);
    rows = boot.dlqRows();
    cell = rows[0] && rows[0].children[0];
    const retry = cell && cell.querySelector("button");
    check(rows.length === 1, "unavailable renders exactly one state row");
    check(!!cell && /service is unavailable/i.test(cell.textContent),
        "unavailable names the dead service instead of an empty queue");
    check(!!retry && /Try again/i.test(retry.textContent), "unavailable offers a retry action");
    check(boot.button().disabled === true, "unavailable disables replay");
    check(/service is unavailable/i.test(boot.status()), "unavailable writes the reason to the status line");
    check(boot.app.dataset.source === "unavailable", "unavailable marks the panel source");
    states.unavailable = boot.status();
    const callsBeforeRetry = boot.calls.length;
    retry.click();
    await flush(8);
    check(boot.calls.length === callsBeforeRetry + 1, "the retry action asks the service again");

    /* Empty: the service answered with no dead letters. */
    boot = bootEvents({ admin: true, list: [] });
    await flush(6);
    rows = boot.dlqRows();
    check(rows.length === 1, "empty renders exactly one state row");
    check(/No dead letters\./i.test(rows[0].textContent), "empty says there are no dead letters");
    check(boot.button().disabled === false, "empty leaves replay available");
    boot.button().click();
    await flush(6);
    check(/No dead letters to replay/i.test(boot.status()), "replaying an empty queue reports nothing to send");
    check(boot.calls.filter((call) => call.method === "POST").length === 0,
        "replaying an empty queue never posts a duplicate");
    states.empty = boot.status();

    /* Loaded: one dead letter, then two replays of the same key. */
    const letter = {
        idempotency_key: "evt_01:sub_9",
        event_id: "evt_01",
        event_type: "doc.published",
        attempts: 3,
    };
    let replays = 0;
    boot = bootEvents({
        admin: true,
        list: () => [letter],
        replay: () => { replays += 1; return { deduped: replays > 1 }; },
    });
    await flush(6);
    rows = boot.dlqRows();
    const cells = rows[0] ? rows[0].children : [];
    check(rows.length === 1, "loaded renders the dead letter row");
    check(rows[0] && rows[0].dataset.key === letter.idempotency_key,
        "the loaded row is keyed by the idempotency key");
    check(cells.length === 4 && cells[0].textContent === "doc.published" &&
        cells[1].textContent === letter.idempotency_key && cells[2].textContent === "3" &&
        /Dead lettered/i.test(cells[3].textContent), "the loaded row shows event, key, attempts and status");
    check(boot.button().disabled === false, "loaded enables replay");

    boot.button().click();
    await flush(10);
    let posts = boot.calls.filter((call) => call.method === "POST");
    check(posts.length === 1, "the first replay posts once");
    check(posts[0] && posts[0].url === "/api/events/replay", "the first replay uses the replay route");
    check(posts[0] && posts[0].body === JSON.stringify({ idempotency_key: letter.idempotency_key }),
        "the first replay names the key");
    check(/Delivered once for evt_01:sub_9/i.test(boot.status()), "the first replay reports one delivery");
    check(/total 1/i.test(boot.status()), "the first replay reports a delivery count of one");
    check(/Deliveries for this key: 1/i.test(boot.count()), "the count line shows one delivery");
    states.loaded = boot.status();

    boot.button().click();
    await flush(10);
    posts = boot.calls.filter((call) => call.method === "POST");
    check(posts.length === 2, "the second replay asks the server again");
    check(posts[1] && posts[1].body === posts[0].body, "the second replay uses the same idempotency key");
    check(/Already delivered for evt_01:sub_9/i.test(boot.status()),
        "the second replay is reported as already delivered");
    check(/total 1/i.test(boot.status()), "the second replay never raises the total");
    check(/Deliveries for this key: 1/i.test(boot.count()), "the second replay keeps the delivery count at one");
    check(boot.NS.delivery.countFor(letter.idempotency_key) === 1,
        "the client ledger records one delivery, not two");
    check(boot.dlqRows().length === 1, "idempotent replay does not duplicate the dead-letter row");

    check(new Set(Object.values(states)).size === 4,
        "denied, unavailable, empty and loaded are four different surfaces",
        JSON.stringify(states));

    /* The contract engine used by the native queue is idempotent too. */
    const contract = boot.NS.contract;
    const engine = new contract.DeliveryEngine();
    const key = contract.idempotencyKey("evt_01", "sub_9");
    engine.seedDeadLetter({ event_id: "evt_01", type: "doc.published" }, "sub_9", 3, "boom");
    const first = engine.replay(key);
    const second = engine.replay(key);
    check(first.status === "delivered" && first.count === 1, "the engine delivers a dead letter once");
    check(second.status === "idempotent" && second.count === 1,
        "the engine reports the second replay as idempotent with the same count");
    check(engine.log.length === 1 && engine.countFor(key) === 1,
        "the engine ledger holds one delivery");
    check(engine.list().length === 0, "the delivered dead letter leaves the queue");
}

/* ── runner ───────────────────────────────────────────────────────────── */

const tests = [
    ["analytics accessible names", testAnalyticsAccessibleNames],
    ["analytics keyboard tabs", testAnalyticsKeyboard],
    ["events API status", testEventsApiStatus],
    ["events panel states and idempotent replay", testEventsPanelStates],
];

async function main() {
    for (const [label, run] of tests) {
        try {
            await run();
        } catch (error) {
            failed += 1;
            console.error("FAIL " + label + " threw\n  " + (error && error.stack ? error.stack : error));
        }
    }
    console.log(passed + " passed, " + failed + " failed");
    if (failed) process.exitCode = 1;
}

main().catch((error) => {
    console.error(error && error.stack ? error.stack : error);
    process.exitCode = 1;
});
