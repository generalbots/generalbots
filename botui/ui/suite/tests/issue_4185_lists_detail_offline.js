"use strict";

/*
 * #4185 — Lists: clicking a card opens an inline detail panel below the grid,
 * detail renders formatted list content, edit saves and refreshes the selected
 * detail, feedback appears for delete/import, and keyboard + members modal keep
 * working.
 *
 * Offline only: the shipped modules run in the shared MiniNode DOM.
 * Run: node botui/ui/suite/tests/issue_4185_lists_detail_offline.js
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

function src(relative) {
    return fs.readFileSync(path.join(SUITE, relative), "utf8");
}

function flush(rounds) {
    let chain = Promise.resolve();
    for (let i = 0; i < (rounds || 12); i += 1) chain = chain.then(() => Promise.resolve());
    return chain;
}
function response(body, ok, status) {
    return { ok: ok !== false, status: status || 200, json: async () => body,
        text: async () => (typeof body === "string" ? body : JSON.stringify(body)) };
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

function run(sandbox, relative) {
    vm.runInContext(src(relative), sandbox, { filename: relative });
}

function buildListsDom(doc) {
    const root = element(doc, "div", "lists-app", doc.body);
    const tabs = element(doc, "nav", null, root, "xrm-tabs");
    ["all", "static", "dynamic"].forEach((view) => {
        const tab = element(doc, "button", null, tabs, "xrm-tab" + (view === "all" ? " active" : ""));
        tab.setAttribute("data-view", view);
    });
    const grid = element(doc, "div", "listsList", root);
    const detail = element(doc, "section", "lists-detail", root, "lists-detail");
    detail.hidden = true;
    detail.setAttribute("aria-live", "polite");

    const listModal = element(doc, "div", "list-modal", root);
    listModal.style.display = "none";
    element(doc, "h2", "list-modal-title", listModal).textContent = "Create List";
    const form = element(doc, "form", "list-form", listModal);
    const idInput = element(doc, "input", "list-form-id", form);
    idInput.setAttribute("name", "id");
    const nameInput = element(doc, "input", "list-form-name", form);
    nameInput.setAttribute("name", "name");
    const typeSelect = element(doc, "select", "list-form-type", form);
    typeSelect.setAttribute("name", "list_type");
    typeSelect.value = "static";
    const queryGroup = element(doc, "div", "query-group", form);
    queryGroup.style.display = "none";
    const query = element(doc, "textarea", "list-form-query", queryGroup);
    query.setAttribute("name", "query_text");
    const segmentJson = element(doc, "input", "list-form-segment-json", queryGroup);
    segmentJson.setAttribute("name", "segment_json");
    segmentJson.setAttribute("type", "hidden");
    const summary = element(doc, "span", "lists-segment-summary", queryGroup, "lists-segment-summary");
    summary.textContent = "No structured segment yet.";
    const status = element(doc, "p", "list-form-status", form, "lists-form-status");
    status.setAttribute("role", "status");
    element(doc, "button", "list-form-submit", form, "btn-primary").textContent = "Create List";
    form.reset = function reset() {
        ["list-form-id", "list-form-name", "list-form-query", "list-form-segment-json"].forEach((id) => {
            const node = doc.getElementById(id);
            if (node) node.value = "";
        });
    };

    const membersModal = element(doc, "div", "members-modal", root);
    membersModal.style.display = "none";
    const membersTitle = element(doc, "h2", "members-modal-title", membersModal);
    membersTitle.textContent = "List Members";
    const membersContent = element(doc, "div", "members-content", membersModal);

    const deleteModal = element(doc, "div", "delete-modal", root);
    deleteModal.style.display = "none";
    element(doc, "span", "delete-list-name", deleteModal);
    element(doc, "p", "delete-modal-status", deleteModal, "lists-form-status");
    element(doc, "button", "btn-confirm-delete", deleteModal).textContent = "Delete List";

    const importModal = element(doc, "div", "import-modal", root);
    importModal.style.display = "none";
    const target = element(doc, "select", "import-target-list", importModal);
    const file = element(doc, "input", "import-csv-file", importModal);
    file.setAttribute("type", "file");
    const preview = element(doc, "div", "import-preview", importModal);
    preview.setAttribute("role", "region");

    return { root, grid, detail, tabs, form, listModal, importModal, target, file, membersModal, membersContent, deleteModal };
}

function listsState(lists) {
    return {
        lists: lists.map((item) => Object.assign({}, item)),
        members: {
            l1: [
                { id: "c1", name: "Alice", email: "alice@example.com", subscribed: true },
                { id: "c2", name: "Bob", email: "bob@example.com", subscribed: false },
            ],
            l2: [],
        },
        calls: [],
        puts: [],
        posts: [],
        deletes: [],
        created: [],
        toasts: [],
        getLists: 0,
    };
}

function findList(state, id) {
    return state.lists.filter((item) => String(item.id) === String(id))[0] || null;
}

function listsFetch(state) {
    return function fetch(url, opts) {
        const method = (opts && opts.method) || "GET";
        const body = opts && opts.body ? JSON.parse(opts.body) : null;
        state.calls.push({ url, method, body });
        if (url === "/api/xrm/lists" && method === "GET") {
            state.getLists += 1;
            return Promise.resolve(response(state.lists.map((item) => Object.assign({}, item))));
        }
        if (url === "/api/xrm/lists" && method === "POST") {
            state.created.push(body);
            const created = Object.assign({ id: "l3", member_count: 0, updated_at: "2026-12-16T12:00:00Z" }, body);
            state.lists.push(created);
            return Promise.resolve(response(created));
        }
        const listMatch = /^\/api\/xrm\/lists\/([^/]+)$/.exec(url);
        if (listMatch && method === "PUT") {
            const id = decodeURIComponent(listMatch[1]);
            const current = findList(state, id);
            state.puts.push({ id, body: body });
            if (!current) return Promise.resolve(response("List not found", false, 404));
            Object.assign(current, {
                name: body.name,
                list_type: body.list_type,
                query_text: body.query_text || "",
                updated_at: "2026-12-16T13:00:00Z",
            });
            return Promise.resolve(response(Object.assign({}, current)));
        }
        if (listMatch && method === "DELETE") {
            const id = decodeURIComponent(listMatch[1]);
            state.deletes.push(id);
            state.lists = state.lists.filter((item) => String(item.id) !== id);
            return Promise.resolve(response({ status: "deleted" }));
        }
        const membersMatch = /^\/api\/xrm\/lists\/([^/]+)\/members$/.exec(url);
        if (membersMatch) {
            const id = decodeURIComponent(membersMatch[1]);
            if (method === "GET") {
                const members = (state.members[id] || []).slice();
                return Promise.resolve(response({ members, unique_count: members.length }));
            }
            if (method === "POST") {
                state.posts.push({ id, body });
                if (!state.members[id]) state.members[id] = [];
                state.members[id].push({
                    id: "c-" + (state.members[id].length + 1),
                    name: body.name || "",
                    email: body.email || "",
                    subscribed: true,
                });
                return Promise.resolve(response({ contact_id: "c-new", added: true, unique_count: state.members[id].length }));
            }
        }
        return Promise.resolve(response([], true));
    };
}

function createListsRuntime(doc, state) {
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
        gbT(key, fallback, params) {
            let text = fallback === undefined ? key : fallback;
            if (params) {
                Object.keys(params).forEach((name) => {
                    text = String(text).split("{" + name + "}").join(String(params[name]));
                });
            }
            return text;
        },
    });
    return sandbox;
}

function submitForm(form) {
    form.dispatchEvent({
        type: "submit", target: form,
        preventDefault() { this.defaultPrevented = true; }, stopPropagation() { this._stopped = true; },
    });
}

function cardByText(grid, text) {
    return grid.querySelectorAll(".list-card").filter((card) => card.textContent.indexOf(text) !== -1)[0] || null;
}
function detailAction(detail, action) { return detail.querySelector('[data-detail-action="' + action + '"]'); }

async function testListsDetail() {
    const doc = createDocument();
    const state = listsState([
        { id: "l1", name: "Alpha", list_type: "static", member_count: 2, description: "VIP customers", updated_at: "2026-12-16T10:00:00Z" },
        { id: "l2", name: "Beta", list_type: "dynamic", member_count: 5, query_text: "status = 'active'", updated_at: "2026-12-16T11:00:00Z" },
    ]);
    let dom = buildListsDom(doc);
    const sandbox = createListsRuntime(doc, state);
    run(sandbox, "lists/lists.js");
    run(sandbox, "lists/modules/06b_members_fallback.js");
    run(sandbox, "lists/modules/10_lists_detail.js");
    await flush();

    check(state.getLists === 1, "boot loads the lists once");
    check(dom.grid.querySelectorAll(".list-card").length === 2, "boot renders both list cards");
    check(dom.detail.hidden === true, "the detail panel starts hidden until a card is clicked");

    /* Click -> detail renders and card shows the selected state. */
    const alphaCard = cardByText(dom.grid, "Alpha");
    check(!!alphaCard, "the Alpha card is rendered");
    alphaCard.click();
    check(dom.detail.hidden === false, "clicking a card opens the detail panel below the grid");
    const alphaHtml = dom.detail.textContent;
    check(alphaHtml.indexOf("Alpha") !== -1, "the detail panel renders the selected list name");
    check(alphaHtml.indexOf("2 members") !== -1, "the detail panel formats the member count");
    check(alphaHtml.indexOf("VIP customers") !== -1, "the detail panel renders the description");
    check(alphaHtml.indexOf("Manual membership") !== -1, "a static list explains its manual membership rule");
    check(alphaCard.classList.contains("is-selected"), "the clicked card gets the selected class");
    check(alphaCard.getAttribute("aria-pressed") === "true", "the clicked card exposes aria-pressed=true");
    check(dom.detail.parentNode === dom.root, "the detail panel stays inside the Lists workspace");
    check(dom.grid.querySelectorAll(".list-card").length === 2, "opening a detail keeps the rest of the workspace");

    /* Keyboard Enter selects another card and updates the content below. */
    const betaCard = cardByText(dom.grid, "Beta");
    betaCard.dispatchEvent({
        type: "keydown", key: "Enter", target: betaCard,
        preventDefault() { this.defaultPrevented = true; },
        stopPropagation() {},
    });
    check(dom.detail.textContent.indexOf("Beta") !== -1, "keyboard selection updates the detail panel");
    check(dom.detail.textContent.indexOf("Dynamic") !== -1, "the detail panel shows the dynamic type label");
    check(dom.detail.textContent.indexOf("5 members") !== -1, "the detail count updates with the selection");
    check(dom.detail.textContent.indexOf("status = 'active'") !== -1, "the detail panel renders the list query rule");
    check(!alphaCard.classList.contains("is-selected"), "the previous card loses the selected class");
    check(betaCard.classList.contains("is-selected"), "the keyboard-selected card gets the selected class");

    /* Edit from detail -> modal -> save refreshes the list and detail. */
    const editBtn = detailAction(dom.detail, "edit");
    check(!!editBtn, "the detail panel offers an Edit action");
    editBtn.click();
    check(dom.listModal.style.display === "flex", "Edit opens the editor modal");
    check(doc.getElementById("list-form-name").value === "Beta", "the editor is prefilled with the selected list");
    check(doc.getElementById("list-form-type").value === "dynamic", "the editor is prefilled with the selected list type");
    check(doc.getElementById("query-group").style.display === "block", "dynamic lists show the query group when editing");
    doc.getElementById("list-form-name").value = "Beta Updated";
    doc.getElementById("list-form-type").value = "static";
    dom.form.dispatchEvent({
        type: "change", target: doc.getElementById("list-form-type"),
        preventDefault() {}, stopPropagation() {},
    });
    check(doc.getElementById("query-group").style.display === "none", "changing the type to static hides the query group");
    doc.getElementById("list-form-type").value = "dynamic";
    doc.getElementById("list-form-query").value = "country = 'US'";
    submitForm(dom.form);
    await flush();
    check(state.puts.length === 1, "edit sends one PUT update");
    check(state.puts[0] && state.puts[0].id === "l2", "the update targets the selected list id");
    check(state.puts[0] && state.puts[0].body.name === "Beta Updated", "the update sends the edited name");
    check(state.puts[0] && state.puts[0].body.list_type === "dynamic", "the update sends the selected list type");
    check(state.puts[0] && state.puts[0].body.query_text === "country = 'US'", "the update sends the query text");
    check(dom.listModal.style.display === "none", "saving closes the editor modal");
    check(state.toasts.some((item) => /List saved/.test(item.message)), "saving reports success feedback");
    check(dom.detail.textContent.indexOf("Beta Updated") !== -1, "the detail panel refreshes with the saved name");
    check(dom.detail.textContent.indexOf("country = 'US'") !== -1, "the detail panel refreshes with the saved rule");
    check(cardByText(dom.grid, "Beta Updated") !== null, "the grid card refreshes after saving");

    /* Empty-name validation gives inline feedback and does not POST/PUT. */
    sandbox.showListModal();
    doc.getElementById("list-form-name").value = "";
    submitForm(dom.form);
    await flush(4);
    check(state.puts.length === 1 && state.created.length === 0, "an empty list name does not submit");
    check(doc.getElementById("list-form-status").textContent.indexOf("Enter a name") !== -1,
        "an empty name shows inline save feedback");
    doc.getElementById("list-modal").style.display = "none";

    /* The members modal still opens from the detail panel and reads object payloads. */
    cardByText(dom.grid, "Alpha").click();
    const membersBtn = detailAction(dom.detail, "members");
    check(!!membersBtn, "the detail panel offers a Members action");
    membersBtn.click();
    await flush();
    check(dom.membersModal.style.display === "flex", "Members opens the members modal");
    check(dom.membersContent.textContent.indexOf("Alice") !== -1, "the modal renders members from { members }");
    check(dom.membersContent.textContent.indexOf("Bob") !== -1, "the modal renders every member row");
    sandbox.hideMembersModal();
    check(dom.membersModal.style.display === "none", "Members closes cleanly");

    /* Import feedback: missing file is explained, valid CSV posts rows and reports. */
    sandbox.importLists();
    check(dom.importModal.style.display === "flex", "Import opens its modal");
    check(dom.target.querySelectorAll("option").length === 2, "Import offers both lists");
    dom.target.value = "l1";
    dom.file.files = [];
    sandbox.processImport();
    check(state.posts.length === 0, "Import without a file sends nothing");
    check(state.toasts.some((item) => /Choose a CSV file/.test(item.message)), "Import without a file explains the problem");
    state.toasts.length = 0;
    dom.file.files = [{
        name: "people.csv",
        text: "Name,Email\nAna,ana@example.com\nBob,bob@example.com",
    }];
    sandbox.processImport();
    await flush();
    check(state.posts.length === 2, "Import posts every CSV row");
    check(dom.importModal.style.display === "none", "Import closes its modal after running");
    check(state.toasts.some((item) => /Imported 2/.test(item.message)), "Import reports success feedback");

    /* Delete from the detail panel removes the list and hides the stale detail. */
    cardByText(dom.grid, "Alpha").click();
    check(dom.detail.textContent.indexOf("Alpha") !== -1, "selecting Alpha again refreshes its detail");
    const deleteBtn = detailAction(dom.detail, "delete");
    check(!!deleteBtn, "the detail panel offers a Delete action");
    deleteBtn.click();
    check(dom.deleteModal.style.display === "flex", "Delete opens the confirmation modal");
    doc.getElementById("btn-confirm-delete").click();
    await flush();
    check(state.deletes.length === 1 && state.deletes[0] === "l1", "Delete sends one DELETE for the selected list");
    check(dom.deleteModal.style.display === "none", "Delete closes the confirmation modal");
    check(state.toasts.some((item) => /List deleted/.test(item.message)), "Delete reports success feedback");
    check(dom.detail.hidden === true, "the detail panel hides after deleting its list");
    check(cardByText(dom.grid, "Alpha") === null, "the deleted card is removed from the grid");
}

