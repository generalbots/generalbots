#!/usr/bin/env node
"use strict";

/*
 * #4146 — people/email inputs complete a partial name or local part with the
 * organization domain. This regression runs the shipped helper and the real
 * Mail chip module (plus the suggestion listbox) offline:
 *   1. the domain comes from config, a data attribute, the product manifest or
 *      the mailbox directory — never a hardcoded single domain;
 *   2. Enter on a bare local part (`eric`, `eric@`) commits `eric@<domain>`;
 *   3. a display-name token expands only its address part;
 *   4. Enter on an exact/unambiguous suggestion picks it, an ambiguous prefix
 *      leaves the list open, and full addresses are never rewritten;
 *   5. a missing domain is an explicit error, not a silently invalid address;
 *   6. the new status string exists in all ten locale catalogs.
 *
 * Run: node botui/ui/suite/tests/issue_4146_people_address_offline.js
 */
const assert = require("assert").strict;
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const h = require("./shared_ui_harness");
const world = require("./issue_3818_mail_suggest_world.js");

const ROOT = path.resolve(__dirname, "../../../..");
const HELPER = "js/people-address.js";
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

function loadHelper(sandbox, config) {
    Object.keys(config || {}).forEach(function (key) {
        sandbox.context[key] = config[key];
    });
    h.load(HELPER, sandbox);
    return sandbox.context.GBPeopleAddress;
}

function fresh(config) {
    const doc = h.makeDocument();
    const sandbox = h.makeSandbox(doc);
    return { doc, sandbox, helper: loadHelper(sandbox, config) };
}

function patchDom(doc) {
    const proto = Object.getPrototypeOf(doc.createElement("div"));
    proto.replaceChildren = function () {
        this.children.forEach(function (child) { child.parentNode = null; });
        this.children = [];
        this._map = {};
    };
    proto.dispatchEvent = function (event) {
        (this._listeners[event.type] || []).forEach(function (handler) { handler(event); });
        return true;
    };
}

function element(doc, id, tag, parent) {
    const node = doc.createElement(tag || "div");
    if (id) node.id = id;
    if (id && String(tag) === "input") node.name = id.replace("compose-", "");
    (parent || doc.body).appendChild(node);
    return node;
}

function bootComposer(config) {
    const doc = h.makeDocument();
    const sandbox = h.makeSandbox(doc);
    patchDom(doc);
    loadHelper(sandbox, config);
    const form = element(doc, "compose-form", "form");
    ["to", "cc", "bcc"].forEach(function (field) {
        const fieldNode = element(doc, null, "div", form);
        const chips = element(doc, "compose-" + field + "-chips", "div", fieldNode);
        const input = element(doc, "compose-" + field, "input", fieldNode);
        if (field !== "to") chips.parentNode.className = "cc-bcc";
        input.value = "";
    });
    element(doc, "compose-recipient-status", "div", form);
    h.load("mail/modules/06b_recipient_chips.js", sandbox);
    return { doc, sandbox, chips: sandbox.context.GBRecipientChips };
}

function press(input, key) {
    const event = {
        key: key,
        defaultPrevented: false,
        preventDefault() { this.defaultPrevented = true; },
        stopPropagation() {},
        stopImmediatePropagation() {},
    };
    (input._listeners.keydown || []).forEach(function (handler) { handler(event); });
    return event;
}

function chipsOf(composer, field) {
    return composer.doc.getElementById("compose-" + field + "-chips").children
        .filter(function (node) { return /(^| )recipient-chip( |$)/.test(node.className); })
        .map(function (node) { return node.getAttribute("data-email"); });
}

/* ── the shared helper ─────────────────────────────────────────────────── */

h.test("the organization domain comes from injected config, not a literal", function () {
    const { helper } = fresh({ GB_ORG_DOMAIN: "@Pragmatismo.COM.BR" });
    assert.strictEqual(helper.domain(null), "pragmatismo.com.br");
    assert.strictEqual(helper.expand("eric", null), "eric@pragmatismo.com.br");
    assert.strictEqual(helper.expand("eric@", null), "eric@pragmatismo.com.br");
});

