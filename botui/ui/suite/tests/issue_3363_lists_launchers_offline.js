"use strict";

/*
 * #3363 — runtime confirmation of rows 9 and 11.
 *
 * Row 9  Lists + Message Templates
 *        lists/lists.js:292-350 (one delegated submit binding + window handler exports)
 *        templates/templates.js:11-17 (forwarding redirect)
 *        The lists fragment is mounted, driven (create / filter / import),
 *        torn down and mounted again; the second mount must resolve the same
 *        handlers and must not double-fire the submit handler. Re-running the
 *        module over the same live form must stay at one submit -> one POST,
 *        and the binding must exist when the script runs before the markup.
 *
 * Row 11 Launchers
 *        assistant/assistant-launcher.js:4-20
 *        biometry/biometry-launcher.js:4-20
 *        brazil/brazil-launcher.js:4-20
 *        dashboards/dashboards-launcher.js:4-20
 *        plus recovery:
 *        assistant/modules/02_api.js:282 (visible reconnect banner)
 *        dashboards/modules/02_list.js:8 (named list failure + retry)
 *        brazil/brazil.js:54 (named fragment failure + retry)
 *
 * Offline only: the shipped modules run in the shared MiniNode DOM.
 * Run: node botui/ui/suite/tests/issue_3363_lists_launchers_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const SUITE = path.resolve(__dirname, "..");
let passed = 0;
let failed = 0;

function check(condition, label, extra) {
    if (condition) passed += 1;
    else {
        failed += 1;
        console.error("FAIL " + label + (extra === undefined ? "" : "\n  " + extra));
    }
}

/* A gap is real behaviour this test cannot claim as a pass. It is printed and
 * reported, never counted as a passing assertion. */
function note(label, extra) {
    console.log("NOTE " + label + (extra === undefined ? "" : " :: " + extra));
}

function src(relative) {
    return fs.readFileSync(path.join(SUITE, relative), "utf8");
}

function flush(rounds) {
    let chain = Promise.resolve();
    for (let i = 0; i < (rounds || 10); i += 1) chain = chain.then(() => Promise.resolve());
    return chain;
}

function response(body, ok, status) {
    return {
        ok: ok !== false,
        status: status || 200,
        json: async () => body,
        text: async () => (typeof body === "string" ? body : JSON.stringify(body)),
    };
}

function element(doc, tag, id, parent, className) {
    const node = doc.createElement(tag);
    if (id) node.setAttribute("id", id);
    if (className) node.className = className;
    if (parent) parent.appendChild(node);
    return node;
}

function baseSandbox(document, extra) {
    const errors = [];
    const sandbox = Object.assign({
        document,
        console: {
            log() {}, info() {}, warn() {},
            error(...args) { errors.push(args.map(String).join(" ")); },
        },
        Promise,
        setTimeout(callback) { if (typeof callback === "function") callback(); return 0; },
        clearTimeout() {},
        Intl,
        _errors: errors,
    }, extra || {});
    sandbox.window = sandbox;
    sandbox.globalThis = sandbox;
    vm.createContext(sandbox);
    return sandbox;
}

function contextOf(sandbox) {
    return vm.isContext(sandbox) ? sandbox : vm.createContext(sandbox);
}

function run(sandbox, relative, name) {
    vm.runInContext(src(relative), sandbox, { filename: name || relative });
}

/* ── Row 9: Lists ─────────────────────────────────────────────────────── */

