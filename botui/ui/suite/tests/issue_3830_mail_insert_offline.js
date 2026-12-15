#!/usr/bin/env node
"use strict";

/*
 * #3830 — Insert link / Insert image opened a GBModal prompt appended to
 * <body>, behind the composer's native <dialog> top layer. The field and its
 * actions were inert and a tap landed in the message.
 *
 * This regression runs the shipped insert modules against the tiny top-layer
 * world used by the hit-test test and proves: both forms mount inside
 * #compose-modal with real URL/text/alt fields; invalid addresses stay inline
 * and change nothing; Insert adds exactly one link or image; Escape dismisses
 * only the form; and every key the form uses exists in all ten catalogs.
 *
 * Run: node botui/ui/suite/tests/issue_3830_mail_insert_offline.js
 */

const assert = require("assert").strict;
const fs = require("fs");
const path = require("path");
const { makeWorld, read } = require("./issue_3830_insert_world");

const ROOT = path.resolve(__dirname, "../../../..");
const MODULES = [
    "botui/ui/suite/mail/modules/02e_insert_dialog.js",
    "botui/ui/suite/mail/modules/02f_insert_dialog_form.js",
];
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const REQUIRED_KEYS = [
    "action-cancel",
    "error-unexpected",
    "error-validation-url",
    "mail-command-insert-image",
    "mail-command-insert-link",
    "mail-signature-link-label",
    "mail-signature-link-url",
    "slides-charts-alt-text",
    "slides-insert-url-label",
];

let passed = 0;
let failed = 0;

function test(name, fn) {
    try {
        fn();
        passed += 1;
        console.log("[PASS] " + name);
    } catch (error) {
        failed += 1;
        console.log("[FAIL] " + name + " :: " +
            (error && error.message ? error.message : error));
    }
}

function hasClass(node, name) {
    return node && (" " + String(node.className || "") + " ").indexOf(" " + name + " ") >= 0;
}

function byClass(root, name) {
    if (!root) return null;
    if (hasClass(root, name)) return root;
    for (const child of root.children || []) {
        const found = byClass(child, name);
        if (found) return found;
    }
    return null;
}

function descendant(root, predicate) {
    for (const child of root.children || []) {
        if (predicate(child)) return child;
        const found = descendant(child, predicate);
        if (found) return found;
    }
    return null;
}

function layerOf(world) {
    return world.modal.children.filter((child) => child.id === "mail-insert-dialog")[0] || null;
}

/* makeWorld already opens, exercises and closes one form; reopen it so each
 * test starts from the shipped open path with live nodes. */
function openForm(world, kind) {
    assert.strictEqual(world.api.open(kind), true, kind + ": the form opens");
    world.layer = layerOf(world);
    assert(world.layer, kind + ": the form layer is rendered");
    const layers = world.modal.children.filter((child) => child.id === "mail-insert-dialog");
    assert.strictEqual(layers.length, 1, kind + ": reopening leaves no stranded layer");
    const form = formOf(world);
    assert.strictEqual((form._listeners.submit || []).length, 1,
        kind + ": reopening does not duplicate the submit handler");
    return world.layer;
}

function formOf(world) {
    return byClass(world.layer || layerOf(world), "mail-insert-card");
}

function labelFor(form, inputId) {
    for (const field of form.children) {
        if (!hasClass(field, "mail-insert-field")) continue;
        const input = descendant(field, (node) => node.id === inputId);
        if (!input) continue;
        const label = descendant(field, (node) => node.tagName === "LABEL");
        return label ? label.textContent : null;
    }
    return null;
}

function buttonFor(form, className) {
    return byClass(form, className);
}

function fire(node, type, extra) {
    const event = {
        type,
        target: node,
        defaultPrevented: false,
        stopped: false,
        preventDefault() { this.defaultPrevented = true; },
        stopPropagation() { this.stopped = true; },
        stopImmediatePropagation() { this.stopped = true; },
        ...extra,
    };
    (node._listeners[type] || []).forEach((entry) => entry.handler(event));
    return event;
}