h.test("a data attribute and the product manifest are configuration sources", function () {
    const { doc, sandbox, helper } = fresh({
        productConfig: { organization_domain: "contoso.example" },
    });
    assert.strictEqual(helper.domain(null), "contoso.example");
    sandbox.context.productConfig = { support_email: "help@fabrikam.example" };
    assert.strictEqual(helper.domain(null), "fabrikam.example", "support_email is an org source");
    const field = doc.createElement("input");
    field.setAttribute("data-org-domain", "@fabrikam.example");
    assert.strictEqual(helper.expand("ana", field), "ana@fabrikam.example");
    sandbox.context.productConfig = {};
    delete sandbox.context.GB_ORG_DOMAIN;
    assert.strictEqual(helper.expand("ana", field), "ana@fabrikam.example");
});

h.test("the page meta tag is read when no script config exists", function () {
    const { doc, sandbox, helper } = fresh({});
    sandbox.context.productConfig = {};
    const meta = doc.createElement("meta");
    meta.setAttribute("content", "@meta.example");
    doc.querySelector = function (selector) {
        return selector.indexOf("gb-org-domain") >= 0 ? meta : null;
    };
    assert.strictEqual(helper.domain(null), "meta.example");
    assert.strictEqual(helper.expand("ana", null), "ana@meta.example");
});

h.test("the mailbox directory supplies the domain and the selected account wins", function () {
    const { sandbox, helper } = fresh({ productConfig: {} });
    sandbox.context.MailAccounts = [
        { id: "a1", email: "ana@first.example", is_primary: true },
        { id: "a2", email: "rep@selected.example" },
    ];
    sandbox.context.getSelectedMailAccountId = function () { return "a2"; };
    assert.strictEqual(helper.domain(null), "selected.example");
    sandbox.context.getSelectedMailAccountId = function () { return ""; };
    assert.strictEqual(helper.domain(null), "first.example");
});

h.test("the session user is the last configuration fallback", function () {
    const { sandbox, helper } = fresh({ productConfig: {}, MailAccounts: [] });
    sandbox.context.__GB_SESSION__ = { user: { email: "owner@session.example" } };
    assert.strictEqual(helper.domain(null), "session.example");
    sandbox.context.__GB_SESSION__ = {};
    assert.strictEqual(helper.domain(null), "");
    assert.strictEqual(helper.expand("eric", null), "eric");
});

h.test("full addresses and display names keep their exact text", function () {
    const { helper } = fresh({ GB_ORG_DOMAIN: "example.org" });
    assert.strictEqual(helper.expand("ana@other.example", null), "ana@other.example");
    assert.strictEqual(helper.expand("Ana Lima <ana>", null), "Ana Lima <ana@example.org>");
    assert.strictEqual(helper.expand("Ana Lima", null), "Ana Lima");
    assert.strictEqual(helper.expand("", null), "");
    assert.strictEqual(helper.expand("ana@x", null), "ana@x");
});

h.test("domains are normalized and implausible values are refused", function () {
    const { helper } = fresh({ GB_ORG_DOMAIN: "example.org" });
    assert.strictEqual(helper.cleanDomain("@Pragmatismo.COM.BR."), "pragmatismo.com.br");
    assert.strictEqual(helper.cleanDomain("not a domain"), "");
    assert.strictEqual(helper.cleanDomain("bad@domain"), "");
    assert.strictEqual(helper.cleanDomain("-bad.example"), "");
});

h.test("strongMatch accepts exact and unambiguous rows only", function () {
    const { helper } = fresh({});
    const rows = [
        { email: "ana@x.com", name: "Ana Lima" },
        { email: "bia@y.com", name: "Bia Souza" },
    ];
    assert.strictEqual(helper.strongMatch("ana@x.com", rows), 0, "exact email");
    assert.strictEqual(helper.strongMatch("Ana Lima", rows), 0, "exact name");
    assert.strictEqual(helper.strongMatch("ana", rows), 0, "unique local part");
    assert.strictEqual(helper.strongMatch("bia", rows), 1, "unique local part of row 2");
    assert.strictEqual(helper.strongMatch("", rows), -1, "empty query");
    assert.strictEqual(helper.strongMatch("zz", rows), -1, "no match");
    const single = [{ email: "person@x.com", name: "Person" }];
    assert.strictEqual(helper.strongMatch("pe", single), 0, "one result is unambiguous");
    const ten = Array.from({ length: 10 }, function (_, index) {
        return { email: "person" + index + "@x.com", name: "Person " + index };
    });
    assert.strictEqual(helper.strongMatch("pe", ten), -1, "many prefixes stay a list");
    const twins = [{ email: "ana@a.com" }, { email: "ana@b.com" }];
    assert.strictEqual(helper.strongMatch("ana", twins), -1, "same local part is ambiguous");
});