function buildListsDom(doc) {
    const root = element(doc, "div", "lists-app", doc.body);
    const tabs = element(doc, "nav", null, root, "xrm-tabs");
    ["all", "static", "dynamic"].forEach((view) => {
        const tab = element(doc, "button", null, tabs, "xrm-tab" + (view === "all" ? " active" : ""));
        tab.setAttribute("data-view", view);
    });
    const grid = element(doc, "div", "listsList", root);

    const listModal = element(doc, "div", "list-modal", root);
    listModal.style.display = "none";
    const title = element(doc, "h2", "list-modal-title", listModal);
    title.textContent = "Create List";
    const form = element(doc, "form", "list-form", listModal);
    const idInput = element(doc, "input", "list-form-id", form);
    idInput.setAttribute("name", "id");
    const nameInput = element(doc, "input", "list-form-name", form);
    nameInput.setAttribute("name", "name");
    const typeSelect = element(doc, "select", "list-form-type", form);
    typeSelect.setAttribute("name", "list_type");
    typeSelect.value = "static";
    const query = element(doc, "textarea", "list-form-query", form);
    query.setAttribute("name", "query_text");
    element(doc, "button", "list-form-submit", listModal, "btn-primary").textContent = "Create List";
    form.reset = function reset() {
        ["list-form-id", "list-form-name", "list-form-query"].forEach((id) => {
            const node = doc.getElementById(id);
            if (node) node.value = "";
        });
    };

    const membersModal = element(doc, "div", "members-modal", root);
    membersModal.style.display = "none";
    element(doc, "h2", "members-modal-title", membersModal);
    element(doc, "div", "members-content", membersModal);

    const deleteModal = element(doc, "div", "delete-modal", root);
    deleteModal.style.display = "none";
    element(doc, "span", "delete-list-name", deleteModal);
    element(doc, "button", "btn-confirm-delete", deleteModal);

    const importModal = element(doc, "div", "import-modal", root);
    importModal.style.display = "none";
    const target = element(doc, "select", "import-target-list", importModal);
    const file = element(doc, "input", "import-csv-file", importModal);
    file.setAttribute("type", "file");
    element(doc, "div", "import-preview", importModal);

    return { root, grid, tabs, form, listModal, importModal, target, file };
}

function listsState(lists) {
    return {
        lists,
        calls: [],
        created: [],
        members: [],
        getLists: 0,
        getMembers: 0,
        toasts: [],
    };
}

function listsFetch(state) {
    return function fetch(url, opts) {
        const method = (opts && opts.method) || "GET";
        state.calls.push({ url, method, body: opts && opts.body });
        if (url === "/api/xrm/lists" && method === "GET") {
            state.getLists += 1;
            return Promise.resolve(response(state.lists.slice()));
        }
        if (url === "/api/xrm/lists" && method === "POST") {
            state.created.push(JSON.parse(opts.body));
            return Promise.resolve(response({}, true));
        }
        if (/\/members$/.test(url) && method === "GET") {
            state.getMembers += 1;
            return Promise.resolve(response([]));
        }
        if (/\/members$/.test(url) && method === "POST") {
            state.members.push(JSON.parse(opts.body));
            return Promise.resolve(response({}, true));
        }
        return Promise.resolve(response([], true));
    };
}

function createListsRuntime(doc, state, withForm) {
    class FormData {
        constructor(form) {
            this.pairs = [];
            if (form) {
                form.querySelectorAll("input,select,textarea").forEach((node) => {
                    const name = node.getAttribute("name");
                    if (name) this.pairs.push([name, node.value]);
                });
            }
        }
        append(name, value) { this.pairs.push([name, value]); }
        [Symbol.iterator]() { return this.pairs[Symbol.iterator](); }
    }
    class FileReader {
        constructor() { this.result = ""; this.onload = null; this.onerror = null; }
        readAsText(file) {
            this.result = String((file && file.text) || "");
            if (this.onload) this.onload({ target: this });
        }
    }
    const sandbox = baseSandbox(doc, {
        FormData,
        FileReader,
        fetch: listsFetch(state),
        GBToasts: { show(scope, message, kind) { state.toasts.push({ scope, message, kind }); } },
        URL: { createObjectURL() { return "blob:test"; }, revokeObjectURL() {} },
        gbT(key, fallback) { return fallback === undefined ? key : fallback; },
    });
    return { sandbox, context: contextOf(sandbox) };
}

function listCards(grid) {
    return grid.querySelectorAll(".list-card");
}

function submitForm(form) {
    form.dispatchEvent({
        type: "submit",
        target: form,
        preventDefault() { this.defaultPrevented = true; },
        stopPropagation() { this._stopped = true; },
    });
}

