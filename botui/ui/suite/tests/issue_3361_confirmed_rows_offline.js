"use strict";

/*
 * #3361 — runtime confirmation of three already-proven rows.
 *
 * The sibling issue_3361_offline.js pins these rows from the shipped source
 * text. This file loads the same shipped modules into the shared MiniNode DOM
 * and drives their event handlers and async paths:
 *
 *   Row 2  Vault masking (vault/modules/03_events.js:414-431, 01_state.js:205)
 *          closing the Vault window, closing another app, tab hide, minimize,
 *          and a reveal response that arrives after the secret was masked.
 *   Row 3  Plugin upload lifecycle (plugins/plugins-workflow.js:224-272)
 *          a 200 response that did not install, a missing signing key, and an
 *          accepted manifest committed from the server fragment.
 *   Row 6  POS tax and duplicate guard (pos/pos.js:15-30,50,328)
 *          the configured rate in tax/total and a double tap on confirm.
 *
 * No server, browser or network is used.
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

function register(document, id, tag) {
    const node = document.createElement(tag || "div");
    node.setAttribute("id", id);
    document.body.appendChild(node);
    return node;
}

/* ── Row 2: Vault masking ─────────────────────────────────────────────── */

function bootVault() {
    const document = createDocument();
    const root = document.createElement("div");
    root.className = "gb-app";
    root.setAttribute("data-gb-app", "vault");
    document.body.appendChild(root);

    const observers = [];
    const windowListeners = {};
    const cleared = [];
    const sandbox = {
        document,
        console: { log() {}, info() {}, warn() {}, error() {} },
        setTimeout() { return 50; },
        clearTimeout(id) { cleared.push(id); },
        MutationObserver: class {
            constructor(callback) { this.callback = callback; observers.push(this); }
            observe(target) { this.target = target; }
        },
        localStorage: { getItem() { return null; }, setItem() {} },
        Intl,
    };
    sandbox.window = sandbox;
    sandbox.addEventListener = (type, handler) => {
        (windowListeners[type] = windowListeners[type] || []).push(handler);
    };

    const context = vm.createContext(sandbox);
    vm.runInContext(src("vault/modules/01_state.js"), context, { filename: "vault/01_state.js" });
    vm.runInContext(src("vault/modules/03_events.js"), context, { filename: "vault/03_events.js" });

    let draws = 0;
    sandbox.Vault.renderList = function () {};
    sandbox.Vault.renderDrawer = function () { draws += 1; };
    sandbox.Vault.bind();

    return {
        vault: sandbox.Vault,
        document,
        root,
        observers,
        windowListeners,
        cleared,
        draws: () => draws,
    };
}

function showSecret(vault) {
    vault.state.selectedId = "item-1";
    vault.state.revealed = { itemId: "item-1", fields: { password: "s3cret" } };
}

