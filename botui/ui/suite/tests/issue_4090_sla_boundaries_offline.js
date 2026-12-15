#!/usr/bin/env node
"use strict";
/*
 * #4090 — Tickets SLA deadlines are classified before minutes are rounded.
 *
 * Offline checks only: no server, no network, no browser. The Rust unit test
 * (botserver/crates/bottickets/src/ui/sla_queue_tests.rs) runs the fixed-clock
 * boundary matrix against queue_entry/render_entry; this file guards the parts
 * a Node run can exercise without cargo:
 *
 *   - the shipped queue filter keeps rendered counts, chronological order and
 *     the empty status region in sync for mixed fixtures;
 *   - sla_queue.rs classifies on the signed Duration and only rounds for the
 *     label (no whole-minute breach, no −0m);
 *   - the deadline is exposed as an accessible <time datetime> and localised
 *     by gbFormatDateTime;
 *   - the due-now and under-a-minute keys exist in all ten catalogues;
 *   - the fixed-clock boundary cases stay in the Rust regression;
 *   - tickets.html cache-busts the changed queue assets.
 *
 * Run: node botui/ui/suite/tests/issue_4090_sla_boundaries_offline.js
 */
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const WAIT_KEYS = [
  "tickets-queue-due-now",
  "tickets-queue-under-minute-left",
  "tickets-queue-under-minute-late"
];
let passed = 0;
let failed = 0;

function check(condition, label) {
  if (condition) { passed += 1; return; }
  failed += 1;
  console.log("FAIL: " + label);
}

function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

function sandboxFor(document) {
  const listeners = Object.create(null);
  const sandbox = {
    window: null, document, console, Date, JSON, Intl, Math, Number,
    Object, Array, String, RegExp,
    addEventListener(type, listener) {
      (listeners[type] || (listeners[type] = [])).push(listener);
    },
    dispatchEvent(event) {
      (listeners[event.type] || []).slice().forEach((listener) => listener.call(sandbox, event));
    }
  };
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  return sandbox;
}

/* A mixed fixture: chronological order is late-a, risk-a, track-a, late-b.
   States are the server's data-state attributes, exactly as sla_queue.rs
   renders them after hidden rows are emitted. */
function queueFixture() {
  const document = createDocument();
  document.body.innerHTML =
    '<div class="sla-queue" id="sla-queue-body" data-active-scope="all">' +
    '<div class="sla-queue-filters" role="group">' +
    '<button type="button" data-scope="all" aria-pressed="true">4</button>' +
    '<button type="button" data-scope="breached" aria-pressed="false">2</button>' +
    '<button type="button" data-scope="at_risk" aria-pressed="false">1</button>' +
    '<button type="button" data-scope="on_track" aria-pressed="false">1</button>' +
    '</div>' +
    '<p class="sla-queue-empty" role="status" aria-live="polite" hidden>Nothing</p>' +
    '<ol class="sla-queue-list">' +
    '<li class="sla-queue-item" data-id="late-a" data-state="breached">' +
    '<button class="sla-queue-open"><span class="sla-queue-meta">' +
    '<time datetime="2026-12-15T11:59:59Z">2026-12-15 11:59:59 UTC</time>' +
    '</span></button></li>' +
    '<li class="sla-queue-item" data-id="risk-a" data-state="at_risk">' +
    '<button class="sla-queue-open"><span class="sla-queue-meta">' +
    '<time datetime="2026-12-15T12:00:45Z">2026-12-15 12:00:45 UTC</time>' +
    '</span></button></li>' +
    '<li class="sla-queue-item" data-id="track-a" data-state="on_track">' +
    '<button class="sla-queue-open"><span class="sla-queue-meta">' +
    '<time datetime="2026-12-15T16:00:01Z">2026-12-15 16:00:01 UTC</time>' +
    '</span></button></li>' +
    '<li class="sla-queue-item" data-id="late-b" data-state="breached">' +
    '<button class="sla-queue-open"><span class="sla-queue-meta">' +
    '<time datetime="2026-12-15T12:01:00Z">2026-12-15 12:01:00 UTC</time>' +
    '</span></button></li>' +
    '</ol></div>';
  return document;
}

function visibleIds(document) {
  return document.querySelectorAll(".sla-queue-item")
    .filter((item) => !item.hidden)
    .map((item) => item.dataset.id);
}

function pressedScopes(document) {
  const pressed = [];
  document.querySelectorAll("[data-scope]").forEach((button) => {
    if (button.getAttribute("aria-pressed") === "true") pressed.push(button.dataset.scope);
  });
  return pressed;
}

const document = queueFixture();
let formatted = 0;
const sandbox = sandboxFor(document);
const formattedStub = function (value) {
  formatted += 1;
  return "formatted:" + String(value);
};
sandbox.gbFormatDateTime = formattedStub;
vm.runInContext(
  read("botui/ui/suite/tickets/tickets-queue.js"),
  sandbox,
  { filename: "tickets-queue.js" }
);

check(typeof sandbox.GBTicketsQueue.filter === "function", "queue module exposes filter");
check(typeof sandbox.GBTicketsQueue.refresh === "function", "queue module exposes refresh");

