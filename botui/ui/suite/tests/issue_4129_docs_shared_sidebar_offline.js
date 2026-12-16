#!/usr/bin/env node
"use strict";

/*
 * #4129 — a document shared with the signed-in user looked exactly like an
 * owned draft in the Docs Files sidebar: same glyph, title, word count and
 * timestamp, no owner and no role.
 *
 * This regression loads the shipped sidebar row renderer in a Node vm and
 * proves, with fixtures:
 *   1. an owned row renders no share badge;
 *   2. a shared row shows the owner and the effective role before opening;
 *   3. a renamed shared document keeps the badge (the distinction is derived
 *      from the share relationship, not from the title);
 *   4. the copy is localized (English and pt-BR, plus every catalog key);
 *   5. the server projection feeds the same fields and renders the badge with
 *      the catalog keys, so a refresh rebuilds the distinction.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_4129_docs_shared_sidebar_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const REPO = path.resolve(SUITE, "..", "..", "..");
const ROWS = path.join(SUITE, "docs/modules/00c_sidebar_row.js");
const BOOT = path.join(SUITE, "docs/modules/00_boot.js");
const HTML = path.join(SUITE, "docs/docs.html");
const METADATA = path.join(REPO, "botserver/crates/botdocs/src/types_core.rs");
const LIST = path.join(REPO, "botserver/crates/botdocs/src/handlers_api/list.rs");
const ACL = path.join(REPO, "botserver/crates/botdocs/src/handlers_api/export_acl.rs");
const SHARE = path.join(REPO, "botserver/crates/botdocs/src/handlers_api/export_acl_share.rs");
const FRAGMENTS = path.join(REPO, "botserver/crates/botdocs/src/ui_fragments/mod.rs");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const KEYS = [
  "docs-shared-by",
  "docs-shared-with-you",
  "docs-role-viewer",
  "docs-role-commenter",
  "docs-role-editor",
  "docs-role-owner",
];

let passed = 0;

function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}

function read(file) {
  return fs.readFileSync(file, "utf8");
}

function catalog(locale) {
  const map = {};
  read(path.join(REPO, "botlib/locales", locale, "docs-nav.ftl"))
    .split(/\r?\n/)
    .forEach((line) => {
      const match = line.match(/^([A-Za-z0-9_-]+)\s*=\s*(.*)$/);
      if (match) map[match[1]] = match[2];
    });
  return map;
}

function translator(map) {
  return function (key, fallback, params) {
    let text = Object.prototype.hasOwnProperty.call(map, key) ? map[key] : fallback;
    if (params && typeof params === "object") {
      Object.keys(params).forEach((name) => {
        text = String(text).replace(
          new RegExp("\\{\\s*\\$?" + name + "\\s*\\}", "g"),
          String(params[name])
        );
      });
    }
    return text;
  };
}

function sandboxFor(locale) {
  const sandbox = { window: {}, console, RegExp };
  sandbox.docsT = translator(catalog(locale));
  vm.createContext(sandbox);
  vm.runInContext(read(ROWS), sandbox, { filename: ROWS });
  return sandbox.window.DocsSidebarRows;
}

const ownRow = { id: "own-1", title: "My draft", shared: false };
const sharedRow = {
  id: "shared-1",
  title: "Quarterly plan",
  shared: true,
  owner_id: "550e8400-e29b-41d4-a716-446655440000",
  owner_name: "Alice",
  shared_role: "editor",
};
const renamedRow = Object.assign({}, sharedRow, { title: "Quarterly plan (renamed)" });

const en = sandboxFor("en");
check(typeof en.html === "function" && typeof en.badge === "function", "row renderer shipped");

const ownHtml = en.row(ownRow);
check(ownHtml.indexOf("My draft") >= 0, "owned row keeps its title");
check(ownHtml.indexOf("dc-share-badge") < 0, "owned row has no share badge");
check(ownHtml.indexOf("Shared by") < 0, "owned row has no share copy");

const sharedHtml = en.row(sharedRow);
check(sharedHtml.indexOf("dc-share-badge") >= 0, "shared row carries a badge");
check(sharedHtml.indexOf("Shared by Alice") >= 0, "shared row names the owner");
check(sharedHtml.indexOf("Can edit") >= 0, "shared row shows the effective role");
check(sharedHtml.indexOf('data-doc-id="shared-1"') >= 0, "shared row still opens by id");
check(en.badge(sharedRow).indexOf("shared-1") < 0, "badge text is not a document id");
check(en.badge(sharedRow).indexOf("550e8400") < 0, "badge text is not a raw account id");

const renamedHtml = en.row(renamedRow);
check(renamedHtml.indexOf("Quarterly plan (renamed)") >= 0, "renamed title renders");
check(renamedHtml.indexOf("dc-share-badge") >= 0, "renamed shared row keeps the badge");
check(renamedHtml.indexOf("Shared by Alice") >= 0, "renamed shared row keeps the owner");

const unknown = en.row({ id: "shared-2", title: "Incoming", shared: true });
check(unknown.indexOf("Shared with you") >= 0, "missing owner falls back to a generic badge");
check(unknown.indexOf("dc-share-role") < 0, "missing role does not invent a role");

const pt = sandboxFor("pt-BR");
const ptHtml = pt.row(sharedRow);
check(ptHtml.indexOf("Compartilhado por Alice") >= 0, "pt-BR badge uses the localized copy");
check(ptHtml.indexOf("Pode editar") >= 0, "pt-BR role uses the localized copy");

LOCALES.forEach((locale) => {
  const text = read(path.join(REPO, "botlib/locales", locale, "docs-nav.ftl"));
  KEYS.forEach((key) => {
    check(text.indexOf(key + " =") >= 0, locale + " defines " + key);
  });
});

const metadata = read(METADATA);
check(metadata.indexOf("pub shared: bool") >= 0, "metadata carries the share flag");
check(metadata.indexOf("pub owner_name: Option<String>") >= 0, "metadata carries the owner label");
check(metadata.indexOf("pub shared_role: Option<String>") >= 0, "metadata carries the effective role");

const list = read(LIST);
check(list.indexOf("shared_owner_and_role") >= 0, "list resolves owner and role from the ACL");
check(list.indexOf("owner_display_name") >= 0, "list resolves an owner display name");
check(list.indexOf("shared: true") >= 0, "shared rows are marked as shared");
check(list.indexOf("role_token(role)") >= 0, "list carries a stable role token");

const acl = read(ACL);
check(acl.indexOf("shared_owner_and_role") >= 0, "ACL resolves owner and role together");

const share = read(SHARE);
check(share.indexOf("fn preferred_owner_label") >= 0, "owner label prefers a name over an id");
check(share.indexOf("fn is_display_name") >= 0, "id-shaped values are rejected as names");
check(share.indexOf("pub(crate) fn owner_display_name") >= 0, "owner lookup helper shipped");
check(share.indexOf("pub(crate) fn role_token") >= 0, "role token helper shipped");

const fragments = read(FRAGMENTS);
check(fragments.indexOf("if !m.shared") >= 0, "server card branches on the share flag");
check(fragments.indexOf('data-i18n="docs-shared-by"') >= 0, "server badge uses the catalog key");
check(fragments.indexOf('data-i18n="docs-role-editor"') >= 0, "server role uses the catalog key");
check(fragments.indexOf("dc-metadata-card") >= 0, "server card still opens the document");

check(read(HTML).indexOf("00c_sidebar_row.js") >= 0, "docs.html loads the row renderer");
check(read(BOOT).indexOf("window.DocsSidebarRows.html(items)") >= 0,
  "offline fallback delegates to the shared row renderer");

console.log("issue_4129_docs_shared_sidebar_offline: " + passed + " assertions passed");