async function testLists() {
    const doc = createDocument();
    const state = listsState([
        { id: "l1", name: "Alpha", list_type: "static", member_count: 2 },
        { id: "l2", name: "Beta", list_type: "dynamic", member_count: 0 },
    ]);
    let dom = buildListsDom(doc);
    const runtime = createListsRuntime(doc, state);
    run(runtime.sandbox, "lists/lists.js");
    await flush(12);

    /* Boot: the list is fetched and rendered, every inline-onclick handler is
     * exported on window. The module used to abort before these exports when
     * a guarded element was missing. */
    check(state.getLists === 1, "boot loads the list from /api/xrm/lists", "GETs=" + state.getLists);
    check(listCards(dom.grid).length === 2, "boot renders both list cards");
    ["showListModal", "hideListModal", "showMembersModal", "hideMembersModal",
        "showDeleteModal", "hideDeleteModal", "showImportModal", "hideImportModal",
        "filterLists", "searchLists", "importLists", "exportLists", "processImport",
        "addMemberToList", "deleteList"].forEach((name) => {
        check(typeof runtime.sandbox[name] === "function", "window." + name + " resolves");
    });

    /* Create: the guarded submit binding posts one record. */
    runtime.sandbox.showListModal();
    check(dom.listModal.style.display === "flex", "showListModal opens the create modal");
    doc.getElementById("list-form-name").value = "Gamma";
    doc.getElementById("list-form-type").value = "static";
    const getListsBeforeCreate = state.getLists;
    submitForm(dom.form);
    await flush(10);
    check(state.created.length === 1, "create submits exactly one list", "POSTs=" + state.created.length);
    check(state.created[0] && state.created[0].name === "Gamma", "create sends the typed name");
    check(state.created[0] && state.created[0].list_type === "static", "create sends the selected type");
    check(state.getLists === getListsBeforeCreate + 1, "create reloads the list after saving");
    check(dom.listModal.style.display === "none", "create closes the modal after saving");

    /* Filter: view and search resolve and narrow the grid. */
    const tabDynamic = dom.tabs.querySelectorAll(".xrm-tab")[2];
    runtime.sandbox.filterLists("dynamic", tabDynamic);
    check(listCards(dom.grid).length === 1, "the dynamic filter keeps one list");
    check(listCards(dom.grid)[0].textContent.indexOf("Beta") !== -1, "the dynamic filter keeps Beta");
    check(tabDynamic.classList.contains("active"), "the dynamic tab becomes active");
    runtime.sandbox.filterLists("all", dom.tabs.querySelectorAll(".xrm-tab")[0]);
    runtime.sandbox.searchLists("alph");
    check(listCards(dom.grid).length === 1, "search narrows the grid to Alpha");
    check(listCards(dom.grid)[0].textContent.indexOf("Alpha") !== -1, "search keeps the matching list");

    /* Import: the import modal resolves and posts every CSV row. */
    runtime.sandbox.importLists();
    check(dom.importModal.style.display === "flex", "import opens its modal");
    check(dom.target.querySelectorAll("option").length === 2, "the import target lists both lists");
    dom.target.value = "l1";
    dom.file.files = [{
        name: "people.csv",
        text: "Name,Email\nAna,ana@example.com\nBob,bob@example.com",
    }];
    runtime.sandbox.processImport();
    await flush(12);
    check(state.members.length === 2, "import posts every CSV row", "members=" + state.members.length);
    check(state.members[0] && state.members[0].name === "Ana" &&
        state.members[0].email === "ana@example.com", "import keeps the first row intact");
    check(state.members[1] && state.members[1].name === "Bob" &&
        state.members[1].email === "bob@example.com", "import keeps the second row intact");
    check(dom.importModal.style.display === "none", "import closes the modal after running");
    check(state.toasts.some((t) => /Imported 2/.test(t.message)), "import reports the imported count");

    /* Teardown: the fragment is removed, as the desktop shell does on close. */
    dom.root.remove();
    check(doc.getElementById("listsList") === null, "teardown removes the list grid");

    /* Re-init: a fresh fragment is mounted and lists.js runs again. */
    dom = buildListsDom(doc);
    state.created = [];
    state.members = [];
    state.getLists = 0;
    run(runtime.sandbox, "lists/lists.js");
    await flush(12);
    check(state.getLists === 1, "re-init loads the list again");
    check(typeof runtime.sandbox.filterLists === "function", "re-init exports filterLists");
    check(typeof runtime.sandbox.processImport === "function", "re-init exports processImport");
    check((doc._listeners.submit || []).length === 1,
        "the re-mounted form has one delegated submit handler",
        "handlers=" + (doc._listeners.submit || []).length);
    check(!dom.form._listeners.submit,
        "the form itself carries no submit listener (delegation owns it)");
    doc.getElementById("list-form-name").value = "Delta";
    submitForm(dom.form);
    await flush(10);
    check(state.created.length === 1, "one submit after re-init creates one list", "POSTs=" + state.created.length);
    const tabDynamic2 = dom.tabs.querySelectorAll(".xrm-tab")[2];
    runtime.sandbox.filterLists("dynamic", tabDynamic2);
    check(listCards(dom.grid).length === 1, "filter still resolves after re-init");
    runtime.sandbox.importLists();
    check(dom.target.querySelectorAll("option").length === 2, "import still resolves after re-init");
    runtime.sandbox.hideImportModal();

    /* Idempotence: re-running the module over the SAME live nodes must not
     * stack a second submit handler, so one submit still posts once. */
    run(runtime.sandbox, "lists/lists.js");
    await flush(10);
    check((doc._listeners.submit || []).length === 1,
        "re-running over the same live form keeps one submit handler",
        "handlers=" + (doc._listeners.submit || []).length);
    state.created = [];
    doc.getElementById("list-form-name").value = "Epsilon";
    submitForm(dom.form);
    await flush(10);
    check(state.created.length === 1,
        "re-running over the same live form posts exactly one list",
        "POSTs=" + state.created.length);
    check(state.created[0] && state.created[0].name === "Epsilon",
        "the single POST carries the form values");

    /* Script-before-markup: the fragment ships its <script> above the modal
     * markup. Delegation binds before the form exists, so create-from-form
     * still posts once the late markup arrives. */
    const earlyDoc = createDocument();
    element(earlyDoc, "div", "listsList", earlyDoc.body);
    const earlyState = listsState([]);
    const early = createListsRuntime(earlyDoc, earlyState, false);
    run(early.sandbox, "lists/lists.js");
    await flush(8);
    check(typeof early.sandbox.showListModal === "function",
        "script-before-markup still exports the modal handler (no module abort)");
    check(!earlyDoc.getElementById("list-form"),
        "the form is still absent when the script finishes");
    buildListsDom(earlyDoc);
    earlyState.created = [];
    const lateForm = earlyDoc.getElementById("list-form");
    earlyDoc.getElementById("list-form-name").value = "Late";
    submitForm(lateForm);
    await flush(8);
    check(earlyState.created.length === 1,
        "create from the late form posts exactly one list",
        "POSTs=" + earlyState.created.length);
    check(earlyState.created[0] && earlyState.created[0].name === "Late",
        "the late-form POST carries the typed name");
}

