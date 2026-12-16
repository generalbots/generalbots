#!/usr/bin/env node
"use strict";

/*
 * #3991 — Settings · Find presented Compact Mode, Show Sidebar and Animations
 * as three identical Layout Preferences results.
 *
 * The real sidebar and appearance partials are mounted in the shared MiniNode
 * DOM and the shipped settings-find.js runs over them. The outer card indexed
 * every nested control before the rows did, so all three toggles borrowed the
 * card heading and the first description. Each control must now take its own
 * row title and description; section and group stay as supporting context.
 *
 * Run: node botui/ui/suite/tests/issue_3991_settings_find_labels_offline.js
 */
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
const SUITE = path.join(ROOT, "botui/ui/suite");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

let passed = 0;
let failed = 0;

function check(condition, label, extra) {
    if (condition) {
        passed += 1;
        console.log("[PASS] " + label);
    } else {
        failed += 1;
        console.error("[FAIL] " + label + (extra === undefined ? "" : "\n  " + extra));
    }
}

function read(rel) {
    return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

const find = read("botui/ui/suite/settings/settings-find.js");
const findCss = read("botui/ui/suite/settings/settings-find-preview.css");
const sidebar = read("botui/ui/suite/settings/partials/00_sidebar.html");
const appearance = read("botui/ui/suite/settings/partials/03_appearance_storage.html");

function boot() {
    const document = createDocument();
    document.body.innerHTML = sidebar + appearance;
    const sandbox = {
        document,
        console: { log() {}, info() {}, warn() {}, error() {} },
        Set,
        gbT(key, fallback) { return fallback; },
        setTimeout,
        clearTimeout,
    };
    sandbox.window = sandbox;
    const context = vm.createContext(sandbox);
    vm.runInContext(find, context, { filename: "settings/settings-find.js" });
    return { document, sandbox };
}

function results(document) {
    return document.querySelectorAll("#settings-find-results .settings-find-result")
        .map((row) => ({
            title: row.querySelector(".settings-find-title").textContent,
            meta: row.querySelector(".settings-find-meta").textContent,
        }));
}

function titles(document) {
    return results(document).map((item) => item.title);
}

function main() {
    const { document, sandbox } = boot();
    const field = document.getElementById("settings-find-input");
    const findApi = sandbox.GBSettingsFind;

    check(field && findApi && typeof findApi.search === "function",
        "the shipped settings-find module boots over the real partials");
    check(find.includes('control.closest(".setting-row")') &&
        find.includes("headingOf(row)") && find.includes("detailOf(row)"),
        "find resolves a control's title and description from its own row first");

    /* ── The reported query: the group name still matches all three rows ── */
    findApi.search("Layout Preferences");
    const grouped = results(document);
    check(grouped.length === 3,
        "Layout Preferences returns the three toggles once each", JSON.stringify(grouped));
    check(JSON.stringify(titles(document)) ===
        JSON.stringify(["Compact Mode", "Show Sidebar", "Animations"]),
        "each result names its own toggle instead of the card heading",
        JSON.stringify(titles(document)));
    check(new Set(grouped.map((item) => item.title)).size === 3,
        "the three visible names differ");
    check(grouped.every((item) => item.meta.indexOf("Layout Preferences") !== -1),
        "the group name stays supporting context in every meta line",
        JSON.stringify(grouped.map((item) => item.meta)));
    check(grouped[0].meta.indexOf("Reduce spacing for more content") !== -1,
        "Compact Mode describes its own spacing effect", grouped[0].meta);
    check(grouped[1].meta.indexOf("Always show navigation sidebar") !== -1 &&
        grouped[1].meta.indexOf("Reduce spacing") === -1,
        "Show Sidebar never borrows the Compact Mode description", grouped[1].meta);
    check(grouped[2].meta.indexOf("Enable UI animations and transitions") !== -1 &&
        grouped[2].meta.indexOf("Reduce spacing") === -1,
        "Animations never borrow the Compact Mode description", grouped[2].meta);
    check(new Set(grouped.map((item) => item.meta)).size === 3,
        "all three descriptions differ", JSON.stringify(grouped.map((item) => item.meta)));

    /* ── A specific query returns only its own matching row ── */
    findApi.search("Show Sidebar");
    const specific = results(document);
    check(specific.length === 1 && specific[0].title === "Show Sidebar",
        "Show Sidebar returns one matching result", JSON.stringify(specific));
    check(specific[0] && specific[0].meta.indexOf("Always show navigation sidebar") !== -1 &&
        specific[0].meta.indexOf("Reduce spacing") === -1,
        "the specific result keeps its own description", specific[0] && specific[0].meta);

    findApi.search("Animations");
    const motion = results(document);
    check(motion.length === 1 && motion[0].title === "Animations",
        "Animations returns one matching result", JSON.stringify(motion));
    check(motion[0] && motion[0].meta.indexOf("Enable UI animations and transitions") !== -1,
        "the motion row describes motion", motion[0] && motion[0].meta);

    findApi.search("Reduce spacing");
    const compact = results(document);
    check(compact.length === 1 && compact[0].title === "Compact Mode",
        "the spacing copy still finds Compact Mode", JSON.stringify(compact));

    /* ── Active descendant follows the open/closed list state ── */
    findApi.search("Show Sidebar");
    check(field.getAttribute("aria-activedescendant") === "settings-find-result-0",
        "an open list points at its active option");
    findApi.search("");
    check(!field.hasAttribute("aria-activedescendant") &&
        field.getAttribute("aria-expanded") === "false" &&
        document.getElementById("settings-find-results").hidden === true,
        "closing the results clears aria-activedescendant and collapses the listbox");
    findApi.search("zzzz-no-setting");
    check(!field.hasAttribute("aria-activedescendant") &&
        document.querySelector(".settings-find-empty") !== null,
        "a query with no matches announces the empty state without a stale active option");

    /* ── Implicit labels work even when the control has no id ── */
    const extra = document.createElement("section");
    extra.className = "settings-section";
    extra.id = "implicit-section";
    extra.innerHTML = '<h1>Implicit</h1>' +
        '<div class="setting-card"><label class="toggle">Implicit Only ' +
        '<input type="checkbox" name="implicit_only"></label></div>';
    document.body.appendChild(extra);
    findApi.search("implicit only");
    const implicit = results(document);
    check(implicit.length === 1 && implicit[0].title === "Implicit Only",
        "a control without an id still takes its wrapping label", JSON.stringify(implicit));

    /* ── A caption label in the same form group names its select ── */
    extra.innerHTML = '<h1>Implicit</h1>' +
        '<div class="setting-card"><div class="card-header"><h2>Formats</h2></div>' +
        '<div class="form-group"><label>Date Style</label>' +
        '<select name="date_style"><option>US</option></select></div></div>';
    findApi.search("date style");
    const captioned = results(document);
    check(captioned.length === 1 && captioned[0].title === "Date Style",
        "a select without for= takes the caption of its form group",
        JSON.stringify(captioned));

    /* ── Generated theme buttons keep their own names searchable ── */
    const grid = document.getElementById("settings-theme-grid");
    ["Ocean", "Forest"].forEach((name) => {
        const button = document.createElement("button");
        button.type = "button";
        button.className = "theme-option";
        button.textContent = name;
        grid.appendChild(button);
    });
    findApi.search("ocean");
    const themeName = results(document);
    check(themeName.length === 1 && themeName[0].title === "Ocean",
        "a generated theme button is named by its own text", JSON.stringify(themeName));
    findApi.search("accent");
    const accent = titles(document);
    check(accent.indexOf("Ocean") !== -1 && accent.indexOf("Forest") !== -1,
        "the card heading Accent still finds its generated choices",
        JSON.stringify(accent));

    /* ── Layout: two-line results stay 44 px tall and wrap long pt-BR copy ── */
    check(/\.settings-find-result\s*\{[^}]*min-block-size:\s*44px/.test(findCss),
        "each find result is at least a 44 px touch target");
    check(/\.settings-find-title\s*\{[^}]*white-space:\s*normal/.test(findCss) &&
        /\.settings-find-meta\s*\{[^}]*white-space:\s*normal/.test(findCss) &&
        /\.settings-find-meta\s*\{[^}]*overflow-wrap:\s*anywhere/.test(findCss),
        "long titles and descriptions wrap instead of truncating");
    check(!/\.settings-find-meta\s*\{[^}]*text-overflow:\s*ellipsis/.test(findCss),
        "the meta line no longer clips the description");

    /* ── No new copy: every locale carries the find and row strings ── */
    for (const locale of LOCALES) {
        const findCatalog = read("botlib/locales/" + locale + "/settings-preview-find.ftl");
        for (const key of ["settings-find-label", "settings-find-placeholder",
            "settings-find-count", "settings-find-none", "settings-find-jumped"]) {
            check(new RegExp("^" + key + " = \\S", "m").test(findCatalog),
                locale + " find catalog carries " + key);
        }
        const settingsCatalog = read("botlib/locales/" + locale + "/ui-settings.ftl");
        for (const key of ["settings-layout-preferences", "settings-compact-mode",
            "settings-compact-mode-desc", "settings-show-sidebar",
            "settings-show-sidebar-desc", "settings-animations", "settings-animations-desc"]) {
            check(new RegExp("^" + key + " = \\S", "m").test(settingsCatalog),
                locale + " row catalog carries " + key);
        }
    }

    /* pt-BR is the long-label reference: its row copy is translated, not English. */
    const pt = read("botlib/locales/pt-BR/ui-settings.ftl");
    check(/^settings-show-sidebar = (?!Show Sidebar)\S/m.test(pt) &&
        /^settings-animations = (?!Animations)\S/m.test(pt),
        "pt-BR supplies its own row labels for the long-label layout");

    check(find.split("\n").length < 450 && findCss.split("\n").length < 450,
        "the touched settings find files stay under the 450-line limit");

    console.log("issue_3991_settings_find_labels_offline: " + passed + " checks passed, " +
        failed + " failed");
    process.exitCode = failed ? 1 : 0;
}

main();
