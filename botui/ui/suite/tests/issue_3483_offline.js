#!/usr/bin/env node
"use strict";

/*
 * #3483 — offline contract for Mail address completion, recipient chips and a
 * compose window that keeps drafts safe. No server, browser, network or cargo.
 *
 * The pure address helpers are executed in a VM; everything that needs the DOM
 * is checked against its source, and the server routes are checked against
 * their Rust contract (routes, SQL and the draft id handoff).
 *
 * Run: node botui/ui/suite/tests/issue_3483_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const read = (file) => fs.readFileSync(path.join(ROOT, file), "utf8");

function loadAddressModule() {
    const document = {
        readyState: "loading",
        addEventListener() {},
        getElementById() { return null; },
        createElement() { return null; },
        querySelector() { return null; },
    };
    const sandbox = {
        console: { log() {}, warn() {}, error() {}, debug() {} },
        document,
        setTimeout() { return 0; },
        clearTimeout() {},
        CustomEvent: class { constructor(type) { this.type = type; } },
    };
    sandbox.window = sandbox;
    vm.runInContext(
        read("botui/ui/suite/mail/modules/06b_recipient_chips.js"),
        vm.createContext(sandbox),
        { filename: "06b_recipient_chips.js" }
    );
    return sandbox.GBRecipientChips;
}

function testAddressHelpers() {
    const chips = loadAddressModule();
    assert(chips, "GBRecipientChips is exposed");
    assert.strictEqual(typeof chips.selfTest, "undefined", "no stub self-test is claimed");

    const named = chips.splitAddress('"Ana Lima" <ana@x.com>');
    assert.strictEqual(named.name, "Ana Lima", "a display name is split from the address");
    assert.strictEqual(named.email, "ana@x.com", "the address travels without the display name");
    const bare = chips.splitAddress("ana@x.com ");
    assert.strictEqual(bare.name, "", "a bare address has no display name");
    assert.strictEqual(bare.email, "ana@x.com", "a bare address is accepted");
    const trimmed = chips.splitAddress(", ana@x.com;");
    assert.strictEqual(trimmed.email, "ana@x.com", "leading/trailing separators do not stick to the address");

    assert.strictEqual(chips.isValid("ana@x.com"), true, "a plain address is valid");
    assert.strictEqual(chips.isValid("ana.lima+tag@sub.example.org"), true, "plus and subdomains are valid");
    assert.strictEqual(chips.isValid("ana@"), false, "a missing domain is invalid");
    assert.strictEqual(chips.isValid("ana @x.com"), false, "whitespace is invalid");
    assert.strictEqual(chips.isValid(""), false, "an empty address is invalid");
    assert.strictEqual(chips.isValid("a@b.co"), true, "a short address with a domain is accepted");
    assert.strictEqual(chips.isValid("a@b"), false, "an address without a domain is invalid");

    assert.strictEqual(
        JSON.stringify(chips.splitTokens("a@x.com, b@y.com;\nc@z.com")),
        JSON.stringify(["a@x.com", "b@y.com", "c@z.com"]),
        "a pasted list is split into addresses"
    );
    assert.strictEqual(chips.splitTokens("  ,, ").length, 0, "separators alone add nothing");
}

function testSuggestionsContract() {
    const source = read("botui/ui/suite/mail/modules/06_recipient_suggest.js");
    assert(source.includes("/api/xrm/contacts/suggestions?q="), "the picker asks the XRM suggestion route");
    assert(source.includes('&field=" + encodeURIComponent(field)'), "the field travels with the query");
    assert(source.includes('&account_id=" + encodeURIComponent(snapshot.account)'), "suggestions are account-scoped");
    assert(source.includes('setAttribute("role", "listbox")'), "the panel is a listbox");
    assert(source.includes('setAttribute("role", "combobox")'), "the field is a combobox");
    assert(source.includes('"ArrowDown"') && source.includes('"ArrowUp"'), "arrow keys move the highlight");
    assert(source.includes('"Enter"') && source.includes('"Escape"'), "Enter picks and Escape closes");
    assert(source.includes("aria-activedescendant"), "the active option is announced");
    assert(source.includes("snapshot.seq !== requestId"), "a stale answer cannot overwrite a newer one");
    assert(source.includes("snapshot.account === accountId()"), "an answer from another account is dropped");
    assert(source.includes("unique.push(item)"), "the same address is suggested once");
    assert(source.includes("if (field === \"bcc\")"), "Bcc never asks for suggestions");
    assert(source.includes('["compose-to", "compose-cc"].forEach'), "only To and Cc are wired to the picker");
    assert(source.includes('modal.addEventListener("close"'), "closing/minimizing the composer hides the list");
    assert(source.includes("GBRecipientChips.addToken"), "picking a suggestion creates a chip");
}

function testChipsContract() {
    const source = read("botui/ui/suite/mail/modules/06b_recipient_chips.js");
    assert(source.includes('host.setAttribute("role", "list")'), "chips are a list");
    assert(source.includes('node.className = "recipient-chip"'), "each recipient renders as a chip");
    assert(source.includes('classList.contains("recipient-chip")'), "chips are keyboard-navigable");
    assert(source.includes('"mail-recipient-invalid"'), "an invalid address is explained");
    assert(source.includes("is-invalid"), "an invalid chip stays visibly marked");
    assert(source.includes("addEventListener(\"paste\""), "a pasted list is handled");
    assert(source.includes("splitTokens"), "pasting commits every address at once");
    assert(source.includes('"mail-recipient-duplicate"'), "a duplicate is named");
    assert(source.includes('"mail-recipient-move"'), "a chip can be moved between To/Cc/Bcc");
    assert(source.includes('"mail-recipient-remove"'), "a chip can be removed");
    assert(source.includes("gb-recipients-changed"), "the draft snapshot sees recipient changes");
    assert(source.includes("function setValues") && source.includes("function valueFor"),
        "a draft can round-trip the chips");
    assert(source.includes("function hasInvalid"), "sending can refuse an invalid chip");
    assert(source.includes("state[field].some(function (chip) { return !chip.valid; })"),
        "a count message never hides an invalid address");
    assert(source.includes("window.GBRecipientChips ="), "the chip API is exposed");
}

function testDraftContract() {
    const drafts = read("botui/ui/suite/mail/modules/02b_drafts.js");
    assert(drafts.includes("localStorage.setItem(draftKey()"), "a local snapshot survives close/reload");
    assert(drafts.includes('"gb-mail-draft:"'), "the snapshot is keyed per origin and account");
    assert(drafts.includes("data-draft-id"), "the composer remembers the server draft id");
    assert(drafts.includes("openServerDraft"), "a stored draft can be reopened");
    assert(drafts.includes("function discard"), "Discard clears composer and stored row");
    assert(drafts.includes("function minimize"), "Minimize saves before closing");
    assert(drafts.includes("function forget"), "a sent draft is removed from Drafts");
    assert(drafts.includes("mail-draft-restore-action"), "an unsent draft is offered, not overwritten");
    assert(drafts.includes("mail-draft-attachment-reattach"), "reopened attachment names ask to be reattached");
    assert(drafts.includes("window.openMailDraft = openServerDraft"), "the Drafts row opens the composer");
    assert(drafts.includes("row.account_id"), "a reopened draft keeps its mailbox");
    assert(!drafts.includes("hasInvalid()"), "an invalid address never blocks saving a draft");
    const compose = read("botui/ui/suite/mail/modules/01_compose.js");
    assert(compose.includes("hasInvalid()") && compose.includes("compose-recipient-status"),
        "Send refuses an invalid address and names it");

    const server = read("botui/ui/suite/mail/modules/02d_drafts_server.js");
    assert(server.includes("/api/email/draft/auto"), "Save Draft uses the upsert route");
    assert(server.includes("payload.draft_id = data.draftId"), "a saved draft updates its own row");
    assert(server.includes("response.status === 404 || response.status === 409"), "a missing/changed row is detected");
    assert(server.includes("delete copy.draft_id") && server.includes("copied: true"),
        "a conflict keeps the text as a copy");
    assert(server.includes('method: "DELETE"') && server.includes("/api/email/draft/"), "Discard/Send delete the row");
}

function testTemplatesAndServer() {
    const templates = read("botui/ui/suite/mail/mail-templates.js");
    for (const id of ["compose-to-chips", "compose-cc-chips", "compose-bcc-chips",
        "compose-recipient-status", "compose-draft-state"]) {
        assert(templates.includes(`id="${id}"`), `the composer has #${id}`);
    }
    assert(templates.includes('role="status" aria-live="polite"'), "status regions are announced");

    const html = read("botui/ui/suite/mail/mail.html");
    const order = ["02a_drafts_attachments.js", "02b_drafts.js", "02d_drafts_server.js",
        "06_recipient_suggest.js", "06b_recipient_chips.js"];
    let at = -1;
    for (const file of order) {
        const next = html.indexOf(file);
        assert(next > at, `${file} loads after the module before it`);
        at = next;
    }

    const handler = read("botserver/crates/botemail/src/draft_handler.rs");
    assert(handler.includes("UPDATE email_drafts SET"), "an existing draft is updated in place");
    assert(handler.includes("INSERT INTO email_drafts"), "a first save inserts one row");
    assert(handler.includes("attachments = $8"), "attachment metadata is stored with the draft");
    assert(handler.includes('"attachments": row.attachments'), "reopening returns attachment metadata");
    assert(handler.includes("DELETE FROM email_drafts WHERE id = $1 AND user_id = $2"),
        "delete is scoped to the owner");

    const list = read("botserver/crates/botemail/src/handlers/htmx/mail_list_render.rs");
    assert(list.includes('folder.eq_ignore_ascii_case("drafts")'), "the Drafts view reads local drafts");
    assert(list.includes("data-draft-id="), "a draft row carries its id");
    assert(list.includes("openMailDraft("), "clicking a draft row reopens the composer");

    const suggestions = read("botserver/crates/botxrm/src/ui/fragments/recipient_suggestions.rs");
    assert(suggestions.includes('source: "xrm"'), "XRM contacts are a source");
    assert(suggestions.includes('source: "recent"'), "recent correspondents are a source");
    assert(suggestions.includes('source: "directory"'), "the directory is a source");
    assert(suggestions.includes("user_id = $1") && suggestions.includes("own.contains"),
        "recent suggestions stay inside the caller's mailboxes");
    assert(read("botserver/crates/botxrm/src/routes.rs").includes("/api/xrm/contacts/suggestions"),
        "the suggestion route is mounted");
}

function testLocaleCatalogs() {
    const keys = [
        "mail-recipient-suggestions", "mail-recipient-scope", "mail-recipient-source-recent",
        "mail-recipient-source-directory", "mail-recipient-source-xrm", "mail-recipient-invalid",
        "mail-recipient-count", "mail-recipient-duplicate", "mail-recipient-added",
        "mail-recipient-moved", "mail-recipient-removed", "mail-recipient-pasted",
        "mail-recipient-fix-invalid", "mail-recipient-required", "mail-recipient-move",
        "mail-recipient-remove",
    ];
    const emailDraftKeys = [
        "mail-draft-unsent", "mail-draft-restore-action", "mail-draft-restored",
        "mail-draft-local-failed", "mail-draft-kept", "mail-draft-attachment-missing",
        "mail-compose-minimize",
    ];
    const productivityDraftKeys = [
        "mail-draft-saved", "mail-draft-saved-copy", "mail-draft-conflict",
        "mail-draft-offline", "mail-draft-not-saved", "mail-draft-attachment-reattach",
        "mail-discard", "mail-to", "mail-cc", "mail-bcc",
    ];
    for (const locale of LOCALES) {
        const email = read(`botlib/locales/${locale}/email.ftl`);
        for (const key of keys.concat(emailDraftKeys)) {
            assert(email.includes(`${key} =`), `${locale} carries ${key}`);
        }
        const productivity = read(`botlib/locales/${locale}/ui-productivity.ftl`);
        for (const key of productivityDraftKeys) {
            assert(productivity.includes(`${key} =`), `${locale} carries ${key}`);
        }
    }
}

function main() {
    testAddressHelpers();
    testSuggestionsContract();
    testChipsContract();
    testDraftContract();
    testTemplatesAndServer();
    testLocaleCatalogs();
    console.log("issue #3483 offline: PASS (address completion, recipient chips, safe drafts)");
}

try {
    main();
} catch (error) {
    console.error(error && error.stack ? error.stack : error);
    process.exitCode = 1;
}