/* ── Row 9: Message Templates forwarding ──────────────────────────────── */

function testTemplatesForward() {
    const cases = [
        ["", "/campaigns?tab=templates"],
        ["?template=tpl-4", "/campaigns?tab=templates&template=tpl-4"],
        ["?template_id=tpl-5", "/campaigns?tab=templates&template=tpl-5"],
        ["?id=tpl-6", "/campaigns?tab=templates&template=tpl-6"],
        ["?template=tpl-7&mode=preview", "/campaigns?tab=templates&template=tpl-7&mode=preview"],
    ];

    cases.forEach(([search, expected]) => {
        const doc = createDocument();
        const replaced = [];
        const sandbox = baseSandbox(doc, {
            location: {
                search,
                href: "http://localhost:3000/templates",
                replace(url) { replaced.push(url); },
            },
            URLSearchParams,
        });
        run(sandbox, "templates/templates.js");
        check(replaced.length === 1, "templates redirects once for " + (search || "no query"));
        check(replaced[0] === expected, "templates forwards " + (search || "no query") + " to " + expected,
            "got " + replaced[0]);
    });

    /* #3376 retired the standalone launcher entry; the forwarding page is the
     * only /templates surface left. */
    const registry = src("js/window-manager/01_registry.js");
    check(registry.indexOf('id: "templates"') === -1, "the shared registry has no Templates launcher entry");
    check(src("templates/templates.html").indexOf("/suite/templates/templates.js") !== -1,
        "the /templates fragment loads the forwarding script");
}

/* ── Row 11: Assistant recovery banner ────────────────────────────────── */