sandbox.GBTicketsQueue.filter("breached");
check(
  visibleIds(document).join(",") === "late-a,late-b",
  "breached keeps chronological order and hides at-risk/on-track rows"
);
check(pressedScopes(document).join(",") === "breached", "one filter is pressed");
check(document.querySelector(".sla-queue-empty").hidden, "empty region stays hidden with rows visible");

sandbox.GBTicketsQueue.filter("at_risk");
check(visibleIds(document).join(",") === "risk-a", "at-risk shows only its row");
check(document.querySelector(".sla-queue-empty").hidden, "empty region hidden for at-risk");

sandbox.GBTicketsQueue.filter("on_track");
check(visibleIds(document).join(",") === "track-a", "on-track shows only its row");

sandbox.GBTicketsQueue.filter("closed");
check(visibleIds(document).length === 0, "unknown scope hides every row");
check(!document.querySelector(".sla-queue-empty").hidden, "empty region appears when nothing matches");

sandbox.GBTicketsQueue.filter("all");
check(
  visibleIds(document).join(",") === "late-a,risk-a,track-a,late-b",
  "all restores the rendered chronological order"
);
check(document.querySelector(".sla-queue-empty").hidden, "empty region hidden for all");

/* Emulate HTMLTimeElement.dateTime (mini_dom stores the attribute only) and
   fire the swap hook the queue uses to localise the exposed deadline. */
const deadlineNodes = document.querySelectorAll("time[datetime]");
deadlineNodes.forEach((node) => {
  Object.defineProperty(node, "dateTime", { value: node.getAttribute("datetime") });
});
document.body.dispatchEvent({
  type: "htmx:afterSwap",
  detail: { target: document.getElementById("sla-queue-body") }
});
check(formatted === deadlineNodes.length, "swap localises every exposed deadline");
check(
  deadlineNodes[0].textContent === "formatted:2026-12-15T11:59:59Z",
  "exact deadline offer is passed to gbFormatDateTime"
);
sandbox.dispatchEvent({ type: "localeChanged" });
check(formatted === deadlineNodes.length * 2, "localeChanged re-formats exposed deadlines");

const server = read("botserver/crates/bottickets/src/ui/sla_queue.rs");
const rustTests = read("botserver/crates/bottickets/src/ui/sla_queue_tests.rs");
const page = read("botui/ui/suite/tickets/tickets.html");

check(!server.includes("remaining_minutes"), "classification no longer stores whole minutes");
check(server.includes("let remaining = deadline - now;"), "signed duration is kept");
check(server.includes("remaining < Duration::zero()"), "breach is strictly past the deadline");
check(server.includes("remaining <= Duration::minutes(AT_RISK_MINUTES)"), "risk boundary is exact");
check((server.match(/num_minutes\(/g) || []).length === 1, "num_minutes only rounds the label");
check(server.includes("fn render_remaining(remaining: Duration)"), "label renderer takes the duration");
check(server.includes("wait = render_remaining(entry.remaining)"), "row wait uses the renderer");
check(server.includes('data-i18n=\\"tickets-queue-due-now\\"'), "due-now label is localised");
check(server.includes("tickets-queue-under-minute-left"), "under-a-minute-left label exists");
check(server.includes("tickets-queue-under-minute-late"), "under-a-minute-late label exists");
check(server.includes('<time datetime=\\"{deadline}\\">'), "exact deadline is a <time> element");
check(server.includes("deadline_text = entry.deadline.format("), "deadline text is rendered");
check(server.includes("hidden = if visible"), "rows outside the scope are rendered hidden");
check(server.includes('role=\\"status\\" aria-live=\\"polite\\"'), "empty region is a status region");
check(
  server.indexOf("tickets-queue-due-now") < server.indexOf("match minutes"),
  "zero remaining is labelled before any minute rounding"
);

check(rustTests.includes("(false, 8, \"response\")"), "response target boundary fixture");
check(rustTests.includes("(true, 72, \"resolution\")"), "resolution target boundary fixture");
["(1, SlaState::AtRisk", "(45, SlaState::AtRisk", "(0, SlaState::AtRisk",
  "(-1, SlaState::Breached", "(14_400, SlaState::AtRisk", "(14_401, SlaState::OnTrack"
].forEach((fixture) => {
  check(rustTests.includes(fixture), "fixed-clock fixture " + fixture);
});
check(rustTests.includes("−0m"), "regression rejects a negative-zero label");

LOCALES.forEach((locale) => {
  const catalog = read("botlib/locales/" + locale + "/suite-apps-extra.ftl");
  WAIT_KEYS.forEach((key) => {
    const match = new RegExp("^" + key + "\\s*=\\s*(.+)$", "m").exec(catalog);
    check(Boolean(match), locale + " carries " + key);
    check(Boolean(match) && match[1].trim().length > 0, locale + " has a value for " + key);
  });
});

check(page.includes("tickets-queue.js?v=2"), "queue asset cache is busted");
check(page.includes("tickets-triage.css?v=2"), "triage stylesheet cache is busted");

if (failed > 0) {
  console.log(failed + " check(s) failed, " + passed + " passed");
  process.exit(1);
}
console.log("all #4090 checks passed (" + passed + ")");