function testVaultMasking() {
    const boot = bootVault();
    const vault = boot.vault;
    check(!!vault && typeof vault.clearReveal === "function", "vault modules expose clearReveal");

    /* Closing the Vault window drops the secret, cancels the hide timer and
     * invalidates a reveal that is still in flight. */
    showSecret(vault);
    vault.state.hideTimer = 42;
    const generation = vault.state.revealGeneration;
    boot.document.dispatchEvent({ type: "gb-window-close", detail: { id: "vault" } });
    check(vault.state.revealed === null, "closing the Vault window masks the revealed secret");
    check(vault.state.hideTimer === null, "closing the Vault window cancels the hide timer");
    check(boot.cleared.indexOf(42) !== -1, "the pending hide timer is cleared, not leaked");
    check(vault.state.revealGeneration === generation + 1, "closing invalidates an in-flight reveal");
    check(boot.draws() === 1, "the drawer is repainted once without the secret");

    /* A window id with the vault- prefix (for example a detail window) also
     * masks; a different application does not touch Vault state. */
    showSecret(vault);
    const beforeOther = vault.state.revealGeneration;
    boot.document.dispatchEvent({ type: "gb-window-close", detail: { id: "mail" } });
    check(vault.state.revealed !== null, "closing another app leaves the revealed secret in place");
    check(vault.state.revealGeneration === beforeOther, "another app's close does not bump the reveal generation");
    boot.document.dispatchEvent({ type: "gb-window-close", detail: { id: "vault-detail" } });
    check(vault.state.revealed === null, "a vault-prefixed window close also masks");

    /* Hiding the tab masks; returning to the tab does not re-reveal. */
    showSecret(vault);
    boot.document.hidden = true;
    boot.document.dispatchEvent({ type: "visibilitychange" });
    check(vault.state.revealed === null, "visibilitychange to hidden masks the secret");
    boot.document.hidden = false;
    boot.document.dispatchEvent({ type: "visibilitychange" });
    check(vault.state.revealed === null, "becoming visible again does not restore the secret");

    /* Minimize: the module observes host.hidden and host.style.display. */
    check(boot.observers.length === 1, "the app host is observed for minimize");
    showSecret(vault);
    vault.state.hideTimer = 77;
    boot.root.hidden = true;
    boot.observers[0].callback();
    check(vault.state.revealed === null, "minimizing the window masks the secret");
    check(vault.state.hideTimer === null, "minimizing cancels the hide timer");
    check(boot.cleared.indexOf(77) !== -1, "the minimize timer is cleared");
    check(vault.state.selectedId === "item-1", "metadata selection survives while the secret is masked");

    showSecret(vault);
    boot.root.hidden = false;
    boot.root.style.display = "none";
    boot.observers[0].callback();
    check(vault.state.revealed === null, "display:none on the host also masks");

    /* pagehide (tab unload) is wired to the same mask. */
    showSecret(vault);
    check((boot.windowListeners.pagehide || []).length === 1, "pagehide is watched");
    boot.windowListeners.pagehide[0]();
    check(vault.state.revealed === null, "pagehide masks the secret");
}

async function testVaultStaleReveal() {
    const boot = bootVault();
    const vault = boot.vault;
    vault.state.selectedId = "item-1";
    vault.state.stepUp = { token: "step-up-token", expiresAt: Date.now() + 120000 };

    const item = { id: "item-1", can_reveal: true, secret_present: true };
    let settle = null;
    let requests = 0;
    vault.reveal = function (id, token) {
        requests += 1;
        check(id === "item-1", "the reveal request targets the selected item");
        check(token === "step-up-token", "the reveal request carries the step-up token");
        return new Promise((resolve) => { settle = resolve; });
    };

    const pending = vault.revealItem(item);
    await flush(8);
    check(requests === 1, "a reveal request is issued");
    check(vault.state.revealed === null, "nothing is revealed before the response");

    boot.document.dispatchEvent({ type: "gb-window-close", detail: { id: "vault" } });
    const generation = vault.state.revealGeneration;
    check(vault.state.selectedId === "item-1", "the selection is still on the item that was being revealed");

    settle({ fields: { password: "too-late" }, version: 2 });
    await pending;
    await flush(4);

    check(vault.state.revealed === null, "a reveal response that arrives after masking is ignored");
    check(vault.state.revealGeneration === generation, "rejecting the stale response did not mask again");
    check(vault.state.hideTimer === null, "the stale response did not arm a hide timer");
}

/* ── Row 3: plugin upload lifecycle ───────────────────────────────────── */

function bootPlugins(settings) {
    const options = settings || {};
    const document = createDocument();

    /* parseListHtml parses the server fragment through a <template>'s
     * content DocumentFragment; MiniNode parses into the node itself, so the
     * fragment view is the template node. */
    const baseCreate = document.createElement.bind(document);
    document.createElement = function (tag) {
        const node = baseCreate(tag);
        if (String(tag).toLowerCase() === "template") {
            Object.defineProperty(node, "content", { configurable: true, get() { return this; } });
            Object.defineProperty(node, "firstElementChild", {
                configurable: true,
                get() { return this.children.filter((child) => child.nodeType === 1)[0] || null; },
            });
        }
        return node;
    };

    const list = register(document, "plugin-list", "div");
    if (options.signing) list.setAttribute("data-signing", options.signing);
    list.setAttribute("data-support", options.support || "supported");
    const upload = register(document, "pluginUploadBtn", "button");
    const input = register(document, "fileInput", "input");
    const status = register(document, "plugins-status", "div");
    const preview = register(document, "plugin-preview", "div");
    preview.hidden = true;
    register(document, "plugin-preview-body", "div");
    const install = baseCreate("button");
    install.setAttribute("data-plugin-preview-install", "");
    preview.appendChild(install);

    const calls = [];
    class FormData {
        constructor() { this.entries = []; }
        append(name, value) { this.entries.push([name, value]); }
    }
    class FileReader {
        constructor() { this.result = ""; this.onload = null; this.onerror = null; }
        readAsText(file) {
            this.result = String((file && file.text) || "");
            if (this.onload) this.onload();
        }
    }

    const sandbox = {
        document,
        console: { log() {}, info() {}, warn() {}, error() {} },
        setTimeout() { return 0; },
        FormData,
        FileReader,
        htmx: null,
        gbT: t,
        fetch(url, request) {
            calls.push({ url, options: request || {} });
            if (typeof options.respond === "function") return options.respond(url, request || {});
            return Promise.resolve({ ok: true, status: 200, text: async () => "" });
        },
    };
    sandbox.window = sandbox;

    vm.runInContext(src("plugins/plugins-workflow.js"), vm.createContext(sandbox), {
        filename: "plugins/plugins-workflow.js",
    });

    return { document, list, upload, input, status, preview, install, calls, FormData };
}