function testStaticGuards() {
    const html = src("lists/lists.html");
    const detail = src("lists/modules/10_lists_detail.js");
    const css = src("lists/lists-membership.css");
    const js = src("lists/lists.js");
    check(html.indexOf('id="lists-detail"') !== -1, "lists.html ships the detail panel region");
    check(html.indexOf('id="list-form-status"') !== -1, "lists.html ships an inline form status region");
    check(html.indexOf('aria-modal="true"') !== -1, "list modals declare dialog semantics");
    check(html.indexOf("modules/10_lists_detail.js") !== -1, "lists.html loads the detail module");
    check(html.indexOf("modules/06b_members_fallback.js") !== -1, "lists.html loads the members fallback before membership");
    check(detail.indexOf("describeRule") !== -1 && detail.indexOf("data-detail-action") !== -1,
        "the detail module renders the rule and actions");
    check(css.indexOf(".lists-detail") !== -1 && /@media \(max-width: 720px\)/.test(css),
        "the detail panel has responsive styles");
    check(css.indexOf(".list-card.is-selected") !== -1, "the selected card has a visible state");
    check(js.indexOf("list-form-status") !== -1 && js.indexOf("lists-import-complete") !== -1,
        "lists.js wires inline form and import feedback");
    const en = fs.readFileSync(path.resolve(SUITE, "../../../botlib/locales/en/suite-apps-extra.ftl"), "utf8");
    ["lists-detail-title", "lists-create-title", "lists-edit-title", "lists-save-changes",
        "lists-rule-label", "lists-member-count"].forEach((key) => {
        check(en.indexOf("\n" + key + " = ") !== -1, "the English catalog defines " + key);
    });
}

async function main() {
    await testListsDetail();
    testStaticGuards();
    console.log(passed + " passed, " + failed + " failed");
    if (failed) process.exitCode = 1;
}

main().catch((error) => {
    console.error(error && error.stack ? error.stack : error);
    process.exitCode = 1;
});
