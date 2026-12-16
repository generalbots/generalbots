#!/usr/bin/env node
"use strict";

/*
 * #3471 — About: compact product summary, expandable components, searchable
 * licences, an allowlisted diagnostics preview and a contextual Chat handoff.
 * Offline contract checks over the committed source.
 *
 * Run: node botui/ui/suite/tests/issue_3471_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
let passed = 0;
function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}
function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}
function flush(rounds) {
  let chain = Promise.resolve();
  for (let index = 0; index < (rounds || 8); index += 1) {
    chain = chain.then(() => Promise.resolve());
  }
  return chain;
}

const html = read("botui/ui/suite/about/about.html");
const inline = read("botui/ui/suite/about/about-inline.js");
const update = read("botui/ui/suite/about/about-update.js");
const licenses = read("botui/ui/suite/about/about-licenses-search.js");
const css = read("botui/ui/suite/about/about-update.css");
const resetCss = read("botui/ui/suite/about/about-inline.css");
const chat = read("botui/ui/suite/settings/context-chat.js");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

/* ── Compact summary and expandable, searchable records ────────────────── */
check(html.includes('class="about-summary"') && html.includes('id="about-summary-product"'),
  "the product summary is compact and labelled");
check(html.includes('id="about-components-list"') && update.includes('document.createElement("details")'),
  "components render as expandable entries");
check(update.includes("config.compiled_features") && update.includes("config.apps"),
  "the component list is built from the server's own report");
check(html.includes('id="gb-licenses-search"') && licenses.includes("function render(query)"),
  "licences are searchable");
check(licenses.includes("parseLicenses") && licenses.includes("haystack"),
  "licence entries are indexed by title and body");
check(html.includes('id="gb-licenses-empty"') && licenses.includes("show(empty"),
  "an empty licence search is a separate state");
check(licenses.includes("state.trigger = state.trigger || document.activeElement") &&
  licenses.includes('details.open = true') && licenses.includes("target.focus"),
  "closing a licence returns to the component that opened it");

/* ── Copy diagnostics: preview then copy exactly the allowlisted text ──── */
check(html.includes('id="about-diagnostics"') && html.includes('id="about-diagnostics-text"'),
  "Copy diagnostics previews the exact text first");
check(html.includes('id="about-diagnostics-copy"') && update.includes("navigator.clipboard.writeText(payload)"),
  "Copy writes the previewed payload, not a fresh dump");
check(update.includes("function summaryText(config, version)") &&
  update.indexOf("function showDiagnostics()") < update.indexOf("function copyDiagnostics()"),
  "the preview is built before the copy action exists");
check(update.includes('lines = [t("about-summary-product') &&
  update.includes('config.build_date') && update.includes('config.commit') &&
  update.includes('config.edition') && update.includes('about-update-last-check'),
  "only allowlisted build and update facts are copied");
check(!/userAgent|navigator\.platform|deviceId|screen\.|language\(\)/.test(update + inline),
  "no device identifier or environment dump is copied");
check(update.includes('"Only the version summary above is copied') &&
  update.includes("no device identifiers or logs") &&
  update.includes("credentials"),
  "the preview says exactly what will be copied and what is excluded");

/* ── Update channel and last verified check share the summary ──────────── */
check(html.includes('id="about-summary-channel"') &&
  html.includes('id="about-summary-last-check"'),
  "About keeps the update channel and last verified check in the summary");
check(update.includes("about-summary-channel") &&
  update.includes("about-summary-last-check") &&
  update.includes("checked_at") &&
  update.includes("LAST_VERIFIED_KEY"),
  "the summary reads a real verified timestamp instead of an attempt timestamp");
check(update.includes('dataset.state = message ? "unavailable" : "info"'),
  "a failed check is an unavailable state, not a current-software state");

/* ── A failed/missing build keeps help and retry separate ─────────────── */
check(html.includes('id="about-help-link"') && html.includes("docs.generalbots.org"),
  "Help & documentation stays available even when the build lookup fails");
check(html.includes('id="about-summary-retry"') && update.includes('show(retry, !!message)'),
  "the build failure offers Retry beside the summary");
check(update.includes("versionError") && update.includes("about-build-version-missing"),
  "a missing version keeps the summary honest and offers Retry");
check(update.includes("buildFailed(t(\"about-build-unavailable\"") &&
  update.includes("Help & documentation below"),
  "a failed build lookup is explained without hiding Help");
check(update.includes('function buildFailed(message)') && update.includes('node.hidden = !message'),
  "offline help and the build error are separate states");

/* ── Contextual Chat: section/component type only, editable and private ── */
check(html.includes("/suite/js/entity-chat.js") && html.includes("/suite/settings/context-chat.js"),
  "About loads the shared Assistant/Chat context surface");
