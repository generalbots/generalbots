#!/usr/bin/env node
"use strict";

/*
 * #3831 — Mail onboarding/setup failures.
 *
 * Opening Compose without a sending account used to show either server field
 * identifiers (`smtp_server, smtp_port, username, password`), an unresolved
 * catalog placeholder (`{ $message }`), or a raw transport answer. The person
 * could not tell what happened or what to do next.
 *
 * Runs the shipped setup module in the shared tiny-DOM VM and asserts:
 *   1. missing sender, expired auth and permission failures each produce a
 *      human message and exactly one next action (Add account / Retry);
 *   2. no generated message, detail, title or action label contains a server
 *      field name, an unresolved placeholder or internal transport detail;
 *   3. raw English and pt-BR catalog strings and raw service answers are
 *      mapped, never echoed;
 *   4. the next action is reachable from a status region offline.
 *
 * No server, browser, database or cargo.
 *
 * Run: node botui/ui/suite/tests/issue_3831_mail_onboarding_error_offline.js
 */

var h = require("./shared_ui_harness");
var fs = require("fs");
var path = require("path");

var assert = h.assert;
var test = h.test;
var makeDocument = h.makeDocument;
var makeSandbox = h.makeSandbox;
var load = h.load;

var MODULE = "mail/modules/00c_mail_setup.js";

var FIELD_NAMES = [
    "account_id",
    "auth_mode",
    "display_name",
    "imap_port",
    "imap_server",
    "is_primary",
    "oauth_provider",
    "password",
    "password_encrypted",
    "smtp_port",
    "smtp_server",
    "use_ssl",
    "user_id",
    "username",
];

var FAILURE_CODES = ["missing_sender", "auth_expired", "permission", "load_failed", "unknown"];

function boot() {
    var doc = makeDocument();
    var sandbox = makeSandbox(doc);
    load(MODULE, sandbox);
    assert(sandbox.raw.GBMailSetup, "the setup module exports window.GBMailSetup");
    return { doc: doc, sandbox: sandbox, setup: sandbox.raw.GBMailSetup };
}

function assertClean(value, label) {
    var text = String(value == null ? "" : value);
    assert(text.indexOf("{") < 0, label + " has no unresolved opening placeholder: " + text);
    assert(text.indexOf("}") < 0, label + " has no unresolved closing placeholder: " + text);
    assert(text.indexOf("$message") < 0, label + " has no $message identifier: " + text);
    assert(text.indexOf("$keys") < 0, label + " has no $keys identifier: " + text);
    FIELD_NAMES.forEach(function (name) {
        var pattern = new RegExp("(^|[^a-z0-9_])" + name + "(?=$|[^a-z0-9_])", "i");
        assert(!pattern.test(text), label + " must not name the server field " + name + ": " + text);
    });
    assert(!/Ema?ilError|DB connection error|Task join error|RUST_BACKTRACE|\.rs:\d+/i.test(text),
        label + " must not include internal transport detail: " + text);
}

function assertHumanState(info, label) {
    assert(info && typeof info === "object", label + " returns a state");
    assert(typeof info.message === "string" && info.message.length >= 15,
        label + " has a human message: " + (info && info.message));
    assert(typeof info.detail === "string" && info.detail.length >= 10,
        label + " explains the consequence/next step: " + (info && info.detail));
    assert(["add-account", "retry"].indexOf(info.action) >= 0,
        label + " offers Add account or Retry, got " + (info && info.action));
    assert(typeof info.actionLabel === "string" && info.actionLabel.length >= 4,
        label + " labels its action: " + (info && info.actionLabel));
    assertClean(info.title, label + " title");
    assertClean(info.message, label + " message");
    assertClean(info.detail, label + " detail");
    assertClean(info.actionLabel, label + " action label");
    assertClean(String(info.message) + " " + String(info.detail), label + " combined text");
}

test("missing sender, expired auth and permission each get one human next action", function () {
    var app = boot();
    FAILURE_CODES.forEach(function (code) {
        var info = app.setup.describe(code);
        assert(info.code === code, code + " keeps its canonical code, got " + info.code);
        assertHumanState(info, code);
    });
    assert(app.setup.describe("missing_sender").action === "add-account",
        "a missing sender opens account setup");
    assert(app.setup.describe("auth_expired").action === "retry",
        "an expired sign-in can be retried after re-authentication");
    assert(app.setup.describe("permission").action === "add-account",
        "a permission failure points at another sender account");
});

