#!/usr/bin/env node
"use strict";
/*
 * #4112 — Tickets · preview an SLA escalation with the next owner, the
 * acknowledgment deadline and the fallback.
 *
 * Offline checks only: no server, no network, no browser. The module runs in a
 * vm sandbox over the tiny suite DOM, so the real episode reducer and the real
 * renderer are exercised against a fixed service clock:
 *
 *   - one transition for repeated requests/refreshes and competing acks;
 *   - a late ack expires to the fallback instead of replacing an acceptor;
 *   - a public reply ends the first-response episode, an internal note does not;
 *   - resolve/reopen swap the obligation without resetting history or the
 *     original customer deadline;
 *   - the panel leaves queue filters, focus targets and unsent text alone;
 *   - the rendered panel keeps status/aria/time semantics and 44 px targets;
 *   - all ten catalogues carry the new keys (English + pt-BR long labels).
 *
 * Run: node botui/ui/suite/tests/issue_4112_escalation_preview_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const SOURCE = "botui/ui/suite/tickets/tickets-escalation.js";
const MODEL = "botui/ui/suite/tickets/tickets-escalation-model.js";
const T0 = Date.UTC(2026, 11, 15, 12, 0, 0);
const MINUTE = 60000;
let passed = 0;
let failed = 0;

function check(name, fn) {
  try {
    fn();
    passed += 1;
    console.log("[PASS] " + name);
  } catch (error) {
    failed += 1;
    console.log("[FAIL] " + name + " :: " + error.message);
  }
}

function fragment(overrides) {
  const data = Object.assign({
    case: "case-1", obligation: "first_response", revision: "p1",
    trigger: "first_response_at_risk", owner: "agent@example.com",
    next: "tier-1", fallback: "tier-2", ack: "5",
    ackDue: "2026-12-15T12:05:00Z", customer: "2026-12-15T16:00:00Z"
  }, overrides || {});
  return '<section class="ticket-escalation" id="ticket-escalation" role="group" ' +
    'aria-label="Escalation preview" data-escalation-case="' + data.case + '" ' +
    'data-escalation-obligation="' + data.obligation + '" ' +
    'data-escalation-policy-revision="' + data.revision + '" ' +
    'data-escalation-trigger="' + data.trigger + '" ' +
    'data-escalation-owner="' + data.owner + '" ' +
    'data-escalation-next-team="' + data.next + '" ' +
    'data-escalation-fallback-team="' + data.fallback + '" ' +
    'data-escalation-ack-minutes="' + data.ack + '" ' +
    'data-escalation-ack-due-at="' + data.ackDue + '" ' +
    'data-escalation-customer-deadline="' + data.customer + '" ' +
    'data-escalation-coverage="unavailable" data-escalation-state="idle">' +
    '<p class="ticket-escalation-state" role="status" aria-live="polite">Ready</p></section>';
}

function boot() {
  const document = createDocument();
  const listeners = {};
  const sandbox = {
    document, console, Date, Number, isFinite, JSON, Math, Object, Array, String, RegExp
  };
  sandbox.window = sandbox;
  sandbox.gbT = (key, fallback) => fallback;
  sandbox.gbFormatDateTime = (value) => "fmt:" + new Date(value).toISOString();
  sandbox.gbCurrentUser = { email: "agent@example.com" };
  sandbox.addEventListener = (type, listener) => {
    (listeners[type] || (listeners[type] = [])).push(listener);
  };
  sandbox.dispatchEvent = (event) => {
    (listeners[event.type] || []).slice().forEach((listener) => listener(event));
  };
  vm.createContext(sandbox);
  vm.runInContext(read(MODEL), sandbox, { filename: MODEL });
  vm.runInContext(read(SOURCE), sandbox, { filename: SOURCE });
  assert.ok(sandbox.GBTicketsEscalation, "module exported its API");

  const host = document.createElement("aside");
  host.id = "ticket-escalation-host";
  host.className = "ticket-escalation-host";
  host.hidden = true;
  document.body.appendChild(host);
  sandbox.GBTicketsEscalation.setClock(() => T0);
  return { document, sandbox, host, api: sandbox.GBTicketsEscalation };
}

function episodeAt(api, overrides) {
  const plan = Object.assign({
    caseId: "case-1", obligation: "first_response", policyRevision: "p1",
    trigger: "first_response_at_risk", owner: "agent@example.com",
    nextTeam: "tier-1", fallbackTeam: "tier-2", ackMinutes: 5,
    customerDeadline: Date.UTC(2026, 11, 15, 16, 0, 0)
  }, overrides || {});
  return api.createEpisode(plan);
}

const env = boot();
const { document, sandbox, host, api } = env;

check("the preview renders the policy, coverage, owner and fallback", () => {
  host.innerHTML = fragment();
  const episode = api.enhance(host, T0);
  const model = api.preview(episode, T0);
  assert.strictEqual(host.hidden, false);
  assert.strictEqual(host.getAttribute("data-escalation-state"), "idle");
  assert.strictEqual(model.trigger, "first_response_at_risk");
  assert.strictEqual(model.ownerUntilAcceptance, "agent@example.com");
  assert.strictEqual(model.nextTeam, "tier-1");
  assert.strictEqual(model.fallbackTeam, "tier-2");
  assert.strictEqual(model.ackDueAt, T0 + 5 * MINUTE);
  assert.strictEqual(model.customerDeadline, Date.UTC(2026, 11, 15, 16, 0, 0));
  const section = host.querySelector(".ticket-escalation");
  assert.ok(section.querySelector('[data-i18n="tickets-escalation-trigger"]'));
  assert.ok(section.querySelector('[data-i18n="tickets-escalation-ack-deadline"]'));
  assert.ok(section.querySelector('[data-i18n="tickets-escalation-fallback"]'));
  assert.strictEqual(section.querySelector('[data-coverage="unavailable"]').textContent.includes("second-line"), true);
});

check("readPlan keys the episode by case, obligation and policy revision", () => {
  host.innerHTML = fragment();
  const plan = api.readPlan(host.querySelector(".ticket-escalation"));
  assert.strictEqual(plan.caseId, "case-1");
  assert.strictEqual(plan.obligation, "first_response");
  assert.strictEqual(plan.policyRevision, "p1");
  assert.strictEqual(api.episodeKey("case-1", "first_response", "p1"), "case-1|first_response|p1");
});

check("request starts a five-minute acknowledgment window, idempotently", () => {
  let episode = episodeAt(api);
  episode = api.transition(episode, "request", T0, { owner: "agent@example.com" });
  assert.strictEqual(episode.state, "requested");
  assert.strictEqual(episode.ackDueAt, T0 + 5 * MINUTE);
  const again = api.transition(episode, "request", T0 + 1000, { owner: "agent@example.com" });
  assert.strictEqual(again, episode, "a repeated request is the same object");
  assert.strictEqual(again.history.length, 1, "one requested transition only");
  const refreshed = api.transition(episode, "refresh", T0 + MINUTE);
  assert.strictEqual(refreshed, episode, "refresh before the deadline is a no-op");
});

check("competing acknowledgments cannot replace the accepted agent", () => {
  let episode = api.transition(episodeAt(api), "request", T0, { owner: "agent@example.com" });
  const accepted = api.transition(episode, "acknowledge", T0 + MINUTE, { owner: "agent@example.com" });
  assert.strictEqual(accepted.state, "accepted");
  assert.strictEqual(accepted.acceptedBy, "agent@example.com");
  const competing = api.transition(accepted, "acknowledge", T0 + 2 * MINUTE, { owner: "other@example.com" });
  assert.strictEqual(competing, accepted, "a second ack is ignored");
  assert.strictEqual(competing.acceptedBy, "agent@example.com");
});

check("an acknowledgment at the deadline expires to the fallback", () => {
  let episode = api.transition(episodeAt(api), "request", T0, { owner: "agent@example.com" });
  const late = api.transition(episode, "acknowledge", T0 + 5 * MINUTE, { owner: "agent@example.com" });
  assert.strictEqual(late.state, "expired");
  assert.strictEqual(late.acceptedBy, "");
  assert.strictEqual(late.owner, "tier-2");
  assert.strictEqual(late.reason, "ack_timeout");
  assert.strictEqual(late.customerDeadline, Date.UTC(2026, 11, 15, 16, 0, 0));
  const refreshed = api.transition(late, "refresh", T0 + 6 * MINUTE);
  assert.strictEqual(refreshed, late, "refreshing an expired episode repeats nothing");
});

check("ownership is revalidated before an acknowledgment advances", () => {
  let episode = api.transition(episodeAt(api), "request", T0, { owner: "agent@example.com" });
  const stranger = api.transition(episode, "acknowledge", T0 + MINUTE, { owner: "other@example.com" });
  assert.strictEqual(stranger, episode, "a non-owner cannot accept");
  const eligible = api.transition(episode, "acknowledge", T0 + MINUTE,
    { owner: "tier-1", team: "tier-1" });
  assert.strictEqual(eligible.state, "accepted");
});

check("a public reply ends first response; an internal note does not", () => {
  let episode = api.transition(episodeAt(api), "request", T0, { owner: "agent@example.com" });
  const note = api.transition(episode, { type: "note", internal: true }, T0 + MINUTE);
  assert.strictEqual(note, episode, "an internal note changes nothing");
  const internalRespond = api.transition(episode, { type: "respond", internal: true }, T0 + MINUTE);
  assert.strictEqual(internalRespond, episode, "an internal note cannot close the episode");
  const publicReply = api.transition(episode, { type: "respond", internal: false }, T0 + MINUTE);
  assert.strictEqual(publicReply.state, "superseded");
  assert.strictEqual(publicReply.reason, "public_response");
  assert.strictEqual(publicReply.customerDeadline, episode.customerDeadline);
});

check("resolve switches to the resolution obligation without resetting history", () => {
  let episode = api.transition(episodeAt(api), "request", T0, { owner: "agent@example.com" });
  episode = api.transition(episode, "acknowledge", T0 + MINUTE, { owner: "agent@example.com" });
  const before = episode.history.length;
  const resolved = api.transition(episode, "resolve", T0 + 2 * MINUTE);
  assert.strictEqual(resolved.obligation, "resolution");
  assert.strictEqual(resolved.state, "resolved");
  assert.strictEqual(resolved.history.length, before + 1);
  assert.strictEqual(resolved.customerDeadline, episode.customerDeadline);
  const reopened = api.transition(resolved, "reopen", T0 + 3 * MINUTE);
  assert.strictEqual(reopened.obligation, "first_response");
  assert.strictEqual(reopened.state, "idle");
  assert.strictEqual(reopened.history.length, before + 2);
  assert.strictEqual(reopened.customerDeadline, episode.customerDeadline);
});

check("reassignment supersedes the pending request; accepted stays accepted", () => {
  let episode = api.transition(episodeAt(api), "request", T0, { owner: "agent@example.com" });
  const moved = api.transition(episode, "reassign", T0 + MINUTE, { owner: "other@example.com" });
  assert.strictEqual(moved.state, "requested");
  assert.strictEqual(moved.owner, "other@example.com");
  assert.strictEqual(moved.previousOwner, "agent@example.com");
  assert.strictEqual(moved.ackDueAt, T0 + 6 * MINUTE);
  assert.ok(moved.history.some((item) => item.event === "superseded"));
  const accepted = api.transition(episode, "acknowledge", T0 + MINUTE, { owner: "agent@example.com" });
  const locked = api.transition(accepted, "reassign", T0 + 2 * MINUTE, { owner: "other@example.com" });
  assert.strictEqual(locked, accepted, "a reassignment cannot replace an accepted agent");
});

check("rendering keeps queue filters and unsent reply text untouched", () => {
  const filter = document.createElement("button");
  filter.setAttribute("data-scope", "at_risk");
  filter.setAttribute("aria-pressed", "true");
  const textarea = document.createElement("textarea");
  textarea.value = "unsent draft";
  document.body.appendChild(filter);
  document.body.appendChild(textarea);
  host.innerHTML = fragment();
  const episode = api.enhance(host, T0);
  api.render(host, api.transition(episode, "request", T0, { owner: "agent@example.com" }), T0);
  assert.strictEqual(filter.getAttribute("aria-pressed"), "true");
  assert.strictEqual(textarea.value, "unsent draft");
  assert.strictEqual(document.activeElement, null);
});

check("the panel is a status region with accessible deadline times", () => {
  host.innerHTML = fragment();
  const episode = api.transition(api.enhance(host, T0), "request", T0, { owner: "agent@example.com" });
  api.render(host, episode, T0);
  const status = host.querySelector(".ticket-escalation-state");
  assert.strictEqual(status.getAttribute("role"), "status");
  assert.strictEqual(status.getAttribute("aria-live"), "polite");
  assert.ok(host.querySelector(".ticket-escalation[role='group']"));
  const times = host.querySelectorAll("time[datetime]");
  assert.ok(times.length >= 2, "ack and customer deadlines are exposed as <time>");
  assert.strictEqual(times[0].getAttribute("datetime"), new Date(T0 + 5 * MINUTE).toISOString());
  assert.strictEqual(times[1].getAttribute("datetime"), "2026-12-15T16:00:00.000Z");
});

check("the shipped panel meets the 44 px and width contracts", () => {
  const css = read("botui/ui/suite/tickets/tickets-escalation.css");
  assert.ok(css.includes("min-height: 44px"));
  assert.ok(css.includes("min-width: 44px"));
  assert.ok(css.includes("box-shadow: var(--id-focus)"));
  assert.ok(css.includes("overflow-x: hidden"));
  assert.ok(css.includes("width: min(27rem, calc(100vw - (var(--id-space-4) * 2)))"));
  assert.ok(css.includes("@media (max-width: 480px)"));
  assert.ok(css.includes("font-family: var(--id-font-sans)"));
});

check("the route, cache-busted assets and host are wired", () => {
  const routes = read("botserver/crates/bottickets/src/ui/html_escape.rs");
  const module = read("botserver/crates/bottickets/src/ui/escalation_preview.rs");
  const page = read("botui/ui/suite/tickets/tickets.html");
  assert.ok(routes.includes('"/api/ui/tickets/:id/escalation"'));
  assert.ok(routes.includes("get(handle_escalation_preview)"));
  assert.ok(module.includes("pub(super) async fn handle_escalation_preview"));
  assert.ok(module.includes("data-escalation-ack-minutes"));
  assert.ok(module.includes("data-escalation-customer-deadline"));
  assert.ok(module.includes("data-escalation-owner"));
  assert.ok(module.includes("data-escalation-fallback-team"));
  assert.ok(module.includes("tickets-escalation-coverage-unavailable"));
  assert.ok(module.includes('role=\\"status\\" aria-live=\\"polite\\"'));
  assert.ok(module.includes("response_deadline <= resolution_deadline"));
  assert.ok(module.includes("customer_deadline: resolution_deadline"));
  assert.ok(page.includes("tickets-escalation-model.js?v=1"));
  assert.ok(page.includes("tickets-escalation.js?v=1"));
  assert.ok(page.includes("tickets-escalation.css?v=1"));
  assert.ok(page.includes('id="ticket-escalation-host"'));
});

check("open() targets the escalation endpoint through htmx", () => {
  const ajax = [];
  sandbox.htmx = { ajax(method, url, options) { ajax.push({ method, url, options }); } };
  const form = document.createElement("form");
  form.className = "comment-form";
  form.setAttribute("data-ticket-id", "case-9");
  const detail = document.createElement("div");
  detail.id = "ticket-detail";
  detail.appendChild(form);
  document.body.appendChild(detail);
  api.open("case-9");
  assert.strictEqual(ajax.length, 1);
  assert.strictEqual(ajax[0].method, "GET");
  assert.strictEqual(ajax[0].url, "/api/ui/tickets/case-9/escalation");
  assert.strictEqual(ajax[0].options.target, document.getElementById("ticket-escalation-host"));
  delete sandbox.htmx;
});

check("a successful Resolve moves the open episode to the resolution obligation", () => {
  host.innerHTML = fragment({ case: "case-res" });
  const key = api.episodeKey("case-res", "first_response", "p1");
  api.episodes[key] = api.transition(api.enhance(host, T0), "request", T0,
    { owner: "agent@example.com" });
  const button = document.createElement("button");
  button.setAttribute("hx-put", "/api/tickets/case-res/resolve");
  document.body.dispatchEvent({
    type: "htmx:afterRequest",
    detail: { successful: true, elt: button }
  });
  const view = api.preview(api.episodes[key], T0 + MINUTE);
  assert.strictEqual(view.obligation, "resolution");
  assert.strictEqual(view.state, "resolved");
  assert.strictEqual(
    host.querySelector(".ticket-escalation").getAttribute("data-escalation-state"), "resolved");
});

check("every locale carries the escalation keys", () => {
  const keys = [
    "title", "label", "open", "trigger", "trigger-first-response",
    "trigger-resolution", "obligation", "obligation-first-response",
    "obligation-resolution", "owner", "next-owner", "next-team",
    "ack-deadline", "customer-deadline", "fallback", "fallback-note",
    "coverage", "coverage-unavailable", "request", "acknowledge", "refresh",
    "close", "unassigned", "state-idle", "pending", "overdue", "accepted",
    "expired", "superseded", "resolved", "timeline", "event-requested",
    "event-accepted", "event-expired", "event-superseded", "event-resolved",
    "event-reopened"
  ];
  LOCALES.forEach((locale) => {
    const catalog = read("botlib/locales/" + locale + "/suite-tickets-escalation.ftl");
    keys.forEach((key) => {
      const match = new RegExp("^tickets-escalation-" + key + "\\s*=\\s*(.+)$", "m").exec(catalog);
      assert.ok(match, locale + " missing tickets-escalation-" + key);
      assert.ok(match && match[1].trim().length > 0, locale + " has empty " + key);
    });
  });
  const english = read("botlib/locales/en/suite-tickets-escalation.ftl");
  const portuguese = read("botlib/locales/pt-BR/suite-tickets-escalation.ftl");
  const enCoverage = /^tickets-escalation-coverage-unavailable\s*=\s*(.+)$/m.exec(english)[1];
  const ptCoverage = /^tickets-escalation-coverage-unavailable\s*=\s*(.+)$/m.exec(portuguese)[1];
  assert.ok(ptCoverage.length > enCoverage.length, "pt-BR keeps a long coverage label");
});

check("the module keeps no hardcoded status string outside gbT", () => {
  const source = read(SOURCE) + read(MODEL);
  assert.ok(source.includes('t("tickets-escalation-label"'));
  assert.ok(source.includes('"tickets-escalation-pending"'));
  assert.ok(source.includes("window.gbT"));
  assert.strictEqual(/innerHTML\s*=\s*"[^"]*Escalation preview"/.test(source), false);
});

if (failed > 0) {
  console.log(failed + " check(s) failed, " + passed + " passed");
  process.exit(1);
}
console.log("all #4112 checks passed (" + passed + ")");