const MANIFEST = { name: "acme", version: "1.2.3", description: "Acme", functions: [], permissions: [] };

function chooseFile(boot, file) {
    boot.input.files = [file];
    boot.input.dispatchEvent({ type: "change" });
}

function testPluginSigningGate() {
    const missing = bootPlugins({ signing: "missing" });
    check(missing.upload.disabled === true, "a missing signing key disables the upload button");
    check(missing.upload.getAttribute("aria-disabled") === "true", "the blocked upload is announced to assistive tech");
    check(/signing/i.test(String(missing.upload.title || "")), "the disabled upload explains the missing signing key");
    check(missing.install.disabled === true, "the preview install action is disabled too");
    check(String(missing.upload.title || "").length > 0, "the missing-signing warning is present");

    chooseFile(missing, { name: "acme.json", text: JSON.stringify(MANIFEST) });
    check(missing.calls.length === 0, "a file is never uploaded without a signing key");
    const missingAlert = missing.status.querySelector(".alert-error");
    check(!!missingAlert, "refusing the upload renders a typed error");
    check(/signing is not configured/i.test(missing.status.textContent), "the refusal names the missing signing configuration");
    check(missing.input.value === "", "the refused file input is cleared");
    check(missing.upload.disabled === true, "the upload stays disabled after the refusal");

    const configured = bootPlugins({ signing: "configured" });
    check(configured.upload.disabled === false, "a configured signing key enables the upload button");
    check(configured.upload.getAttribute("aria-disabled") === "false", "the enabled upload is exposed to assistive tech");
    check(!configured.upload.hasAttribute("title"), "the missing-signing warning title is removed");
}

async function testPluginRejectedUpload() {
    const deniedHtml =
        '<div id="plugin-list" data-signing="configured" data-support="supported" data-plugin-upload="denied">' +
        '<div class="alert alert-error" role="alert">Manifest signature rejected</div></div>';
    const boot = bootPlugins({
        signing: "configured",
        respond: () => Promise.resolve({
            ok: true,
            status: 200,
            text: async () => deniedHtml,
        }),
    });

    const file = { name: "acme.json", text: JSON.stringify(MANIFEST) };
    chooseFile(boot, file);
    check(boot.preview.hidden === false, "a valid manifest opens the preview");
    check(boot.install.disabled === false, "the preview offers install before the upload");

    boot.install.click();
    await flush(10);

    check(boot.calls.length === 1, "one upload request is made");
    check(boot.calls[0].url === "/api/ui/plugins/upload", "the upload uses the signed route");
    check(boot.calls[0].options.method === "POST", "the upload is a POST");
    const body = boot.calls[0].options.body;
    check(body instanceof boot.FormData, "the upload body is FormData");
    check(body && body.entries.length === 1 && body.entries[0][0] === "manifest" &&
        body.entries[0][1] === file, "the manifest file travels in FormData");
    check(boot.calls[0].options.credentials === "same-origin", "the upload stays same-origin");

    /* The server answered 200 but its fragment says the manifest was denied. */
    const alert = boot.status.querySelector(".alert-error");
    check(!!alert, "a 200 that did not install renders a typed alert-error");
    check(!!alert && alert.getAttribute("role") === "alert", "the rejection is a live alert");
    check(/did not accept/i.test(boot.status.textContent), "the rejection says the manifest was not accepted");
    check(/Nothing was installed/i.test(boot.status.textContent), "the rejection states nothing was installed");
    check(boot.document.getElementById("plugin-list") === boot.list, "a rejected upload keeps the installed list");
    check(boot.preview.hidden === false, "a rejected upload keeps the preview open for a retry");
    check(boot.install.disabled === false, "the install action can be retried after a rejection");
}

