#!/usr/bin/env node
"use strict";
/* #4540 — offline contract checks for Vault-owned integration credentials.
 * No browser, network, database, Vault or live credentials. */

var assert = require("assert");
var fs = require("fs");
var path = require("path");
var vm = require("vm");

var ROOT = path.resolve(__dirname, "../../../../..");
var LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
var ITEM_ID = "00000000-0000-0000-0000-000000004540";
var ITEM_DISABLED = "00000000-0000-0000-0000-000000004541";

function read(rel) { return fs.readFileSync(path.join(ROOT, rel), "utf8"); }
function exists(rel) { return fs.existsSync(path.join(ROOT, rel)); }

function loadNamespace() {
    var listeners = [];
    var sandbox = {
        window: { setTimeout: function () {} },
        document: {
            addEventListener: function (type, handler) { listeners.push([type, handler]); },
            querySelectorAll: function () { return []; },
            cookie: "csrf_token=csrf-test"
        },
        console: console,
        Promise: Promise,
        URL: URL
    };
    sandbox.window.GBIntegrationsCatalog = {
        allowedAuthKinds: ["api_key", "basic", "token", "access_key", "oauth2", "protocol"],
        context: { botId: "bot-1" },
        escapeHtml: function (value) {
            return String(value === null || value === undefined ? "" : value)
                .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
                .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
        },
        text: function (value, fallback) { return value || fallback || ""; },
        titleCase: function (value) { return String(value || ""); },
        detailsHelpers: {
            fieldSource: function () { return [{ name: "api_key", label: "API key", required: true, secret: true }]; },
            normalizeField: function (field) { return field; },
            fieldMetadata: function () { return ""; },
            fieldPlaceholder: function () { return "Stored in the secrets vault"; },
            fieldAriaLabel: function () { return "API key"; }
        }
    };
    sandbox.window.gbT = function (key, fallback, params) {
        return String(fallback || key).replace(/\{\s*\$(\w+)\s*\}/g, function (_, name) {
            return params && params[name] !== undefined ? String(params[name]) : "";
        });
    };
    vm.createContext(sandbox);
    var connectFile = path.join(ROOT, "botui/ui/suite/integrations/modules/03b_connect_form.js");
    vm.runInContext(fs.readFileSync(connectFile, "utf8"), sandbox, { filename: connectFile });
    sandbox.window.GBIntegrationsCatalog.__testSandbox = sandbox;
    return sandbox.window.GBIntegrationsCatalog;
}

(function testBackendContracts() {
    assert.ok(exists("botserver/crates/botintegrations/src/credential_ref.rs"), "reference helper exists");
    assert.ok(exists("botserver/crates/botintegrations/src/credential_store.rs"), "ownership store exists");
    assert.ok(exists("botserver/crates/botintegrations/src/credential_migration.rs"), "migration helper exists");
    assert.ok(exists("botserver/crates/botintegrations/tests/fixtures/vault_credentials_fixture.json"), "fixture exists");

    var refs = read("botserver/crates/botintegrations/src/credential_ref.rs");
    assert.ok(refs.indexOf("vault_item:") !== -1, "canonical vault_ref prefix");
    assert.ok(refs.indexOf("plan_legacy_import") !== -1, "idempotent import planner");
    assert.ok(refs.indexOf("without_vault_reference") !== -1, "detach helper");
    assert.ok(refs.indexOf("contains_secret_material") !== -1, "secret scrub guard");

    var connections = read("botserver/crates/botintegrations/src/handlers_connections.rs");
    assert.ok(connections.indexOf("find_accessible_vault_item") !== -1, "create validates accessible Vault item");
    assert.ok(connections.indexOf("store_vault_item_secret") !== -1, "create writes new Vault item");
    assert.ok(connections.indexOf("ensure_legacy_vault_item") !== -1, "legacy delete preserves secret as Vault item");
    assert.ok(connections.indexOf("vault_retained") !== -1, "delete reports retained credential");
    assert.ok(connections.indexOf("state.vault.delete(&vault_path)") === -1, "delete never destroys the secret");

    var secrets = read("botserver/crates/botintegrations/src/secrets.rs");
    assert.ok(secrets.indexOf("store_at") !== -1, "explicit Vault path write");
    assert.ok(secrets.indexOf("refusing connection cleanup delete") !== -1, "Vault-owned credential delete guard");

    var repository = read("botserver/crates/botintegrations/src/repository.rs");
    assert.ok(repository.indexOf("resolve_vault_reference") !== -1, "connection row resolves referenced item");
    assert.ok(repository.indexOf("find_accessible_vault_item") !== -1, "Vault shares gate connection use");
    assert.ok(read("botserver/crates/botintegrations/src/credential_store.rs").includes("s.role = 'revealer'"));
    assert.ok(repository.indexOf("credential_version = item.credential_version") !== -1, "rotation version pickup");

    var lifecycle = read("botserver/crates/botintegrations/src/handlers_lifecycle.rs");
    assert.ok(lifecycle.indexOf("rotate_referenced_vault_item") !== -1, "connection rotation updates Vault item");
    assert.ok(lifecycle.indexOf("audit_credential_use") !== -1, "Vault access audit from connection test/sync");

    var migration = read("botserver/crates/botintegrations/src/credential_migration.rs");
    assert.ok(migration.indexOf("dry_run") !== -1, "dry-run report");
    assert.ok(migration.indexOf("rollback_legacy_import") !== -1, "rollback path");
    assert.ok(migration.indexOf("kept_legacy_path") !== -1, "rollback keeps secret at legacy path");

    var vaultItems = read("botserver/src/vault/handlers_items.rs");
    assert.ok(vaultItems.indexOf("reference_count") !== -1, "Vault item exposes reference count");
    assert.ok(vaultItems.indexOf("vault_item_in_use") !== -1, "Vault delete guard response");
    assert.ok(vaultItems.indexOf("delete_denied") !== -1, "Vault delete denial audit");

    var vaultModels = read("botserver/src/vault/models.rs");
    assert.ok(vaultModels.indexOf("reference_count: i64") !== -1, "response carries reference count");

    var runtime = read("botserver/crates/botintegrations/src/runtime_credentials.rs");
    assert.ok(runtime.indexOf("resolve_active_vault_path") !== -1, "runtime resolver follows Vault reference");
    assert.ok(runtime.indexOf("store_vault_item_secret") !== -1, "runtime provisioning creates Vault item");
})();