check(update.includes("window.GBContextChat.open") &&
  update.includes('section: t("about-components-title", "Components")') &&
  update.includes("key: item.name"),
  "Chat receives only the section and component type");
check(update.includes('question: t("about-component-question", "What does this component do?")'),
  "the requested question is pre-filled");
check(chat.includes("textarea") && chat.includes("question.value =") &&
  chat.includes("setSelectionRange"), "the question stays editable");
check(chat.includes("var previous = input.value") && chat.includes("previous + separator"),
  "an existing draft is preserved");
check(!/sendMessage\s*\(|\.send\s*\(|requestSubmit\s*\(/.test(chat),
  "the handoff never sends or executes automatically");
check(chat.includes("recheck") && chat.includes("settings-context-denied"),
  "access is rechecked when the reference is resolved");
check(chat.includes("settings-context-remove") && chat.includes("remove.addEventListener"),
  "the context chip is removable");
check(chat.includes("returnFocus.focus()") && chat.includes('event.key === "Escape"'),
  "closing the panel restores focus and Escape works");

/* ── Assistant style, inline guidance, responsive and i18n ────────────── */
check(html.includes("/suite/css/entity-chat.css"), "the shared Assistant panel style is loaded");
check(!/(^|[^.\w$])alert\s*\(/.test(update + inline + licenses),
  "About uses inline status, not blocking alerts");
check(update.includes("about-update-status") && update.includes("about-build-status"),
  "update and build failures have their own inline status regions");
check(/@media \(max-width: 640px\)/.test(css) && resetCss.includes("max-width: 900px"),
  "About has narrow-window and desktop rules");
check(update.includes("type = \"button\"") && update.includes("addEventListener(\"click\""),
  "component actions are real buttons, usable by touch");
check(!/draggable|dragstart/.test(update + licenses), "no command depends on dragging");

for (const locale of LOCALES) {
  const catalog = read("botlib/locales/" + locale + "/about-summary.ftl");
  for (const key of ["about-summary-title", "about-components-title", "about-copy-diagnostics",
    "about-component-ask", "about-version-unavailable-short", "about-update-channel",
    "about-update-last-check", "about-update-never", "about-update-channel-beta"]) {
    check(catalog.includes(key + " ="), locale + " carries " + key);
  }
}

/* ── Rendered states: channel, real last check, failed ≠ latest ────────── */

function bootAboutUpdate(options) {
  const document = createDocument();
  document.body.innerHTML = [
    '<div id="about-product-name"></div>',
    '<div id="about-summary-product"></div>',
    '<div id="about-summary-version"></div>',
    '<div id="about-summary-build"></div>',
    '<div id="about-summary-edition"></div>',
    '<div id="about-summary-channel"></div>',
    '<div id="about-summary-last-check"></div>',
    '<button type="button" id="about-check-update"></button>',
    '<a id="about-releases-link" href="#"></a>',
    '<button type="button" id="about-copy-diagnostics"></button>',
    '<p id="about-update-status"></p>',
    '<p id="about-build-status"></p>',
    '<button type="button" id="about-summary-retry" hidden></button>',
    '<div id="about-components-list"></div>',
    '<div id="about-diagnostics" hidden>',
    '<pre id="about-diagnostics-text"></pre>',
    '<button type="button" id="about-diagnostics-copy"></button>',
    '<button type="button" id="about-diagnostics-close"></button>',
    '<p id="about-diagnostics-status"></p>',
    '</div>',
  ].join("");

  let copied = null;
  const sandbox = {
    document,
    console: { log() {}, warn() {}, error() {} },
    setTimeout,
    clearTimeout,
    CustomEvent: class {
      constructor(type, init) {
        this.type = type;
        this.detail = init && init.detail;
      }
    },
    localStorage: {
      _data: {},
      getItem(key) {
        return Object.prototype.hasOwnProperty.call(this._data, key) ? this._data[key] : null;
      },
      setItem(key, value) { this._data[key] = String(value); },
      removeItem(key) { delete this._data[key]; },
    },
    navigator: {
      clipboard: {
        writeText(value) {
          copied = String(value);
          return Promise.resolve();
        },
      },
    },
    gbFormatDateTime(value) {
      const date = value instanceof Date ? value : new Date(value);
      if (!isFinite(date.getTime())) return "";
      return date.toISOString().replace("T", " ").replace(/\.\d+Z$/, " UTC");
    },
    fetch(url) {
      if (String(url).indexOf("/api/os/update/status") === 0) {
        return Promise.resolve({
          ok: false,
          json() { return Promise.resolve({}); },
        });
      }
      return Promise.resolve({
        ok: true,
        status: 200,
        json() { return Promise.resolve(options.config || {}); },
      });
    },
  };
  sandbox.window = sandbox;
  sandbox.addEventListener = function () {};
  sandbox.dispatchEvent = function () { return true; };
  sandbox.GBUpdate = {
    version: options.version || "7.0.0",
    lastInfo: options.lastInfo || null,
    checkNow: options.onCheck,
    isDesktop() { return true; },
  };

  vm.runInContext(update, vm.createContext(sandbox), {
    filename: "about/about-update.js",
  });
  return {
    document,
    sandbox,
    copiedText() { return copied; },
  };
}

async function testRenderedUpdateStates() {
  let mode = "success";
  const success = {
    update_available: false,
    current_version: "7.0.0",
    latest_version: "7.0.0",
    checked_at: "2026-12-14T10:15:00Z",
    channel: "beta",
    release_url: "https://github.com/generalbots/generalbots/releases/tag/v7.0.0",
  };
  const boot = bootAboutUpdate({
    config: {
      name: "General Bots",
      version: "7.0.0",
      build_date: "2026-12-01",
      commit: "abc1234",
      edition: "desktop",
      path: "/home/alice/private",
      token: "tok_live_123",
      email: "alice@example.com",
      customer: "ACME",
    },
    lastInfo: {
      update_available: false,
      checked_at: "2026-11-30T08:00:00Z",
      channel: "stable",
    },
    onCheck() {
      if (mode === "failure") return Promise.reject(new Error("offline"));
      return Promise.resolve(success);
    },
  });
  await flush(40);

  const document = boot.document;
  const channel = document.getElementById("about-summary-channel");
  const lastCheck = document.getElementById("about-summary-last-check");
  const status = document.getElementById("about-update-status");

  check(channel.textContent === "Stable" && channel.dataset.channel === "stable",
    "the observed update channel is rendered in the summary");
  check(lastCheck.textContent.indexOf("2026-11-30") >= 0 &&
    lastCheck.textContent !== "Never",
    "the last successful check renders its real timestamp");

  boot.sandbox.GBAboutUpdate.check();
  await flush(20);
  check(channel.textContent === "Beta" && channel.dataset.channel === "beta",
    "a successful check renders the channel reported by the release feed");
  check(lastCheck.textContent.indexOf("2026-12-14") >= 0,
    "a successful check advances the last verified timestamp");
  check(status.dataset.state === "current" && /up to date/i.test(status.textContent),
    "an up-to-date response is distinct from an unavailable check");

  mode = "failure";
  boot.sandbox.GBAboutUpdate.check();
  await flush(20);
  check(status.dataset.state === "unavailable",
    "a failed check is shown as unavailable");
  check(/could not check/i.test(status.textContent) &&
    /Last verified/i.test(status.textContent) &&
    /2026-12-14/.test(status.textContent),
    "a failed check keeps the dated last successful verification");
  check(!/up to date|is the latest|latest version/i.test(status.textContent),
    "a failed check never claims the software is the latest");
  check(channel.textContent === "Beta" &&
    lastCheck.textContent.indexOf("2026-12-14") >= 0,
    "a failed check does not erase the channel or last success");

  document.getElementById("about-copy-diagnostics").click();
  document.getElementById("about-diagnostics-copy").click();
  await flush(4);
  const payload = boot.copiedText() ||
    document.getElementById("about-diagnostics-text").textContent;
  check(payload.indexOf("Update channel: beta") >= 0 &&
    payload.indexOf("Last verified update check:") >= 0 &&
    payload.indexOf("2026-12-14") >= 0,
    "the copied support summary includes channel and last verified check");
  for (const secret of ["/home/alice/private", "tok_live_123", "alice@example.com",
    "ACME", "userAgent", "deviceId", "customer content"]) {
    check(payload.indexOf(secret) === -1,
      "the copied support summary excludes " + secret);
  }

  const cold = bootAboutUpdate({
    config: { name: "General Bots", version: "7.0.0" },
    lastInfo: null,
    onCheck() { return Promise.reject(new Error("offline")); },
  });
  await flush(30);
  check(cold.document.getElementById("about-summary-last-check").textContent === "Never",
    "an absent verified check renders Never instead of a made-up date");
  cold.sandbox.GBAboutUpdate.check();
  await flush(20);
  const coldStatus = cold.document.getElementById("about-update-status");
  check(coldStatus.dataset.state === "unavailable" &&
    /Last verified: Never/.test(coldStatus.textContent) &&
    !/up to date|is the latest/i.test(coldStatus.textContent),
    "a failed first check stays unavailable with Never");
}

(async function main() {
  try {
    await testRenderedUpdateStates();
  } catch (error) {
    console.error("issue_3471_offline behavior harness failed: " +
      (error && error.stack ? error.stack : error));
    process.exitCode = 1;
    return;
  }
  console.log("issue_3471_offline: " + passed + " checks passed");
})();