function submit(world) {
    return fire(formOf(world), "submit");
}

function assertMounted(world, kind) {
    assert.strictEqual(world.layer.parentNode, world.modal,
        kind + ": the form is a child of #compose-modal, not <body>");
    assert.notStrictEqual(world.layer.parentNode, world.doc.body,
        kind + ": the form is never appended to <body>");
    assert.strictEqual(world.modal.contains(world.layer), true,
        kind + ": the form shares the composer's top layer");
    assert.strictEqual(world.modal.children[world.modal.children.length - 1], world.layer,
        kind + ": the form is painted after the composer content");
    assert.strictEqual(world.state.nativePrompt, 0, kind + ": window.prompt is never used");
    assert.strictEqual(world.state.gbPrompt, 0, kind + ": GBModal.prompt is never used");
    assert.strictEqual(world.state.modalClose, 0, kind + ": opening keeps the composer open");
}

function assertNothingInserted(world, kind) {
    assert.strictEqual(world.composeBody.children.length, 0,
        kind + ": the message is unchanged until Insert is confirmed");
    assert.strictEqual(world.layer.parentNode, world.modal,
        kind + ": the form stays open after a rejected submit");
}

test("both actions mount the real form inside the composer top layer", () => {
    const expected = {
        link: {
            title: "Insert link",
            urlLabel: "Link address",
            textLabel: "Link label",
            confirm: "Insert link",
        },
        image: {
            title: "Insert image",
            urlLabel: "Image URL",
            textLabel: "Alt text",
            confirm: "Insert image",
        },
    };

    for (const kind of ["link", "image"]) {
        const world = makeWorld(390, 844, kind);
        openForm(world, kind);
        assertMounted(world, kind);

        const form = formOf(world);
        assert(form, kind + ": the dialog form is rendered");
        const title = world.doc.getElementById("mail-insert-title");
        assert.strictEqual(title.textContent, expected[kind].title,
            kind + ": the title names the action");
        assert.strictEqual(title.id, form.getAttribute("aria-labelledby"),
            kind + ": the form is named by its title");

        const url = world.doc.getElementById("mail-insert-url");
        const text = world.doc.getElementById("mail-insert-text");
        assert(url && text, kind + ": both real fields exist");
        assert.strictEqual(url.name, "url", kind + ": the address field is named url");
        assert.strictEqual(url.type, "url", kind + ": the address field uses url input");
        assert.strictEqual(url.required, true, kind + ": the address field is required");
        assert.strictEqual(url.getAttribute("required"), "", kind + ": required is in the markup");
        assert.strictEqual(url.getAttribute("aria-describedby"), "mail-insert-error",
            kind + ": the address field points at the inline feedback");
        assert.strictEqual(text.name, "text", kind + ": the optional field is named text");
        assert.strictEqual(text.type, "text", kind + ": the optional field is a text input");
        assert.strictEqual(labelFor(form, "mail-insert-url"), expected[kind].urlLabel,
            kind + ": the address field has its label");
        assert.strictEqual(labelFor(form, "mail-insert-text"), expected[kind].textLabel,
            kind + ": the second field has its label");
        assert.strictEqual(world.doc.activeElement, url,
            kind + ": the address field receives focus when the form opens");

        const confirm = buttonFor(form, "mail-insert-confirm");
        const cancel = buttonFor(form, "mail-insert-cancel");
        assert.strictEqual(confirm.textContent, expected[kind].confirm,
            kind + ": the primary action names the insert");
        assert.strictEqual(cancel.textContent, "Cancel", kind + ": Cancel is present");

        const error = world.doc.getElementById("mail-insert-error");
        assert(error && error.hidden === true, kind + ": no error is shown before submit");
        assert.strictEqual(error.getAttribute("role"), "status",
            kind + ": the error region is a status region");
        assert.strictEqual(error.getAttribute("aria-live"), "polite",
            kind + ": the error region is announced politely");

        const css = world.doc.getElementById("mail-insert-dialog-style").textContent;
        assert(/\.mail-insert-layer\{[^}]*position:fixed/.test(css) &&
            /\.mail-insert-layer\{[^}]*z-index:var\(--z-overlay\)/.test(css),
            kind + ": the form layer is a fixed top-layer overlay");
        assert(/\.mail-insert-field :is\(input\)\{[^}]*min-block-size:44px/.test(css),
            kind + ": the fields are 44px touch targets");
        assert(/\.mail-insert-actions button\{[^}]*min-block-size:44px/.test(css),
            kind + ": the actions are 44px touch targets");
    }
});