/* ── the real Mail chip module ─────────────────────────────────────────── */

h.test("Enter commits a bare local part as a full chip", function () {
    const composer = bootComposer({ GB_ORG_DOMAIN: "pragmatismo.com.br" });
    const to = composer.doc.getElementById("compose-to");
    to.value = "eric";
    const event = press(to, "Enter");
    assert.strictEqual(event.defaultPrevented, true, "Enter is committed by the chip field");
    assert.deepStrictEqual(chipsOf(composer, "to"), ["eric@pragmatismo.com.br"]);
    assert.strictEqual(to.value, "", "the typed token is cleared");
    assert.strictEqual(composer.chips.valueFor("to"), "eric@pragmatismo.com.br");
});

h.test("new and selected mailbox accounts are the directory source", function () {
    const composer = bootComposer({
        productConfig: {},
        MailAccounts: [
            { id: "a1", email: "first@other.example", is_primary: true },
            { id: "a2", email: "rep@pragmatismo.com.br" },
        ],
        getSelectedMailAccountId: function () { return "a2"; },
    });
    const cc = composer.doc.getElementById("compose-cc");
    cc.value = "eric@";
    press(cc, "Enter");
    assert.deepStrictEqual(chipsOf(composer, "cc"), ["eric@pragmatismo.com.br"]);
});

h.test("a display-name token expands only its address part", function () {
    const composer = bootComposer({ GB_ORG_DOMAIN: "example.org" });
    const to = composer.doc.getElementById("compose-to");
    to.value = "Ana Lima <ana>";
    press(to, "Enter");
    assert.deepStrictEqual(chipsOf(composer, "to"), ["ana@example.org"]);
    assert.strictEqual(composer.chips.valueFor("to"), "Ana Lima <ana@example.org>");
});

h.test("Bcc and Cc expand too, while Bcc stays out of suggestions", function () {
    const composer = bootComposer({ GB_ORG_DOMAIN: "example.org" });
    ["cc", "bcc"].forEach(function (field) {
        const input = composer.doc.getElementById("compose-" + field);
        input.value = "blind";
        press(input, "Enter");
        assert.deepStrictEqual(chipsOf(composer, field), ["blind@example.org"]);
    });
    assert.strictEqual(composer.doc.getElementById("compose-bcc").getAttribute("aria-expanded"), null);
});

h.test("a full address or a foreign domain is never rewritten", function () {
    const composer = bootComposer({ GB_ORG_DOMAIN: "example.org" });
    const to = composer.doc.getElementById("compose-to");
    to.value = "ana@other.example";
    press(to, "Enter");
    assert.deepStrictEqual(chipsOf(composer, "to"), ["ana@other.example"]);
});

h.test("a missing domain is reported instead of storing a bare token", function () {
    const composer = bootComposer({ productConfig: {} });
    const to = composer.doc.getElementById("compose-to");
    to.value = "eric";
    press(to, "Enter");
    assert.deepStrictEqual(chipsOf(composer, "to"), ["eric"]);
    assert.strictEqual(composer.chips.valueFor("to"), "", "an invalid chip never reaches the payload");
    const invalid = composer.chips.hasInvalid();
    assert.strictEqual(invalid.length, 1);
    assert.strictEqual(invalid[0].field, "to");
    assert.strictEqual(invalid[0].email, "eric");
    const status = composer.doc.getElementById("compose-recipient-status").textContent;
    assert(status.indexOf("no organization domain is configured") >= 0,
        "the status names the missing organization domain: " + status);
});

/* ── the shipped suggestion listbox ────────────────────────────────────── */