function testAssistantRecovery() {
    const doc = createDocument();
    const dock = element(doc, "div", "gbComposerDock", doc.body);
    const A = {
        getToken() { return ""; },
        t(key, fallback) { return fallback === undefined ? key : fallback; },
        escapeHtml(value) { return String(value); },
    };
    const windowListeners = {};
    const sandbox = baseSandbox(doc, {
        GBAssistant: A,
        addEventListener(type, handler) {
            (windowListeners[type] = windowListeners[type] || []).push(handler);
        },
        dispatchEvent() { return true; },
    });
    run(sandbox, "assistant/modules/02_api.js");

    check(typeof A.showReconnectBanner === "function",
        "the boot path can reuse the visible recovery banner (#3363)");
    A.showReconnectBanner(true);
    const banner = doc.getElementById("gbReconnectBanner");
    check(!!banner, "a failed identity probe renders a recovery banner");
    check(!!banner && banner.getAttribute("role") === "status", "the recovery banner is a live status region");
    check(!!banner && banner.getAttribute("aria-live") === "polite", "the recovery banner is announced politely");
    check(!!banner && /Reconectando/.test(banner.textContent), "the banner names the recovery state");
    check(!!banner && banner.parentNode === doc.body &&
        doc.body.children.indexOf(banner) === doc.body.children.indexOf(dock) - 1,
        "the banner sits directly above the composer dock");

    A.showReconnectBanner(true);
    check(doc.querySelectorAll("#gbReconnectBanner").length === 1,
        "asking again does not stack a second banner");
    A.showReconnectBanner(false);
    check(doc.getElementById("gbReconnectBanner") === null, "a successful retry removes the banner");
    A.showReconnectBanner(false);
    check(doc.getElementById("gbReconnectBanner") === null, "hiding an absent banner is safe");

    const init = src("assistant/modules/99_init.js");
    check(init.indexOf("A.showReconnectBanner(true)") !== -1,
        "the boot retry loop shows the banner while it retries");
    check(init.indexOf("A.showReconnectBanner(false)") !== -1,
        "the successful retry hides the banner");
}

/* ── Row 11: Dashboards list recovery ─────────────────────────────────── */

async function testDashboardsRecovery() {
    function boot(status, data) {
        const doc = createDocument();
        const grid = element(doc, "div", "dashboards-grid", doc.body);
        const state = { dashboards: [], filters: { search: "", category: "all" } };
        const requests = [];
        let nextStatus = status;
        const sandbox = baseSandbox(doc, {
            state,
            gbT(key, fallback) { return fallback === undefined ? key : fallback; },
            dashEscapeHtml(value) { return String(value == null ? "" : value); },
            formatRelativeTime() { return "now"; },
            fetch(url) {
                requests.push(url);
                if (nextStatus !== 200) return Promise.resolve({ ok: false, status: nextStatus });
                return Promise.resolve(response({ dashboards: data || [] }, true));
            },
        });
        run(sandbox, "dashboards/modules/02_list.js");
        return {
            doc, grid, state, requests, sandbox,
            recover() { nextStatus = 200; },
        };
    }

    const unavailable = boot(503, [{ id: "d1", name: "Sales", category: "Sales", updated_at: "" }]);
    await unavailable.sandbox.loadDashboards();
    await flush(6);
    const box = unavailable.grid.querySelector("#dashboards-service-error");
    check(!!box, "a 503 replaces the endless loading state with a named failure");
    check(!!box && box.getAttribute("role") === "status", "the dashboard failure is a live status region");
    check(!!box && box.getAttribute("aria-live") === "polite", "the dashboard failure is announced politely");
    check(!!box && /unavailable/i.test(box.textContent), "the dashboard failure says the service is unavailable");
    const retry = box && box.querySelector(".btn-primary");
    check(!!retry, "the unavailable state offers a retry");

    unavailable.recover();
    retry.click();
    await flush(8);
    check(unavailable.state.dashboards.length === 1, "retry reloads the dashboards");
    check(unavailable.grid.querySelectorAll(".dashboard-card").length === 1,
        "retry replaces the error with the dashboard card");
    check(unavailable.grid.querySelector("#dashboards-service-error") === null,
        "the error state is gone after a successful retry");

    const denied = boot(403);
    await denied.sandbox.loadDashboards();
    await flush(6);
    const deniedBox = denied.grid.querySelector("#dashboards-service-error");
    check(!!deniedBox && /do not have access/i.test(deniedBox.textContent),
        "a 403 names the access denial instead of a dead service");
    check(!!deniedBox && deniedBox.querySelector(".btn-primary") === null,
        "the denied state does not offer a pointless retry");

    const unauthorised = boot(401);
    await unauthorised.sandbox.loadDashboards();
    await flush(6);
    const unauthorisedBox = unauthorised.grid.querySelector("#dashboards-service-error");
    check(!!unauthorisedBox && /do not have access/i.test(unauthorisedBox.textContent),
        "a 401 also renders the denied state");
}

/* ── Row 11: Brazil fragment recovery ─────────────────────────────────── */

