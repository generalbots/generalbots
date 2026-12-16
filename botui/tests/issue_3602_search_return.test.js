"use strict";

/*
 * #3602 — comparing similar search results and returning to the same search.
 *
 * The shipped `gb-search.js` runs against an offline DOM with a controlled
 * fetch. These checks pin the distinction line, the keyboard and touch
 * preview, state retention while opening a result, restoration on focus/Back,
 * stale-result and denied states, and an identity change clearing the search.
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("./lib/mini_dom.js");

const ROOT = path.join(__dirname, "..", "..");
const SOURCE = path.join(ROOT, "botui/ui/suite/js/gb-search.js");

let passed = 0;
let failed = 0;

function check(condition, label) {
  if (condition) passed += 1;
  else {
    failed += 1;
    console.error("FAIL " + label);
  }
}

async function settle(rounds) {
  for (let i = 0; i < (rounds || 12); i += 1) await Promise.resolve();
}

const document = createDocument();
document.readyState = "loading";
const input = document.createElement("input");
input.id = "gb-global-search";
document.body.appendChild(input);

let timers = [];
let fetchQueue = [];
const fetchCalls = [];
const storageWrites = [];
const focusTargets = [];

const sandbox = {
  window: null,
  document,
  console,
  String,
  Object,
  Array,
  Math,
  Date,
  JSON,
  RegExp,
  Promise,
  encodeURIComponent,
  parseInt,
  setTimeout: (fn) => { timers.push(fn); return timers.length; },
  clearTimeout: () => { timers = []; },
  fetch: (url, options) => {
    fetchCalls.push({ url, options });
    return Promise.resolve().then(() => fetchQueue.shift() || {
      status: 200,
      ok: true,
      json: () => Promise.resolve({ results: [] }),
    });
  },
  localStorage: {
    getItem: () => null,
    setItem: (key, value) => { storageWrites.push({ key, value }); },
  },
};
sandbox.window = sandbox;
const windowListeners = {};
sandbox.addEventListener = (type, listener) => {
  (windowListeners[type] || (windowListeners[type] = [])).push(listener);
};
sandbox.dispatchEvent = (event) => {
  (windowListeners[event.type] || []).slice().forEach((listener) => listener(event));
};
sandbox.GBUiOrchestrator = {
  focusEntity: (record) => focusTargets.push(record),
};
sandbox.gbT = (key, fallback, params) => {
  let text = fallback || key;
  if (params) {
    Object.keys(params).forEach((name) => {
      text = text.split("{" + name + "}").join(String(params[name]));
      text = text.split("{ $" + name + " }").join(String(params[name]));
    });
  }
  return text;
};

sandbox.GBSession = { user: { organizationId: "org-1" } };
vm.createContext(sandbox);
vm.runInContext(fs.readFileSync(SOURCE, "utf8"), sandbox, { filename: "gb-search.js" });
check(!!sandbox.GBUniversalSearch && typeof sandbox.GBUniversalSearch.mount === "function",
  "module exposes GBUniversalSearch.mount");
sandbox.GBUniversalSearch.mount(input);
const panel = () => document.getElementById("gb-search-panel");
const runTimers = () => { while (timers.length) timers.shift()(); };

async function search(query, response) {
  input.value = query;
  input.dispatchEvent({ type: "input", target: input, preventDefault() {}, stopPropagation() {} });
  fetchQueue.push(response);
  runTimers();
  await settle();
}

(async function main() {
  const duplicates = {
    status: 200,
    ok: true,
    json: () => Promise.resolve({
      results: [
        { id: "p1", app: "people", type: "person", title: "Acme", subtitle: "CRM" },
        { id: "x2", app: "xrm", type: "contact", title: "Acme", subtitle: "Billing", url: "/suite/xrm.html" },
        { id: "d3", app: "drive", type: "file", title: "Quarterly plan with a very long localized name that must not be truncated in preview", subtitle: "Finance / 2026", url: "/suite/drive.html" },
      ],
    }),
  };

  await search("ac", duplicates);
  check(!!panel(), "search renders a panel");
  const rows = panel().querySelectorAll(".gb-search-result");
  check(rows.length === 3, "duplicate titles from two apps produce three rows, got " + rows.length);
  const labels = rows.map((row) => row.getAttribute("aria-label"));
  check(labels[0].indexOf("Acme") !== -1 && labels[0].indexOf("People") !== -1 && labels[0].indexOf("Person") !== -1,
    "first row names the record, app and type in its accessible label");
  check(labels[1].indexOf("XRM") !== -1 && labels[1].indexOf("Billing") !== -1,
    "second row carries a different concise distinction");
  check(labels[0] !== labels[1], "two identically titled records stay distinguishable without hover");
  check(panel().innerHTML.indexOf("gb-search-distinction") !== -1, "distinction is visible, not hover-only");

  // Keyboard preview: Space reveals the full title and a way back.
  input.dispatchEvent({ type: "keydown", key: " ", target: input, preventDefault() {}, stopPropagation() {} });
  check(panel().querySelector(".gb-search-preview"), "Space opens the keyboard preview");
  check(/Acme/.test(panel().querySelector(".gb-search-preview-title").textContent),
    "preview shows the full title");
  check(panel().innerHTML.indexOf("Back to results") !== -1, "preview offers a return action");
  input.dispatchEvent({ type: "keydown", key: "Escape", target: input, preventDefault() {}, stopPropagation() {} });
  check(!panel().querySelector(".gb-search-preview"), "Escape from the preview returns to results");

  // Touch/click preview follows the same contract.
  const preview = panel().querySelector("[data-preview]");
  check(!!preview, "every result offers a pointer/touch preview control");
  preview.click();
  check(!!panel().querySelector(".gb-search-preview"), "tapping the preview control opens the same panel");
  panel().querySelector("[data-preview-close]").click();
  check(!panel().querySelector(".gb-search-preview"), "tapping Back closes the preview");

  // Open a result, then return: query, selection and scroll must survive.
  panel().scrollTop = 140;
  input.dispatchEvent({ type: "keydown", key: "Enter", target: input, preventDefault() {}, stopPropagation() {} });
  check(panel().style.display === "none", "opening a result hides the panel");
  check(focusTargets.length === 1 && focusTargets[0].id === "p1", "opening focuses the intended record once");
  check(input.value === "ac", "opening a result keeps the query");

  const afterReturn = {
    status: 200,
    ok: true,
    json: () => Promise.resolve({
      results: [
        { id: "x2", app: "xrm", type: "contact", title: "Acme", subtitle: "Billing", url: "/suite/xrm.html" },
        { id: "d3", app: "drive", type: "file", title: "Quarterly plan with a very long localized name that must not be truncated in preview", subtitle: "Finance / 2026", url: "/suite/drive.html" },
      ],
    }),
  };
  fetchQueue.push(afterReturn);
  sandbox.dispatchEvent({ type: "focus" });
  await settle();
  check(panel().style.display === "block", "returning re-opens the same search");
  check(input.value === "ac", "returning keeps the query text");
  check(panel().scrollTop === 140, "returning restores the scroll position");
  check(panel().querySelectorAll(".gb-search-result").length === 2, "returning revalidates the same result set");
  check(panel().innerHTML.indexOf("no longer available") !== -1, "a result deleted meanwhile is called out");
  check(focusTargets.length === 1, "returning does not repeat the open operation");

  // Denied access is an explicit state, not an empty result list.
  await search("secret", { status: 403, ok: false });
  check(/do not have access/.test(panel().innerHTML), "denied access is explained");
  check(panel().querySelectorAll(".gb-search-result").length === 0, "denied access renders no results");

  // A long localized label is never clipped in the preview.
  await search("plan", {
    status: 200,
    ok: true,
    json: () => Promise.resolve({ results: [
      { id: "d3", app: "drive", type: "file", title: "Quarterly plan with a very long localized name that must not be truncated in preview", subtitle: "Finance / 2026", url: "/suite/drive.html" },
    ] }),
  });
  input.dispatchEvent({ type: "keydown", key: " ", target: input, preventDefault() {}, stopPropagation() {} });
  check(panel().querySelector(".gb-search-preview-title").textContent ===
    "Quarterly plan with a very long localized name that must not be truncated in preview",
  "preview shows the complete long title");

  // Switching organization clears the search instead of leaking the old one.
  sandbox.GBSession = { user: { organizationId: "org-2" } };
  input.dispatchEvent({ type: "focus", target: input, preventDefault() {}, stopPropagation() {} });
  await settle();
  check(input.value === "", "an identity change clears the query");
  check(panel().innerHTML === "", "an identity change clears the result evidence");

  check(storageWrites.every((entry) => String(entry.value).indexOf("ac") === -1 && String(entry.value).indexOf("plan") === -1),
    "private query text is never written to storage");
  check(fetchCalls.every((call) => call.url.indexOf("/api/ui/search?q=") === 0),
    "query text only travels in the authorized search request");

  console.log(passed + " passed, " + failed + " failed");
  if (failed) process.exitCode = 1;
})();