test("raw server field names are mapped and never echoed", function () {
    var app = boot();
    var samples = [
        {
            raw: "The mail account is not configured: set smtp_server, smtp_port, username, password in Settings › Mail.",
            code: "missing_sender",
        },
        {
            raw: "Nenhuma conta de e-mail selecionada: configure uma conta (smtp_server, smtp_port, username, password) em Configurações › Mail.",
            code: "missing_sender",
        },
        {
            raw: "OAuth2 token expired: auth_mode = oauth2, reconnect in Settings › Mail.",
            code: "auth_expired",
        },
        {
            raw: "403 permission denied for this mailbox",
            code: "permission",
        },
        {
            raw: "Unknown or expired session token",
            code: "auth_expired",
        },
        {
            raw: "DB connection error: password_encrypted could not be read",
            code: "load_failed",
        },
    ];
    samples.forEach(function (sample) {
        var info = app.setup.describe(sample.raw);
        assert(info.code === sample.code,
            "classified " + JSON.stringify(sample.raw) + " as " + info.code + ", expected " + sample.code);
        assertHumanState(info, sample.raw.slice(0, 30));
        assert(!app.setup.hasFieldName(info.message + " " + info.detail),
            "the mapped text stays free of server field names");
    });
});

test("unresolved placeholders and raw service answers are replaced", function () {
    var app = boot();
    var placeholder = app.setup.text("Failed to send email: { $message }");
    assertClean(placeholder, "unresolved send template");
    assert(placeholder.indexOf("$") < 0, "no unexpanded formatter variable remains");

    var technical = app.setup.text("The mail account is not configured: set { $keys } in Settings › Mail.");
    assertClean(technical, "unexpanded keys template");
    assert(technical.indexOf("not configured") < 0 || technical.indexOf("smtp") < 0,
        "the technical setup sentence is replaced by a human one");

    var internal = app.setup.describe("EmailError(\"Task join error: panicked at src/x.rs:1\")");
    assertHumanState(internal, "internal service answer");
    assert(internal.code === "unknown", "an internal answer falls back to the generic failure");
});

test("the shared catalog's old technical strings are guarded", function () {
    var app = boot();
    var rawCatalog = {
        "mail-ui-no-account":
            "No mail account is selected: set up an account (smtp_server, smtp_port, username, password) in Settings › Mail.",
        "mail-ui-not-configured":
            "The mail account is not configured: set { $keys } in Settings › Mail.",
        "mail-ui-auth-failed":
            "The mail server smtp.example.com rejected the credentials: check the username and password settings of this account.",
        "mail-ui-oauth-not-connected":
            "The mail account has no OAuth2 token: reconnect the account in Settings › Mail (auth_mode = oauth2).",
        "mail-ui-unreachable":
            "Could not reach the mail server on port 587: check the smtp_server and smtp_port settings of this account.",
        "error-email-send-failed": "Failed to send email: { $message }",
    };
    var translator = function (key, fallback) {
        return rawCatalog[key] || fallback || key;
    };
    var guarded = app.setup.guardTranslator(translator);
    assert(guarded && guarded.__gbMailSetupGuard, "the translator guard is installed");

    Object.keys(rawCatalog).forEach(function (key) {
        var output = guarded(key, rawCatalog[key]);
        assertClean(output, key);
        assert(output.length >= 15, key + " still returns a sentence");
    });

    var rawCause = guarded("error-email-send-failed", rawCatalog["error-email-send-failed"], {
        message: "The mail account is not configured: set smtp_server, smtp_port, username, password",
    });
    assertClean(rawCause, "guarded send cause");
    assert(rawCause.indexOf("Add an email account") >= 0,
        "a missing sender cause is reported as an account setup action: " + rawCause);

    var cleanCause = guarded("error-email-send-failed", rawCatalog["error-email-send-failed"], {
        message: "At least one recipient is required",
    });
    assertClean(cleanCause, "clean recipient cause");
    assert(cleanCause.indexOf("At least one recipient is required") >= 0,
        "a clean human cause is kept: " + cleanCause);
});

test("loading the module guards the page translator idempotently", function () {
    var doc = makeDocument();
    var sandbox = makeSandbox(doc);
    sandbox.raw.gbT = function (key) {
        if (key === "mail-ui-no-account") {
            return "No mail account is selected: set up an account (smtp_server, smtp_port, username, password).";
        }
        return key;
    };
    load(MODULE, sandbox);
    var first = sandbox.raw.gbT;
    assert(first.__gbMailSetupGuard === true, "installing the module wraps gbT");
    assertClean(first("mail-ui-no-account", "fallback"), "page translator output");
    load(MODULE, sandbox);
    var second = sandbox.raw.gbT;
    assert(second.__gbMailSetupGuard === true, "reloading never nests a second guard");
    assert(second.__gbMailSetupOriginal === first.__gbMailSetupOriginal,
        "reloading keeps one original translator");
});

test("first-run sender states are distinguished", function () {
    var app = boot();
    var loading = app.setup.senderState({ loading: true });
    assert(loading.code === "loading" && loading.action === "none",
        "still loading is its own state");
    assertClean(loading.message, "loading message");

    var empty = app.setup.senderState({ loading: false, accounts: [] });
    assert(empty.code === "missing_sender" && empty.action === "add-account",
        "a confirmed empty list offers Add account");

    var unselected = app.setup.senderState({ accounts: [{ id: "a1" }], selected: "" });
    assert(unselected.code === "account_not_selected" && unselected.action === "choose-account",
        "an existing account that is not selected asks the user to choose one");
    assertClean(unselected.message + " " + unselected.detail, "choose-account state");

    var ready = app.setup.senderState({ accounts: [{ id: "a1" }], selected: "a1" });
    assert(ready.code === "ready" && ready.action === "none",
        "a selected account needs no setup action");

    var failed = app.setup.senderState({ error: true });
    assert(failed.code === "load_failed" && failed.action === "retry",
        "a failed account load offers Retry");
});

