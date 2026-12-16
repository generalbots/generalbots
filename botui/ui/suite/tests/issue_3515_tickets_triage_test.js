"use strict";
/*
 * #3515 — SLA triage queue and focused case pane contract.
 * Run: node botui/ui/suite/tests/issue_3515_tickets_triage_test.js
 *
 * Offline checks only: the queue markup and its filters, the reply route that
 * returns the rendered case instead of comment JSON, and the catalogue keys in
 * all ten locales.
 */
var fs = require("fs");
var path = require("path");

var ROOT = path.resolve(__dirname, "../../../..");
var fails = 0;

function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

function check(name, fn) {
  try {
    fn();
    console.log("[PASS] " + name);
  } catch (error) {
    fails += 1;
    console.log("[FAIL] " + name + " :: " + error.message);
  }
}

function assert(condition, message) {
  if (!condition) throw new Error(message || "assertion failed");
}

var server = read("botserver/crates/bottickets/src/ui/sla_queue.rs");
var routes = read("botserver/crates/bottickets/src/ui/html_escape.rs");
var detail = read("botserver/crates/bottickets/src/ui/handle_tickets_cards.rs");
var reply = read("botserver/crates/bottickets/src/ui/reply.rs");
var css = read("botui/ui/suite/tickets/tickets-triage.css");
var queueJs = read("botui/ui/suite/tickets/tickets-queue.js");
var pane = read("botui/ui/suite/tickets/tickets-pane.js");
var partial = read("botui/ui/suite/tickets/partials/sla.html");
var page = read("botui/ui/suite/tickets/tickets.html");

check("the SLA queue is ordered by the first unmet deadline", function () {
  assert(server.indexOf("response_deadline") >= 0, "response deadline");
  assert(server.indexOf("resolution_deadline") >= 0, "resolution deadline");
  assert(server.indexOf("entry.deadline") >= 0, "sorts by deadline");
  assert(server.indexOf("AT_RISK_MINUTES") >= 0, "at-risk window");
});

check("the queue renders breached, at-risk and on-track states", function () {
  ["breached", "at_risk", "on_track"].forEach(function (state) {
    assert(server.indexOf('"' + state + '"') >= 0, state);
  });
  assert(css.indexOf(".sla-queue-item[data-state=\"breached\"]") >= 0, "breached style");
  assert(css.indexOf(".sla-queue-item[data-state=\"at_risk\"]") >= 0, "at-risk style");
});

check("the queue row opens the focused case pane", function () {
  assert(server.indexOf("sla-queue-open") >= 0, "open button");
  assert(server.indexOf("data-ticket-id") >= 0, "ticket id on the button");
  assert(queueJs.indexOf("window.selectTicket") >= 0, "calls selectTicket");
  assert(queueJs.indexOf("sla-queue-item") >= 0, "selects the queue row");
});

check("the SLA panel loads the queue fragment and can refresh it", function () {
  assert(partial.indexOf("/api/ui/tickets/sla/queue") >= 0, "queue endpoint");
  assert(partial.indexOf("hx-trigger=\"load\"") >= 0, "loads on open");
  assert(queueJs.indexOf("refreshSlaQueue") >= 0, "refresh helper");
});

check("reply posts through the UI route and returns the rendered case", function () {
  assert(routes.indexOf("/api/ui/tickets/:id/comments") >= 0, "route");
  assert(routes.indexOf(".post(handle_ticket_reply)") >= 0, "POST handler");
  assert(reply.indexOf("crate::add_comment") >= 0, "writes the comment");
  assert(reply.indexOf("handle_ticket_detail") >= 0, "re-renders the case");
  assert(reply.indexOf("internal_flag") >= 0, "string-safe checkbox");
  assert(detail.indexOf("data-ticket-id") >= 0, "form carries the ticket id");
});

check("the pane distinguishes reply from internal note and never auto-posts", function () {
  assert(pane.indexOf("tickets-audience-reply") >= 0, "reply audience");
  assert(pane.indexOf("tickets-audience-internal") >= 0, "internal audience");
  assert(pane.indexOf('document.addEventListener("submit", onSubmitCapture, true)') >= 0,
    "claims the submit in the capture phase, before htmx");
  assert(pane.indexOf('"Content-Type": "application/json"') >= 0, "posts JSON");
  assert(pane.indexOf("is_internal: internal") >= 0, "sends a boolean");
  assert(page.indexOf('id="ticket-detail" hx-ext="json-enc"') >= 0,
    "the rendered form also falls back to json-enc");
  assert(pane.indexOf("gbLogError") >= 0, "logs a failed save");
});

var locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
var keys = [
  "tickets-sla-queue", "tickets-sla-queue-hint", "tickets-sla-refresh",
  "tickets-queue-label", "tickets-queue-all", "tickets-queue-breached",
  "tickets-queue-at-risk", "tickets-queue-on-track", "tickets-queue-empty",
  "tickets-queue-response-due", "tickets-queue-resolution-due",
  "tickets-queue-assigned", "tickets-send-reply", "tickets-save-note",
  "tickets-saving", "tickets-reply-failed"
];

check("every locale carries the queue and reply keys", function () {
  locales.forEach(function (locale) {
    var catalog = read("botlib/locales/" + locale + "/suite-apps-extra.ftl");
    keys.forEach(function (key) {
      assert(new RegExp("^" + key + "\\s*=", "m").test(catalog), locale + " " + key);
    });
  });
});

if (fails > 0) {
  console.log(fails + " check(s) failed");
  process.exit(1);
}
console.log("all #3515 checks passed");