function testBrazilRecovery() {
    const doc = createDocument();
    const tabs = element(doc, "div", "tax-tabs", doc.body);
    const dashboardTab = element(doc, "button", "tab-dashboard", tabs, "active");
    dashboardTab.setAttribute("data-tab-trigger", "");
    dashboardTab.setAttribute("data-panel", "dashboard");
    dashboardTab.setAttribute("hx-get", "/suite/brazil/fragments/dashboard");
    const validatorsTab = element(doc, "button", "tab-validators", tabs);
    validatorsTab.setAttribute("data-tab-trigger", "");
    validatorsTab.setAttribute("data-panel", "validators");
    validatorsTab.setAttribute("hx-get", "/suite/brazil/fragments/validators");

    const main = element(doc, "div", "gb-brazil-content", doc.body);
    main.innerHTML = "<p>Loading…</p>";
    const validators = element(doc, "div", "gb-validators", doc.body);
    validators.hidden = true;

    const calls = [];
    const sandbox = baseSandbox(doc, {
        gbT(key, fallback) { return fallback === undefined ? key : fallback; },
        htmx: {
            ajax(method, url, options) { calls.push({ method, url, options }); },
        },
    });
    run(sandbox, "brazil/brazil.js");

    const dispatch = (type, target) => doc.body.dispatchEvent({
        type,
        target: doc.body,
        detail: { target },
        preventDefault() {},
        stopPropagation() {},
    });

    dispatch("htmx:responseError", main);
    const failure = main.querySelector(".gb-empty");
    check(!!failure, "a failed dashboard fragment clears the stale/loading body");
    check(!!failure && failure.getAttribute("role") === "status",
        "the tax failure is a live status region");
    check(!!failure && failure.getAttribute("aria-live") === "polite",
        "the tax failure is announced politely");
    check(!!failure && /did not answer/i.test(failure.textContent),
        "the failure names the tax service");
    check(!!failure && /Nothing was submitted/i.test(failure.textContent),
        "the failure states that nothing was submitted");
    const retry = failure && failure.querySelector(".gb-btn-primary");
    check(!!retry, "the tax failure offers a retry");

    retry.click();
    check(calls.length === 1, "retry re-issues one fragment request");
    check(calls[0] && calls[0].method === "GET" &&
        calls[0].url === "/suite/brazil/fragments/dashboard",
        "retry re-requests the active tab");
    check(calls[0] && calls[0].options && calls[0].options.target === "#gb-brazil-content" &&
        calls[0].options.swap === "innerHTML", "retry swaps the content region");

    dispatch("htmx:sendError", main);
    check(!!main.querySelector(".gb-empty"), "a send error shows the same recovery state");

    const other = element(doc, "div", "other-region", doc.body);
    other.innerHTML = "<p>untouched</p>";
    dispatch("htmx:responseError", other);
    check(other.textContent.indexOf("untouched") !== -1,
        "a failure outside the tax content does not rewrite it");
    check(!!main.querySelector(".gb-empty"),
        "the tax content keeps its own recovery state");

    /* Keyboard tab switching still resolves the retry target: the validators
       tab carries its own hx-get. */
    validatorsTab.click();
    dispatch("htmx:sendError", main);
    calls.length = 0;
    main.querySelector(".gb-btn-primary").click();
    check(calls[0] && calls[0].url === "/suite/brazil/fragments/validators",
        "retry follows the active tab after switching");
}

/* ── Row 11: launcher registration and eligibility ────────────────────── */

const LAUNCHERS = [
    {
        id: "assistant", file: "assistant/assistant-launcher.js",
        hxGet: "/suite/assistant/assistant.html", category: "ai",
    },
    {
        id: "biometry", file: "biometry/biometry-launcher.js",
        hxGet: "/suite/biometry/biometry.html", category: "business",
    },
    {
        id: "brazil", file: "brazil/brazil-launcher.js",
        hxGet: "/suite/brazil/brazil.html", category: "business",
    },
    {
        id: "dashboards", file: "dashboards/dashboards-launcher.js",
        hxGet: "/suite/dashboards/dashboards.html", category: "business",
    },
];