(function testUiPickerModule() {
    var ns = loadNamespace();
    var helpers = ns.detailsHelpers;
    assert.strictEqual(typeof helpers.vaultPickerMarkup, "function");
    assert.strictEqual(typeof helpers.selectedVaultItemId, "function");
    assert.strictEqual(typeof helpers.syncCredentialMode, "function");
    assert.strictEqual(typeof helpers.updatePickerOptions, "function");

    var markup = helpers.vaultPickerMarkup("integrations-1");
    assert.ok(markup.indexOf("data-vault-item-picker") !== -1, "picker select rendered");
    assert.ok(markup.indexOf('name="vault_item_id"') !== -1, "picker posts vault_item_id");
    assert.ok(markup.indexOf("Create a new Vault credential") !== -1, "create-new option present");
    assert.ok(markup.indexOf('role="status" aria-live="polite"') !== -1, "picker status is live");
    assert.ok(markup.indexOf("<!--vault-picker-->") !== -1, "picker block marker for rotate mode");
    assert.ok(markup.indexOf("<!--/vault-picker-->") !== -1, "picker end marker");

    var form = {
        querySelector: function () { return null; }
    };
    var markup2 = helpers.vaultPickerMarkup("integrations-1");
    assert.strictEqual(markup, markup2, "picker markup is deterministic");

    var select = { value: ITEM_ID };
    var inlineFields = [{ disabled: false }];
    var wrapper = {
        hidden: false,
        querySelectorAll: function () { return inlineFields; }
    };
    var note = { textContent: "" };
    var fakeForm = {
        querySelector: function (selector) {
            if (selector === "[data-vault-item-picker]") return select;
            if (selector === "[data-credential-inputs]") return wrapper;
            if (selector === "[data-vault-mode-note]") return note;
            return null;
        }
    };
    ns.vaultCredentials = {
        loaded: true, loading: false, error: false,
        items: [{ id: ITEM_ID, name: "Shared Provider Credential", category: "app", credential_version: 2, secret_present: true }]
    };
    var item = ns.vaultCredentials.items[0];
    assert.strictEqual(helpers.selectedVaultItemId(fakeForm), "", "missing permissions");
    item.can_reveal = false;
    assert.strictEqual(helpers.selectedVaultItemId(fakeForm), "", "viewer only");
    item.can_reveal = true;
    item.secret_present = false;
    assert.strictEqual(helpers.selectedVaultItemId(fakeForm), "", "missing secret");
    item.secret_present = true;
    assert.strictEqual(helpers.selectedVaultItemId(fakeForm), ITEM_ID, "existing selection read");
    helpers.syncCredentialMode(fakeForm);
    assert.strictEqual(wrapper.hidden, true, "inline credential inputs hidden for existing item");
    assert.strictEqual(inlineFields[0].disabled, true, "inline inputs disabled for existing item");
    assert.ok(note.textContent.indexOf("reuse and rotation") !== -1, "retained messaging shown");
    assert.ok(note.textContent.indexOf("Shared Provider Credential") !== -1, "selected Vault item named");

    delete ns.__testSandbox.window.gbT;
    helpers.syncCredentialMode(fakeForm);
    assert.ok(note.textContent.includes(item.name), "standalone picker names the selected item");

    select.value = "";
    helpers.syncCredentialMode(fakeForm);
    assert.strictEqual(wrapper.hidden, false, "inline credential inputs shown for new item");
    assert.strictEqual(inlineFields[0].disabled, false, "inline inputs enabled for new item");

    var picker = {
        value: ITEM_ID,
        innerHTML: "",
        closest: function () { return fakeForm; }
    };
    Object.defineProperty(picker, "options", {
        get: function () {
            var found = [];
            var pattern = /<option value="([^"]*)">/g;
            var match;
            while ((match = pattern.exec(String(picker.innerHTML || ""))) !== null) {
                found.push({ value: match[1] });
            }
            return found;
        }
    });
    var previousDocument = ns.__testSandbox.document;
    ns.__testSandbox.document = {
        querySelectorAll: function (selector) {
            return selector === "[data-vault-item-picker]" ? [picker] : [];
        }
    };
    try {
        ns.vaultCredentials.items.push({
            id: ITEM_DISABLED, name: "Metadata Only", category: "app",
            credential_version: 1, secret_present: false
        });
        helpers.updatePickerOptions();
        assert.ok(picker.innerHTML.indexOf(ITEM_ID) !== -1, "usable Vault item offered");
        assert.ok(picker.innerHTML.indexOf("Shared Provider Credential") !== -1, "Vault item name shown");
        assert.ok(picker.innerHTML.indexOf("· v2") !== -1, "credential version shown");
        assert.ok(picker.innerHTML.indexOf(ITEM_DISABLED) === -1, "metadata-only item not offered");
        assert.strictEqual(picker.value, ITEM_ID, "selection preserved when still present");
    } finally {
        ns.__testSandbox.document = previousDocument;
    }
})();