test("invalid link and image addresses are rejected inline and change nothing", () => {
    const cases = {
        link: ["", "example.com", "javascript:alert(1)", "https://"],
        image: ["data:image/png;base64,AAAA", "ftp://example.com/chart.png", "https://"],
    };

    for (const kind of ["link", "image"]) {
        for (const value of cases[kind]) {
            const world = makeWorld(390, 844, kind);
            openForm(world, kind);
            const url = world.doc.getElementById("mail-insert-url");
            url.value = value;
            const event = submit(world);
            const error = world.doc.getElementById("mail-insert-error");

            assert.strictEqual(event.defaultPrevented, true,
                kind + ": submit is handled for " + JSON.stringify(value));
            assert.strictEqual(error.hidden, false,
                kind + ": invalid " + JSON.stringify(value) + " is reported inline");
            assert(/valid/i.test(error.textContent),
                kind + ": the feedback explains what is wrong");
            assert.strictEqual(url.getAttribute("aria-invalid"), "true",
                kind + ": the address field is marked invalid");
            assert.strictEqual(world.doc.activeElement, url,
                kind + ": focus stays on the address field");
            assertNothingInserted(world, kind);
        }
    }
});

test("Insert adds exactly one link with its text and one image with its alt", () => {
    const linkWorld = makeWorld(390, 844, "link");
    openForm(linkWorld, "link");
    linkWorld.doc.getElementById("mail-insert-url").value = "https://example.com/page";
    linkWorld.doc.getElementById("mail-insert-text").value = "Example page";
    assertNothingInserted(linkWorld, "link");
    assert.strictEqual(submit(linkWorld).defaultPrevented, true, "link: submit is handled");

    assert.strictEqual(linkWorld.composeBody.children.length, 1, "link: one item was inserted");
    const link = linkWorld.composeBody.children[0];
    assert.strictEqual(link.tagName, "A", "link: the inserted item is a link");
    assert.strictEqual(link.getAttribute("href"), "https://example.com/page",
        "link: the address is carried");
    assert.strictEqual(link.getAttribute("target"), "_blank", "link: it opens safely");
    assert.strictEqual(link.getAttribute("rel"), "noopener noreferrer",
        "link: it has no opener or referrer");
    assert.strictEqual(link.textContent, "Example page",
        "link: the optional text becomes the label");
    assert.strictEqual(linkWorld.layer.parentNode, null, "link: the form closes after Insert");
    assert.strictEqual(linkWorld.doc.activeElement, linkWorld.composeBody,
        "link: focus returns to the message editor");
    assert.strictEqual(linkWorld.state.modalClose, 0, "link: the composer stays open");

    const blankWorld = makeWorld(390, 844, "link");
    openForm(blankWorld, "link");
    blankWorld.doc.getElementById("mail-insert-url").value = "mailto:ana@example.com";
    submit(blankWorld);
    assert.strictEqual(blankWorld.composeBody.children[0].textContent,
        "mailto:ana@example.com", "link: a blank label falls back to the address");

    const imageWorld = makeWorld(390, 844, "image");
    openForm(imageWorld, "image");
    imageWorld.doc.getElementById("mail-insert-url").value = "https://example.com/chart.png";
    imageWorld.doc.getElementById("mail-insert-text").value = "Quarterly chart";
    assertNothingInserted(imageWorld, "image");
    assert.strictEqual(submit(imageWorld).defaultPrevented, true, "image: submit is handled");

    assert.strictEqual(imageWorld.composeBody.children.length, 1,
        "image: one item was inserted");
    const image = imageWorld.composeBody.children[0];
    assert.strictEqual(image.tagName, "IMG", "image: the inserted item is an image");
    assert.strictEqual(image.getAttribute("src"), "https://example.com/chart.png",
        "image: the source is carried");
    assert.strictEqual(image.getAttribute("alt"), "Quarterly chart",
        "image: the second field becomes alt text");
    assert.strictEqual(image.style.maxWidth, "100%", "image: it cannot overflow the message");
    assert.strictEqual(imageWorld.layer.parentNode, null, "image: the form closes after Insert");
    assert.strictEqual(imageWorld.doc.activeElement, imageWorld.composeBody,
        "image: focus returns to the message editor");
});