test("Add account and Retry are reachable from a status region", function () {
    var app = boot();
    var added = 0;
    var retried = 0;

    var missingRegion = app.doc.createElement("div");
    app.setup.applyTo(missingRegion, "missing_sender", {
        addAccount: function () { added += 1; },
    });
    assert(missingRegion.textContent.indexOf("Add an email account") >= 0,
        "the missing-sender message is written into the editor status");
    assert(missingRegion.children.length === 1, "exactly one next action is offered");
    var addButton = missingRegion.children[0];
    assert(String(addButton.tagName).toLowerCase() === "button", "the action is a real button");
    assert(addButton.textContent === "Add account", "the button says Add account");
    assert(addButton.getAttribute("data-mail-setup-action") === "add-account",
        "the button names its action for tests/analytics");
    assertClean(addButton.textContent, "Add account button");
    addButton.click();
    assert(added === 1, "Add account opens the account dialog");

    var authRegion = app.doc.createElement("div");
    app.setup.applyTo(authRegion, "auth_expired", {
        retry: function () { retried += 1; },
    });
    assert(authRegion.children.length === 1, "the expired sign-in offers one action");
    var retryButton = authRegion.children[0];
    assert(retryButton.textContent === "Retry", "the button says Retry");
    assertClean(retryButton.textContent, "Retry button");
    retryButton.click();
    assert(retried === 1, "Retry re-runs the setup/send check");
});

test("a composer status with setup text gains exactly one next action", function () {
    var doc = makeDocument();
    var sandbox = makeSandbox(doc);
    var status = doc.createElement("div");
    status.id = "compose-status";
    doc.body.appendChild(status);
    load(MODULE, sandbox);
    var setup = sandbox.raw.GBMailSetup;

    status.textContent = setup.describe("missing_sender").message;
    setup.decorateStatusRegion(status);
    assert(status.children.length === 1, "the status region gains one action");
    assert(status.children[0].textContent === "Add account", "the action is Add account");
    setup.decorateStatusRegion(status);
    assert(status.children.length === 1, "decorating twice never duplicates the action");

    status.textContent = setup.describe("auth_expired").message;
    setup.decorateStatusRegion(status);
    assert(status.children.length === 1, "a new message replaces the old action");
    assert(status.children[0].textContent === "Retry", "the expired sign-in offers Retry");
    assertClean(status.children[0].textContent, "auto Retry button");

    status.textContent = "Ordinary status text";
    setup.decorateStatusRegion(status);
    assert(status.children.length === 0, "unrelated status text gets no setup action");
});

test("the add-account toast never repeats server field names", function () {
    var doc = makeDocument();
    var sandbox = makeSandbox(doc);
    var seen = [];
    sandbox.raw.showNotification = function (message, kind) {
        seen.push({ message: String(message), kind: kind });
    };
    load(MODULE, sandbox);

    sandbox.raw.showNotification(
        "Add account error: Could not connect to imap.example.com: auth_mode = oauth2, smtp_server, smtp_port, username, password",
        "error",
    );
    assert(seen.length === 1, "the toast is still shown once");
    assertClean(seen[0].message, "add-account toast");
    assert(seen[0].message.indexOf("expired") >= 0 || seen[0].message.indexOf("rejected") >= 0,
        "the raw connection answer becomes a sign-in message: " + seen[0].message);

    sandbox.raw.showNotification("Email account added", "success");
    assert(seen.length === 2 && seen[1].message === "Email account added" && seen[1].kind === "success",
        "unrelated Mail notifications pass through unchanged");
});

test("shipped catalogs carry human setup messages without server field names", function () {
    var locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
    locales.forEach(function (locale) {
        var errors = fs.readFileSync(
            path.resolve(__dirname, "../../../../botlib/locales", locale, "errors.ftl"), "utf8");
        var email = fs.readFileSync(
            path.resolve(__dirname, "../../../../botlib/locales", locale, "email.ftl"), "utf8");
        ["smtp_server", "smtp_port", "auth_mode", "imap_server", "password_encrypted"].forEach(function (field) {
            assert(errors.indexOf(field) < 0, locale + " errors.ftl must not name " + field);
        });
        ["mail-ui-no-account", "mail-ui-auth-failed", "mail-ui-unreachable"].forEach(function (key) {
            assert(new RegExp("^" + key + "\\s*=", "m").test(errors),
                locale + " defines " + key);
        });
        ["mail-setup-missing-sender", "mail-setup-auth-expired", "mail-setup-permission"].forEach(function (key) {
            assert(new RegExp("^" + key + "\\s*=", "m").test(email),
                locale + " defines " + key);
        });
    });
});

h.finish();