async function testPluginAcceptedUpload() {
    const installedHtml =
        '<div id="plugin-list" data-signing="configured" data-support="supported" data-plugin-upload="installed">' +
        '<div class="plugin-card" data-plugin-name="acme" data-plugin-version="1.2.3" data-plugin-status="disabled">' +
        '<span class="plugin-name">Acme</span></div></div>';
    const boot = bootPlugins({
        signing: "configured",
        respond: () => Promise.resolve({
            ok: true,
            status: 200,
            text: async () => installedHtml,
        }),
    });

    const file = { name: "acme.json", text: JSON.stringify(MANIFEST) };
    chooseFile(boot, file);
    boot.install.click();
    await flush(10);

    check(boot.calls.length === 1, "one signed upload is made");
    const body = boot.calls[0].options.body;
    check(body instanceof boot.FormData && body.entries[0][1] === file,
        "the accepted upload sends the selected manifest");

    const replaced = boot.document.getElementById("plugin-list");
    check(!!replaced && replaced !== boot.list, "an accepted install commits the server fragment");
    check(replaced && replaced.getAttribute("data-plugin-upload") === "installed",
        "the committed list carries the installed marker");
    check(!!(replaced && replaced.querySelector('.plugin-card[data-plugin-name="acme"]')),
        "the accepted plugin card persists in the document");
    check(!!(replaced && replaced.querySelector('.plugin-card[data-plugin-version="1.2.3"]')),
        "the installed version persists in the document");
    const success = boot.status.querySelector(".alert-success");
    check(!!success, "an accepted install renders a success status");
    check(/installed/i.test(boot.status.textContent), "the success status confirms installation");
    check(boot.preview.hidden === true, "the preview closes after a successful install");
}

/* ── Row 6: POS tax and duplicate confirmation ────────────────────────── */

function bootPos(settings) {
    const options = settings || {};
    const document = createDocument();
    const root = document.createElement("div");
    root.setAttribute("data-gb-app", "pos");
    if (options.rate !== undefined) root.setAttribute("data-tax-rate", String(options.rate));
    document.body.appendChild(root);

    ["posSearch", "posTaxRate", "pos-grid", "pos-categories", "cart-items", "cart-count",
        "cart-subtotal", "cart-tax", "cart-total", "pos-confirm", "pos-live-status"].forEach((id) => {
        const tag = id === "posSearch" || id === "posTaxRate" ? "input" : id === "pos-confirm" ? "button" : "div";
        register(document, id, tag);
    });
    const taxLabel = document.createElement("span");
    taxLabel.setAttribute("data-i18n", "pos-tax");
    document.body.appendChild(taxLabel);

    const calls = [];
    let settleOrder = null;
    const sandbox = {
        document,
        console: { log() {}, info() {}, warn() {}, error() {} },
        localStorage: {
            getItem(name) {
                if (name !== "gb-pos-tax-rate") return null;
                return options.stored === undefined ? null : String(options.stored);
            },
            setItem() {},
        },
        setTimeout(callback) { if (typeof callback === "function") callback(); return 0; },
        clearTimeout() {},
        Intl,
        fetch(url, request) {
            const config = request || {};
            calls.push({ url, method: config.method || "GET", body: config.body, options: config });
            if (/\/api\/pos\/products$/.test(url)) {
                return Promise.resolve({
                    ok: true,
                    json: async () => (options.products || [
                        { id: "p1", name: "Cafe", price: 10, stock: 5, category: "food" },
                    ]),
                });
            }
            if (/\/api\/pos\/orders$/.test(url) && (config.method || "GET") === "POST") {
                if (options.deferOrders) {
                    return new Promise((resolve) => {
                        settleOrder = () => resolve({ ok: true, json: async () => ({ id: "ord-1" }) });
                    });
                }
                return Promise.resolve({ ok: true, json: async () => ({ id: "ord-1" }) });
            }
            return Promise.resolve({ ok: true, json: async () => [] });
        },
    };
    sandbox.window = sandbox;
    sandbox.gbT = t;

    vm.runInContext(src("pos/pos.js"), vm.createContext(sandbox), { filename: "pos/pos.js" });

    return {
        app: sandbox.PosApp,
        document,
        calls,
        taxLabel,
        settle() {
            const settle = settleOrder;
            settleOrder = null;
            if (settle) settle();
        },
    };
}