function loadWorldHelper(scene) {
    vm.runInContext(read("botui/ui/suite/" + HELPER), scene.context, { filename: HELPER });
}

h.test("Enter on an exact suggestion email picks that row", async function () {
    const scene = world.makeWorld(390, 844);
    loadWorldHelper(scene);
    world.type(scene, scene.to, "ana@x.com");
    await world.answer(scene, world.DATA.to);
    world.fire(scene.doc, scene.to, "keydown", { key: "Enter" });
    assert.deepStrictEqual(scene.selected, [{ field: "to", email: "ana@x.com" }]);
    assert.strictEqual(scene.to.value, "");
});

h.test("Enter on a unique partial name picks the only strong match", async function () {
    const scene = world.makeWorld(390, 844);
    loadWorldHelper(scene);
    world.type(scene, scene.to, "ana");
    await world.answer(scene, world.DATA.to);
    world.fire(scene.doc, scene.to, "keydown", { key: "Enter" });
    assert.deepStrictEqual(scene.selected, [{ field: "to", email: "ana@x.com" }]);
});

h.test("an ambiguous prefix keeps the list open for an explicit choice", async function () {
    const scene = world.makeWorld(390, 844);
    loadWorldHelper(scene);
    world.type(scene, scene.to, "pe");
    const opened = await world.answer(scene, world.DATA.ten);
    world.fire(scene.doc, scene.to, "keydown", { key: "Enter" });
    assert.strictEqual(scene.selected.length, 0, "Enter never guesses between rows");
    assert.strictEqual(world.panelDisplay(scene), "block", "the list stays open");
    assert.strictEqual(opened.rows.length, 10);
});

/* ── plain inputs and People wiring ───────────────────────────────────── */

h.test("attach() completes a plain email field on Enter and blur", function () {
    const { doc, helper } = fresh({ GB_ORG_DOMAIN: "example.org" });
    const input = doc.createElement("input");
    doc.body.appendChild(input);
    helper.attach(input);
    input.value = "eric";
    (input._listeners.keydown || []).forEach(function (handler) {
        handler({ key: "Enter", isComposing: false, preventDefault() {} });
    });
    assert.strictEqual(input.value, "eric@example.org", "Enter completes the address");
    input.value = "ana@";
    (input._listeners.blur || []).forEach(function (handler) { handler({}); });
    assert.strictEqual(input.value, "ana@example.org", "blur completes a trailing @");
    input.value = "ana@other.example";
    (input._listeners.blur || []).forEach(function (handler) { handler({}); });
    assert.strictEqual(input.value, "ana@other.example", "a full address is untouched");
});

h.test("the People contact email reuses the shared helper", function () {
    const html = read("botui/ui/suite/people/people.html");
    assert(html.indexOf("/suite/js/people-address.js") > 0, "People loads the shared helper");
    assert(html.indexOf("/suite/people/people-address-bind.js") > 0, "People loads the contact binding");
    const module = read("botui/ui/suite/people/people-address-bind.js");
    assert(module.indexOf("GBPeopleAddress") > 0, "the contact form asks the shared helper");
    assert(module.indexOf('input[name="email"]') >= 0, "only the contact email field is attached");
    assert(module.indexOf("adv-search-email") < 0, "the search filter is not an address input");
});

/* ── wiring and copy ───────────────────────────────────────────────────── */

h.test("Mail loads the shared helper before the chip and suggestion modules", function () {
    const html = read("botui/ui/suite/mail/mail.html");
    const helperAt = html.indexOf("/suite/js/people-address.js");
    const suggestAt = html.indexOf("/suite/mail/modules/06_recipient_suggest.js");
    const chipsAt = html.indexOf("/suite/mail/modules/06b_recipient_chips.js");
    assert(helperAt > 0, "the shared helper is loaded");
    assert(helperAt < suggestAt && helperAt < chipsAt, "the helper loads first");
});

h.test("every locale catalog carries the domain guidance string", function () {
    const locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
    locales.forEach(function (locale) {
        const catalog = read("botlib/locales/" + locale + "/email.ftl");
        assert(catalog.indexOf("mail-recipient-domain-unknown = ") >= 0,
            locale + " has mail-recipient-domain-unknown");
    });
});

h.finish();
