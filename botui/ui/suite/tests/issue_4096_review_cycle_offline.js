#!/usr/bin/env node
"use strict";

/*
 * #4096 — "Start new cycle" suggested Q7 in July and Q12 in December.
 *
 * The shipped HR modules run in a vm sandbox: the cycle suggestion is derived
 * from the local calendar quarter (or the organization's declared period and
 * label), the prompt stays editable, cancelling sends nothing and reopening
 * recomputes the current default. Twelve months, zone boundaries around
 * Dec 31 / Jan 1, a non-calendar fiscal year, a custom cycle name and the
 * English/pt-BR copy are covered, plus the ten locale catalogues.
 *
 * Run: node botui/ui/suite/tests/issue_4096_review_cycle_offline.js
 */
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require(path.resolve(__dirname, "../../../tests/lib/mini_dom.js"));

const ROOT = path.resolve(__dirname, "../../../..");
const passed = { count: 0 };
const failed = { count: 0, labels: [] };

function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}
function check(condition, label) {
  if (condition) {
    passed.count += 1;
    console.log("  ok   " + label);
    return;
  }
  failed.count += 1;
  failed.labels.push(label);
  console.log("  FAIL " + label);
}
function flush(rounds) {
  let chain = Promise.resolve();
  for (let i = 0; i < (rounds || 8); i += 1) {
    chain = chain.then(() => new Promise((resolve) => setImmediate(resolve)));
  }
  return chain;
}
function jsonResponse(body) {
  return {
    ok: true,
    status: 200,
    json: async () => body,
    text: async () => JSON.stringify(body)
  };
}
function storage(seed) {
  const map = new Map(Object.entries(seed || {}));
  return {
    getItem: (key) => (map.has(key) ? map.get(key) : null),
    setItem: (key, value) => map.set(key, String(value)),
    removeItem: (key) => map.delete(key)
  };
}

/* Catalogue emulation: the same keys the shipped hr-cycle.ftl files define. */
const CATALOG = {
  en: {
    "hr-review-suggestion": "{quarter} {year} review",
    "hr-review-quarter-label": "Q{number}",
    "hr-review-cycle-name-prompt": "Review cycle name:",
    "hr-review-started": "Review cycle started",
    "hr-review-start-failed": "Failed to start review"
  },
  "pt-BR": {
    "hr-review-suggestion": "Revisão {quarter} {year}",
    "hr-review-quarter-label": "T{number}",
    "hr-review-cycle-name-prompt": "Nome do ciclo de avaliação:",
    "hr-review-started": "Ciclo de avaliação iniciado",
    "hr-review-start-failed": "Falha ao iniciar o ciclo de avaliação"
  }
};

function makeHr(options) {
  const settings = options || {};
  const doc = createDocument();
  doc.body.innerHTML = read("botui/ui/suite/hr/hr.html");
  doc.readyState = "complete";
  doc.cookie = "";

  const requests = [];
  const prompts = [];
  const feedback = [];
  const translationKeys = [];
  let fetchFailure = null;
  let locale = settings.locale || "en";

  function gbT(key, fallback, params) {
    translationKeys.push(key);
    const table = CATALOG[locale] || CATALOG.en;
    let text = Object.prototype.hasOwnProperty.call(table, key) ? table[key] : fallback;
    if (typeof text !== "string") text = fallback;
    if (params) {
      text = Object.keys(params).reduce(
        (value, name) => value.split("{" + name + "}").join(String(params[name])),
        text
      );
    }
    return text;
  }

  function fetchStub(url, requestOptions) {
    const opts = requestOptions || {};
    if (fetchFailure) {
      const failure = fetchFailure;
      fetchFailure = null;
      return Promise.reject(failure);
    }
    requests.push({ url: String(url), options: opts });
    if (String(url).indexOf("/performance") !== -1) {
      return Promise.resolve(jsonResponse({ review_cycles: [], goals: [] }));
    }
    return Promise.resolve(jsonResponse({}));
  }

  const win = {
    __gbHr: {},
    gbT: gbT,
    __GB_SESSION__: { role: "admin" },
    GBModal: {
      prompt(message, value, onOk) {
        prompts.push({ message: message, value: value, onOk: onOk });
        return Promise.resolve(null);
      }
    },
    location: { href: "" },
    getGBAccessToken: () => null,
    localStorage: storage(settings.zone ? { "gb-timezone": settings.zone } : null),
    GBAppLifecycle: { begin() {} },
    addEventListener() {},
    fetch: fetchStub
  };
  win.window = win;

  const sandbox = {
    window: win,
    document: doc,
    console: { log: console.log, error: console.error, warn: () => {} },
    fetch: fetchStub,
    localStorage: win.localStorage,
    GBAppLifecycle: win.GBAppLifecycle,
    gbT: gbT,
    GBModal: win.GBModal,
    URL: { createObjectURL: () => "", revokeObjectURL() {} },
    Blob: function Blob() {},
    setTimeout: () => 0,
    clearTimeout: () => {}
  };
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);

  vm.runInContext(read("botui/ui/suite/hr/modules/01_state_utils.js"), sandbox, {
    filename: "hr/modules/01_state_utils.js"
  });
  const app = win.__gbHr;
  app.showFeedback = (message, type) => feedback.push({ message: message, type: type });
  app.loadStats = () => { app.statsReloads = (app.statsReloads || 0) + 1; };
  app.loadTraining = async () => {};
  app.loadPayroll = async () => {};
  let performanceReloads = 0;
  app.loadPerformance = async () => { performanceReloads += 1; };
  vm.runInContext(read("botui/ui/suite/hr/modules/04_recruitment.js"), sandbox, {
    filename: "hr/modules/04_recruitment.js"
  });

  return {
    app: app,
    doc: doc,
    prompts: prompts,
    requests: requests,
    feedback: feedback,
    translationKeys: translationKeys,
    setLocale(value) { locale = value; },
    failNextFetch(error) { fetchFailure = error; },
    performanceReloads() { return performanceReloads; }
  };
}