async function testPosTaxAndDoubleTap() {
    const boot = bootPos({ rate: 7.5, stored: "5", deferOrders: true });
    await flush(10);
    const app = boot.app;

    check(!!app && app.state.catalogState === "ready", "the POS catalog loads from the API");
    check(app.state.taxRate === 7.5, "the configured fragment rate wins over the stored default");
    check(app.taxCents(1000) === 75, "taxCents uses the configured 7.5% rate");
    check(boot.taxLabel.textContent === "Tax (7.5%)", "the tax label names the configured rate");

    app.addToCart("p1");
    check(app.state.cart.length === 1 && app.cartSubtotalCents() === 1000,
        "one product produces a $10.00 subtotal");
    check(boot.document.getElementById("cart-tax").textContent.indexOf("0.75") !== -1,
        "the cart tax row shows $0.75");
    check(boot.document.getElementById("cart-total").textContent.indexOf("10.75") !== -1,
        "the cart total row shows $10.75");

    const order = app.buildOrder();
    check(order.tax === 0.75, "the order payload carries the configured tax");
    check(order.total === 10.75, "the order payload total includes the configured tax");
    check(order.subtotal === 10, "the order payload keeps the untaxed subtotal");

    /* Two taps in the same turn: the first sets submitting before yielding, so
     * the second returns before it can build or post another order. */
    const first = app.confirmOrder();
    const second = app.confirmOrder();
    await flush(6);

    const posts = () => boot.calls.filter((call) =>
        /\/api\/pos\/orders$/.test(call.url) && call.method === "POST");
    check(posts().length === 1, "a double tap posts exactly one order");
    check(app.state.submitting === true, "the first confirmation is still in flight while the second tap is ignored");
    check(second && typeof second.then === "function", "the ignored second tap resolves instead of throwing");

    boot.settle();
    await Promise.all([first, second]);
    await flush(10);

    check(posts().length === 1, "the double tap still produced one order after the response");
    check(app.state.cart.length === 0, "the recorded sale clears the cart");
    check(app.state.receiptFor === "ord-1", "the recorded order is marked as the receipt");
}

/* ── runner ───────────────────────────────────────────────────────────── */

function testPluginFailsClosedBeforeFragment() {
    // The shipped page boots before the HTMX `load` fragment supplies
    // data-signing, so an absent attribute must not enable the button.
    const boot = bootPlugins({});
    check(boot.upload.disabled === true,
        "the upload button fails closed before the list fragment arrives");
    check(boot.upload.getAttribute("aria-disabled") === "true",
        "the pre-fragment state is announced as disabled");

    boot.list.setAttribute("data-signing", "configured");
    boot.document.body.dispatchEvent({ type: "htmx:afterSwap" });
    check(boot.upload.disabled === false, "a configured server fragment enables upload");
    check(boot.upload.getAttribute("aria-disabled") === "false",
        "the enabled state is announced");

    boot.list.setAttribute("data-signing", "missing");
    boot.document.body.dispatchEvent({ type: "htmx:afterSwap" });
    check(boot.upload.disabled === true, "a missing key disables upload again");

    const html = src("plugins/plugins.html");
    check(/id="plugin-list"[^>]*hx-swap="outerHTML"/.test(html),
        "the initial list swaps outerHTML so data-signing reaches the outer element");
}

const tests = [
    ["Vault masking", testVaultMasking],
    ["Vault stale reveal", testVaultStaleReveal],
    ["Plugin fails closed", testPluginFailsClosedBeforeFragment],
    ["Plugin signing gate", testPluginSigningGate],
    ["Plugin rejected upload", testPluginRejectedUpload],
    ["Plugin accepted upload", testPluginAcceptedUpload],
    ["POS tax and double tap", testPosTaxAndDoubleTap],
];

async function main() {
    for (const [label, test] of tests) {
        try {
            await test();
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