function launcherSandbox() {
    const doc = createDocument();
    const listeners = {};
    const timers = [];
    const local = {};
    const session = {};
    const sandbox = baseSandbox(doc, {
        location: { search: "", href: "" },
        URLSearchParams,
        localStorage: {
            getItem(key) { return Object.prototype.hasOwnProperty.call(local, key) ? local[key] : null; },
            setItem(key, value) { local[key] = String(value); },
            removeItem(key) { delete local[key]; },
        },
        sessionStorage: {
            getItem(key) { return Object.prototype.hasOwnProperty.call(session, key) ? session[key] : null; },
            setItem(key, value) { session[key] = String(value); },
            removeItem(key) { delete session[key]; },
        },
        fetch() { return new Promise(() => {}); },
        setTimeout(callback) { timers.push(callback); return timers.length; },
        addEventListener(type, handler) { (listeners[type] = listeners[type] || []).push(handler); },
        dispatchEvent(event) {
            (listeners[event.type] || []).slice().forEach((handler) => handler.call(sandbox, event));
            return true;
        },
        CustomEvent: class CustomEvent {
            constructor(type, init) { this.type = type; this.detail = init && init.detail; }
        },
        gbStoreGet() { return null; },
        gbT(key, fallback) { return fallback === undefined ? key : fallback; },
    });
    return {
        doc, sandbox, listeners, local,
        runTimers() { while (timers.length) timers.shift()(); },
        fire(type) { sandbox.dispatchEvent({ type, detail: {} }); },
    };
}

function liveEntries(boot, id) {
    return (boot.sandbox.APPS_REGISTRY || []).filter((app) => app && app.id === id);
}