function suggest(hr, date, settings) {
  hr.prompts.length = 0;
  hr.app.cycleSettings = settings || {};
  hr.app.cycleNow = () => date;
  hr.app.startReview();
  return hr.prompts[hr.prompts.length - 1];
}

async function run() {
  const hr = makeHr();
  const { app } = hr;

  check(typeof app.reviewCycleDraft === "function" &&
    typeof app.reviewCyclePromptLabel === "function",
    "the shipped utils module exports the cycle-date helpers");

  /* ── Every month of 2026 maps to the calendar quarter ──────────────────── */
  for (let month = 0; month < 12; month += 1) {
    const date = new Date(Date.UTC(2026, month, 15, 12, 0, 0));
    const prompt = suggest(hr, date, { timeZone: "UTC" });
    const quarter = Math.floor(month / 3) + 1;
    check(prompt && prompt.value === "Q" + quarter + " 2026 review",
      "month " + (month + 1) + " suggests Q" + quarter + " 2026 review");
  }

  /* Quarter boundaries and the submitted calendar dates. */
  const q4 = app.reviewCycleDraft(new Date(Date.UTC(2026, 11, 15)));
  check(q4.startDate === "2026-10-01" && q4.endDate === "2026-12-31",
    "a December draft covers the whole October–December quarter");
  const q1 = app.reviewCycleDraft(new Date(Date.UTC(2026, 0, 15)));
  check(q1.startDate === "2026-01-01" && q1.endDate === "2026-03-31",
    "a January draft covers the whole January–March quarter");

  /* ── Zone boundaries: Dec 31 / Jan 1 in different zones ────────────────── */
  const newYearInstant = new Date("2026-01-01T02:30:00Z");
  const saoPaulo = suggest(hr, newYearInstant, { timeZone: "America/Sao_Paulo" });
  check(saoPaulo.value === "Q4 2025 review",
    "23:30 on Dec 31 in São Paulo still suggests Q4 2025");
  const tokyo = suggest(hr, newYearInstant, { timeZone: "Asia/Tokyo" });
  check(tokyo.value === "Q1 2026 review",
    "11:30 on Jan 1 in Tokyo suggests Q1 2026");
  const invalidZone = suggest(hr, new Date(Date.UTC(2026, 6, 15)), { timeZone: "Not/AZone" });
  check(invalidZone.value === "Q3 2026 review",
    "an unknown time zone falls back to the host calendar quarter");

  /* The suite time-zone preference is the fallback when no cycle zone is set. */
  const zoned = makeHr({ zone: "America/Sao_Paulo" });
  const zonedPrompt = suggest(zoned, newYearInstant, null);
  check(zonedPrompt.value === "Q4 2025 review",
    "the saved gb-timezone preference decides the local date");
  check(zoned.app.reviewCycleDraft(newYearInstant).startDate === "2025-10-01",
    "the saved time zone also decides the suggested start date");

  /* ── A non-calendar fiscal year declared by the organization ───────────── */
  const fiscal = { timeZone: "UTC", startMonth: 4, monthsPerPeriod: 3, label: "{period}º período {year}" };
  const fiscalAugust = suggest(hr, new Date(Date.UTC(2026, 7, 15)), fiscal);
  check(fiscalAugust.value === "2º período 2026",
    "an April fiscal year labels its July period as period 2 of 2026");
  const fiscalDraft = app.reviewCycleDraft(new Date(Date.UTC(2026, 7, 15)));
  check(fiscalDraft.startDate === "2026-07-01" && fiscalDraft.endDate === "2026-09-30",
    "the fiscal period still submits the real quarter dates");
  const fiscalFebruary = suggest(hr, new Date(Date.UTC(2026, 1, 15)), fiscal);
  check(fiscalFebruary.value === "4º período 2025",
    "January 2026 belongs to period 4 of fiscal year 2025");
  const halves = { timeZone: "UTC", startMonth: 7, monthsPerPeriod: 6, label: "H{period} FY{year}" };
  const halvesJanuary = suggest(hr, new Date(Date.UTC(2026, 0, 15)), halves);
  check(halvesJanuary.value === "H2 FY2025",
    "a July-start half-year labels January as the second half of FY2025");
  const halvesDraft = app.reviewCycleDraft(new Date(Date.UTC(2026, 0, 15)));
  check(halvesDraft.startDate === "2026-01-01" && halvesDraft.endDate === "2026-06-30",
    "the half-year draft submits January 1 to June 30");

  /* ── A custom cycle name is used verbatim, dates still computed ─────────── */
  const custom = suggest(hr, new Date(Date.UTC(2026, 6, 15)), {
    timeZone: "UTC",
    name: "Ciclo anual 2026"
  });
  check(custom.value === "Ciclo anual 2026",
    "an organization-provided cycle name becomes the suggestion");
  const customDraft = app.reviewCycleDraft(new Date(Date.UTC(2026, 6, 15)));
  check(customDraft.startDate === "2026-07-01" && customDraft.endDate === "2026-09-30",
    "a custom cycle name keeps the calendar quarter dates");

  /* ── Rename, cancel without a request, reopen with the current default ──── */
  const july = new Date(Date.UTC(2026, 6, 15));
  const julyPrompt = suggest(hr, july, { timeZone: "UTC" });
  check(julyPrompt.message === "Review cycle name:",
    "the prompt label is a catalogue key in English");
  const before = hr.requests.length;
  await julyPrompt.onOk("   ");
  await flush(4);
  check(hr.requests.length === before,
    "an empty name cancels without sending a request");
  await julyPrompt.onOk(null);
  await flush(4);
  check(hr.requests.length === before,
    "cancelling the prompt sends no request");
  await julyPrompt.onOk("  Renamed cycle  ");
  await flush(6);
  const posted = hr.requests.filter((request) => request.url.indexOf("/review-cycles") !== -1);
  check(posted.length === 1, "a renamed cycle posts exactly one review cycle");
  const body = posted.length ? JSON.parse(posted[0].options.body) : {};
  check(body.name === "Renamed cycle",
    "the trimmed user name is the one submitted");
  check(body.start_date === "2026-07-01" && body.end_date === "2026-09-30",
    "the renamed cycle keeps the July quarter dates");
  check(hr.translationKeys.indexOf("hr-review-started") !== -1 &&
    hr.feedback.some((entry) => entry.message === "Review cycle started" && entry.type === "success"),
    "the success message is localized and announced");
  check(hr.performanceReloads() === 1 && app.statsReloads === 1,
    "a started cycle reloads the performance list and dashboard stats");

  /* Reopening recomputes the default: the clock moved to Q4. */
  const reopened = suggest(hr, new Date(Date.UTC(2026, 10, 15)), { timeZone: "UTC" });
  check(reopened.value === "Q4 2026 review",
    "reopening after cancelling shows the new current default");
  check(julyPrompt.value !== reopened.value,
    "the reopened suggestion is not a stale copy of the first prompt");

  /* Failure feedback stays localized and no cycle is invented. */
  const october = suggest(hr, new Date(Date.UTC(2026, 9, 15)), { timeZone: "UTC" });
  hr.failNextFetch(Object.assign(new Error("API error: 503"), { status: 503 }));
  await october.onOk("Q4 2026 review");
  await flush(6);
  check(hr.translationKeys.indexOf("hr-review-start-failed") !== -1 &&
    hr.feedback.some((entry) => entry.message === "Failed to start review" && entry.type === "error"),
    "a failed start renders the localized failure message");

  /* ── pt-BR copy: quarter label, suggestion and prompt ──────────────────── */
  hr.setLocale("pt-BR");
  const ptPrompt = suggest(hr, new Date(Date.UTC(2026, 6, 15)), { timeZone: "UTC" });
  check(ptPrompt.value === "Revisão T3 2026",
    "pt-BR July reads Revisão T3 2026 (not Q7)");
  check(ptPrompt.message === "Nome do ciclo de avaliação:",
    "pt-BR asks for the cycle name in Portuguese");
  const ptDecember = suggest(hr, new Date(Date.UTC(2026, 11, 15)), { timeZone: "UTC" });
  check(ptDecember.value === "Revisão T4 2026",
    "pt-BR December reads Revisão T4 2026 (not Q12)");
  const ptCancelBefore = hr.requests.length;
  await ptDecember.onOk("");
  await flush(4);
  check(hr.requests.length === ptCancelBefore,
    "pt-BR cancelling also sends no request");

  /* ── Source shape: no month concatenation survives ─────────────────────── */
  const recruitment = read("botui/ui/suite/hr/modules/04_recruitment.js");
  const utils = read("botui/ui/suite/hr/modules/01_state_utils.js");
  check(recruitment.indexOf("getMonth() + 1") === -1 &&
    recruitment.indexOf("'Q'") === -1,
    "startReview no longer concatenates the one-based month to Q");
  check(recruitment.indexOf("reviewCycleDraft()") !== -1 &&
    recruitment.indexOf("start_date") !== -1 && recruitment.indexOf("end_date") !== -1,
    "startReview derives the name and submits the cycle dates");
  check(/Math\.floor\(\(monthIndex - startMonth \+ 12\) % 12 \/ monthsPerPeriod\) \+ 1/.test(utils),
    "the quarter is floor(monthIndex / 3) + 1 (shifted by the fiscal start month)");

  /* ── All ten catalogues carry the same keys and placeholders ───────────── */
  const locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
  const keys = ["hr-review-suggestion", "hr-review-quarter-label",
    "hr-review-cycle-name-prompt", "hr-review-started", "hr-review-start-failed"];
  const placeholders = (value) => (value.match(/\{([a-z]+)\}/g) || []).sort().join(",");
  for (const locale of locales) {
    const source = read("botlib/locales/" + locale + "/hr-cycle.ftl");
    const missing = keys.filter((key) => !new RegExp("^" + key + "\\s*=", "m").test(source));
    check(missing.length === 0, locale + "/hr-cycle.ftl defines every review-cycle key");
    check(placeholders(source.match(/^hr-review-suggestion\s*=\s*(.*)$/m)[1]) === "{quarter},{year}",
      locale + " suggests the name from {quarter} and {year}");
    check(placeholders(source.match(/^hr-review-quarter-label\s*=\s*(.*)$/m)[1]) === "{number}",
      locale + " labels the quarter from {number}");
    check(!/auto-/.test(source) && !/\{\s*\$/.test(source),
      locale + " uses no auto keys and no Fluent variables");
  }
  const ptSuggestion = read("botlib/locales/pt-BR/hr-cycle.ftl");
  check(/hr-review-quarter-label = T\{number\}/.test(ptSuggestion),
    "pt-BR labels quarters with T (T3, T4)");
  const enSuggestion = read("botlib/locales/en/hr-cycle.ftl");
  check(/hr-review-suggestion = \{quarter\} \{year\} review/.test(enSuggestion),
    "English renders the whole suggestion through the catalogue");

  console.log("\n" + passed.count + " passed, " + failed.count + " failed");
  if (failed.count) {
    failed.labels.forEach((label) => console.log("  FAILED: " + label));
    process.exitCode = 1;
  }
}

run().catch((error) => {
  console.error(error);
  console.log("\n" + passed.count + " passed, " + (failed.count + 1) + " failed");
  process.exit(1);
});