(function testUiSourceContracts() {
    var form = read("botui/ui/suite/integrations/modules/03b_connect_form.js");
    assert.ok(form.indexOf("data-credential-inputs") !== -1, "inline credential wrapper present");
    assert.ok(form.indexOf("integrations-vault-picker-label") !== -1, "picker label localized");
    assert.ok(form.indexOf("/api/vault/items?limit=200") !== -1, "picker lists Vault items");

    var panel = read("botui/ui/suite/integrations/modules/03_details_panel.js");
    assert.ok(panel.indexOf("selectedVaultItemId") !== -1, "submit skips secret validation for existing item");
    assert.ok(panel.indexOf("requestBody.vault_item_id") !== -1, "submit posts vault_item_id");
    assert.ok(panel.indexOf("stripVaultPicker") !== -1, "rotate mode strips picker");

    var events = read("botui/ui/suite/integrations/modules/04_events_a.js");
    assert.ok(events.indexOf("the Vault item is kept") !== -1, "revoke confirm says credential is kept");

    var vaultRender = read("botui/ui/suite/vault/modules/02_render.js");
    assert.ok(vaultRender.indexOf("data-vault-references") !== -1, "Vault list shows reference badge");
    assert.ok(vaultRender.indexOf("data-vault-references-hint") !== -1, "Vault drawer warns about references");
    var vaultEvents = read("botui/ui/suite/vault/modules/03_events.js");
    assert.ok(vaultEvents.indexOf("vault-delete-confirm-in-use") !== -1, "Vault delete confirm warns in use");
    var vaultState = read("botui/ui/suite/vault/modules/01_state.js");
    assert.ok(vaultState.indexOf("vault_item_in_use") !== -1, "Vault maps in-use error");
})();

(function testLocaleParity() {
    var integrationKeys = [
        "integrations-revoke-confirm",
        "integrations-vault-picker-label",
        "integrations-vault-credential-label",
        "integrations-vault-picker-new",
        "integrations-vault-picker-loading",
        "integrations-vault-picker-note",
        "integrations-vault-picker-unavailable",
        "integrations-vault-picker-empty",
        "integrations-vault-picker-selected",
        "integrations-vault-create-note",
        "integrations-vault-picker-retained"
    ];
    var vaultKeys = [
        "vault-col-references",
        "vault-reference-badge",
        "vault-references-hint",
        "vault-delete-confirm-in-use",
        "vault-error-in-use",
        "vault-event-integration-accessed",
        "vault-event-integration-linked",
        "vault-event-integration-detached",
        "vault-event-import",
        "vault-event-rollback",
        "vault-event-delete-denied"
    ];
    LOCALES.forEach(function (locale) {
        var integrations = read("botlib/locales/" + locale + "/integrations.ftl");
        integrationKeys.forEach(function (key) {
            assert.ok(integrations.indexOf(key + " =") !== -1, locale + " missing " + key);
        });
        var revokeLine = integrations.split(/\r?\n/).filter(function (line) {
            return line.indexOf("integrations-revoke-confirm =") === 0;
        })[0] || "";
        assert.ok(revokeLine.indexOf("Vault") !== -1,
            locale + " revoke confirm explains the Vault item is retained");
        var vault = read("botlib/locales/" + locale + "/vault.ftl");
        vaultKeys.forEach(function (key) {
            assert.ok(vault.indexOf(key + " =") !== -1, locale + " missing " + key);
        });
    });
})();

console.log("PASS issue_4540_vault_credentials_offline");