function testLaunchers() {
    const boot = launcherSandbox();
    run(boot.sandbox, "js/window-manager/01_registry.js");
    run(boot.sandbox, "js/window-manager/01b_compat.js");
    const WM = boot.sandbox.__GBWindowManager;
    check(!!WM && typeof WM.refreshAppsCatalog === "function", "the shared window registry loads");

    /* The four surfaces are deliberately outside the shared catalog. */
    LAUNCHERS.forEach((launcher) => {
        check(!WM.APPS_REGISTRY.some((app) => app.id === launcher.id),
            launcher.id + " is not hard-coded in the shared registry");
    });

    /* At this point the live list does not exist yet (the catalog fetch has not
       resolved). The launchers must wait for it instead of creating a partial
       list of their own. */
    check(typeof boot.sandbox.APPS_REGISTRY === "undefined",
        "the live app list is still absent while the catalog loads");
    LAUNCHERS.forEach((launcher) => run(boot.sandbox, launcher.file));
    boot.runTimers();
    check(typeof boot.sandbox.APPS_REGISTRY === "undefined",
        "launchers wait for the registry instead of creating one");

    /* The catalog event publishes the list; each launcher registers once. */
    WM.refreshAppsCatalog();
    LAUNCHERS.forEach((launcher) => {
        const entries = liveEntries(boot, launcher.id);
        check(entries.length === 1, launcher.id + " registers exactly one launcher entry",
            "entries=" + entries.length);
        const entry = entries[0] || {};
        check(entry.hxGet === launcher.hxGet, launcher.id + " opens its own fragment", "hxGet=" + entry.hxGet);
        check(entry.category === launcher.category, launcher.id + " keeps its category");
        check(entry.preview === true && entry.launcher_visibility === "preview",
            launcher.id + " stays preview-gated");
        check(entry.enabled === true, launcher.id + " is enabled");
        check(typeof entry.icon === "string" && entry.icon.length > 0,
            launcher.id + " has an inline icon");
    });

    /* Repeated catalog events and a full registry rebuild must not duplicate
       or drop the entries. */
    boot.fire("gb-apps-catalog-loaded");
    boot.runTimers();
    LAUNCHERS.forEach((launcher) => {
        check(liveEntries(boot, launcher.id).length === 1,
            launcher.id + " survives an extra catalog event without duplicating");
    });
    WM.refreshAppsCatalog();
    LAUNCHERS.forEach((launcher) => {
        check(liveEntries(boot, launcher.id).length === 1,
            launcher.id + " is re-registered after a registry rebuild");
    });

    /* Role/registry eligibility. */
    const byId = (id) => liveEntries(boot, id)[0];
    LAUNCHERS.forEach((launcher) => {
        check(WM.isDiscoverableApp(byId(launcher.id)) === true,
            launcher.id + " is discoverable for a normal role");
    });
    const events = byId("events");
    const internalPreview = byId("preview");
    check(!!events, "the admin-only event stream is in the registry");
    check(WM.canSeeAdminApps() === false, "a normal role is not an administrator");
    check(WM.isDiscoverableApp(events) === false,
        "an admin-only surface is not discoverable for a normal role");
    check(WM.isDiscoverableApp(events, { admin: true }) === false,
        "opting in without the role still cannot see the admin surface");
    check(WM.isDiscoverableApp(internalPreview) === false,
        "an internal surface is never discoverable");

    boot.doc.body.classList.add("is-admin");
    check(WM.canSeeAdminApps() === true, "the administrator role is recognised from the shell");
    check(WM.isDiscoverableApp(events, { admin: true }) === true,
        "an administrator may discover the admin surface");
    boot.doc.body.classList.remove("is-admin");

    /* Start menu eligibility: preview mode and product registry gate the four
       launchers at render time, while internal surfaces stay hidden. */
    boot.sandbox.productConfig = {
        apps: ["chat", "lists", "assistant", "biometry", "brazil", "dashboards", "events", "preview", "minutes"],
    };
    boot.sandbox.GBPreviewMode = WM.GBPreviewMode;
    WM.defineMethods = function defineMethods(proto, methods) { Object.assign(proto, methods); };
    WM.WindowManager = function WindowManager() {};
    run(boot.sandbox, "js/window-manager/05_start_menu.js");
    const menu = Object.create(WM.WindowManager.prototype);
    menu.getRecentApps = function getRecentApps() { return []; };
    const tiles = () => menu._buildStartMenuHTML();
    const listed = (html, id) => html.indexOf('data-app-id="' + id + '"') !== -1;

    let html = tiles();
    LAUNCHERS.forEach((launcher) => {
        check(listed(html, launcher.id) === false,
            launcher.id + " is hidden while preview mode is off");
    });
    check(listed(html, "events") === false, "the admin surface is hidden from the start menu for a normal role");
    check(listed(html, "preview") === false, "the internal preview surface is hidden from the start menu");

    /* #3363 row 11 gap — preview entries need BOTH preview mode and the
     * product app registry. With preview mode off and no /api/product apps
     * list the start menu used to list the four preview launchers. */
    const productConfig = boot.sandbox.productConfig;
    delete boot.sandbox.productConfig;
    html = tiles();
    LAUNCHERS.forEach((launcher) => {
        check(listed(html, launcher.id) === false,
            launcher.id + " stays hidden with preview off and no product registry");
    });
    check(listed(html, "settings") === true,
        "core apps still list with no product registry");

    /* A missing registry is not permission: turning preview mode on without
     * an apps list must not reveal the preview launchers either. */
    boot.local["gb-preview-mode"] = "1";
    html = tiles();
    LAUNCHERS.forEach((launcher) => {
        check(listed(html, launcher.id) === false,
            launcher.id + " stays hidden with preview on but no product registry");
    });

    /* An empty `apps` array is equivalent to a missing registry. */
    boot.sandbox.productConfig = { apps: [] };
    html = tiles();
    LAUNCHERS.forEach((launcher) => {
        check(listed(html, launcher.id) === false,
            launcher.id + " stays hidden with an empty product registry");
    });

    boot.sandbox.productConfig = productConfig;

    boot.local["gb-preview-mode"] = "1";
    WM.refreshAppsCatalog();
    html = tiles();
    LAUNCHERS.forEach((launcher) => {
        check(listed(html, launcher.id) === true,
            launcher.id + " is listed once preview mode is on");
    });
    check(listed(html, "chat") === true, "an ordinary product app is still listed");
    check(listed(html, "events") === false, "preview mode does not reveal the admin surface");
    check(listed(html, "preview") === false, "preview mode does not reveal the internal surface");

    boot.doc.body.classList.add("is-admin");
    html = tiles();
    check(listed(html, "events") === true, "the administrator start menu lists the admin surface");
    check(listed(html, "preview") === false, "even an administrator does not get the internal surface");
}

/* ── runner ───────────────────────────────────────────────────────────── */

const tests = [
    ["Lists lifecycle", testLists],
    ["Templates forwarding", testTemplatesForward],
    ["Assistant recovery", testAssistantRecovery],
    ["Dashboards recovery", testDashboardsRecovery],
    ["Brazil recovery", testBrazilRecovery],
    ["Launchers", testLaunchers],
];

async function main() {
    for (const [label, test] of tests) {
        const before = failed;
        try {
            await test();
        } catch (error) {
            failed += 1;
            console.error("FAIL " + label + " threw\n  " + (error && error.stack ? error.stack : error));
        }
        if (failed === before) console.log("[ok] " + label);
    }
    console.log(passed + " passed, " + failed + " failed");
    if (failed) process.exitCode = 1;
}

main().catch((error) => {
    console.error(error && error.stack ? error.stack : error);
    process.exitCode = 1;
});