test("Escape dismisses only the form, inserts nothing and keeps compose open", () => {
    for (const kind of ["link", "image"]) {
        const world = makeWorld(320, 568, kind);
        openForm(world, kind);
        world.doc.getElementById("mail-insert-url").value = "https://example.com/cancelled";
        const form = formOf(world);
        const event = fire(form, "keydown", {
            key: "Escape",
            target: world.doc.getElementById("mail-insert-url"),
        });

        assert.strictEqual(event.defaultPrevented, true,
            kind + ": Escape is handled by the insert form");
        assert.strictEqual(event.stopped, true,
            kind + ": Escape does not reach the composer");
        assert.strictEqual(world.composeBody.children.length, 0,
            kind + ": Escape inserts nothing");
        assert.strictEqual(world.layer.parentNode, null,
            kind + ": Escape removes only the form layer");
        assert.strictEqual(world.doc.activeElement, world.composeBody,
            kind + ": Escape restores focus to the message editor");
        assert.strictEqual(world.state.modalClose, 0,
            kind + ": Escape does not close the composer");
    }
});

test("every form string exists, with its fallback, in all ten catalogs", () => {
    const source = MODULES.map((file) => read(file)).join("\n");
    const pairs = {};
    const pattern = /tr\("([a-z0-9-]+)",\s*"([^"]*)"\)/g;
    let match = pattern.exec(source);
    while (match) {
        pairs[match[1]] = match[2];
        match = pattern.exec(source);
    }
    assert.deepStrictEqual(Object.keys(pairs).sort(), REQUIRED_KEYS.slice().sort(),
        "the insert modules declare exactly the expected catalog keys");

    const catalogs = {};
    for (const locale of LOCALES) {
        const dir = path.join(ROOT, "botlib/locales", locale);
        assert(fs.existsSync(dir), locale + ": locale directory exists");
        const found = fs.readdirSync(dir).filter((file) => /\.ftl$/.test(file));
        catalogs[locale] = {};
        for (const file of found) {
            const lines = fs.readFileSync(path.join(dir, file), "utf8").split("\n");
            for (const line of lines) {
                const entry = /^\s*([a-z0-9-]+)\s*=\s*(.*)$/.exec(line);
                if (!entry) continue;
                const key = entry[1];
                assert(!catalogs[locale][key], locale + ": " + key + " is defined twice");
                catalogs[locale][key] = entry[2].trim();
            }
        }
        for (const key of REQUIRED_KEYS) {
            assert(Object.prototype.hasOwnProperty.call(catalogs[locale], key),
                locale + ": " + key + " is missing");
            assert(catalogs[locale][key].length > 0, locale + ": " + key + " is empty");
            if (locale === "en") {
                assert.strictEqual(catalogs[locale][key], pairs[key],
                    "en: " + key + " matches the shipped English fallback");
            }
        }
    }

    const toolbar = read("botui/ui/suite/mail/partials/05_compose_toolbar.html");
    for (const key of ["mail-command-insert-link", "mail-command-insert-image"]) {
        assert(toolbar.indexOf('data-i18n-title="' + key + '"') >= 0,
            "the toolbar translates " + key + " title");
        assert(toolbar.indexOf('data-i18n-aria-label="' + key + '"') >= 0,
            "the toolbar translates " + key + " aria-label");
    }
});

console.log("\n" + passed + " passed, " + failed + " failed");
process.exit(failed ? 1 : 0);
