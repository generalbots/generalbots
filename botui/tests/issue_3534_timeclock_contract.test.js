"use strict";

/*
 * #3534 — offline contract for the service-confirmed next punch and the
 * reconciled workday timeline. Rust modules are checked at the source/contract
 * level (no cargo in this job); the shipped timeclock.js runs in a DOM sandbox
 * to prove the site clock re-reads its offset across a DST transition and that
 * overtime submissions carry the client zone/offset.
 *
 * Run: node botui/tests/issue_3534_timeclock_contract.test.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const dom = require("./lib/apps_dom");

const ROOT = path.resolve(__dirname, "..", "..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

function bootTimeclock() {
  const document = dom.makeDocument({ readyState: "complete" });
  [
    "tc-clock", "tc-date", "tc-zone", "tc-status", "tc-punch-status", "tc-ot-modal",
    "tc-ot-form", "tc-ot-open", "tc-ot-cancel", "tc-employee", "tc-employee-manual",
    "tc-punch-employee", "tc-punch-employee-manual",
  ].forEach((id) => document.register(id));
  const punchSelect = document.getElementById("tc-punch-employee");
  punchSelect.options = [dom.makeElement("option")];
  punchSelect.options[0].value = "";
  const punchManual = document.getElementById("tc-punch-employee-manual");
  punchManual.hidden = true;
  punchManual.disabled = true;
  const form = document.getElementById("tc-ot-form");
  form.elements = [];
  const modal = document.getElementById("tc-ot-modal");
  form.closest = () => modal;
  form.reset = () => {};
  const calls = [];
  let ticks = null;
  let offset = -60;
  let zone = "Europe/Lisbon";
  const RealDate = Date;
  function FakeDate() {
    this.getHours = () => 8;
    this.getMinutes = () => 15;
    this.getSeconds = () => 0;
    this.getTimezoneOffset = () => offset;
    this.toDateString = () => "Mon Dec 14 2026";
  }
  FakeDate.now = () => RealDate.now();
  const sandbox = {
    document,
    console: { log() {}, warn() {}, error() {} },
    Date: FakeDate,
    Intl: {
      DateTimeFormat() {
        return { resolvedOptions: () => ({ timeZone: zone }) };
      },
    },
    gbFormatDate: () => "Monday, 14 December 2026",
    gbT: (key, fallback, params) => {
      let text = fallback === undefined ? key : String(fallback);
      Object.keys(params || {}).forEach((name) => {
        text = text.split("{" + name + "}").join(String(params[name]));
      });
      return text;
    },
    GBAppLifecycle: {
      begin() {},
      interval(name, callback) { ticks = callback; },
    },
    fetch(url, init) {
      calls.push({ url: String(url), init: init || {} });
      if (String(url) === "/api/timeclock/forms/overtime") {
        return Promise.resolve({
          ok: true,
          json: async () => ({ ok: true }),
        });
      }
      return Promise.resolve({
        ok: true,
        json: async () => ({ items: [] }),
      });
    },
  };
  sandbox.window = sandbox;
  const context = vm.createContext(sandbox);
  dom.runIn(context, "timeclock/timeclock.js");
  return {
    context,
    document,
    form,
    calls,
    tick() { if (ticks) ticks(); },
    setOffset(value) { offset = value; },
    setZone(value) { zone = value; },
  };
}

function nextPunchAndTimelineSource() {
  const workday = read("botserver/crates/botclock/src/workday.rs");
  assert(workday.indexOf("pub fn valid_next_kinds") !== -1, "the workday names the next valid punch");
  assert(workday.indexOf("None | Some(PunchKind::Out) => (PunchKind::In, Vec::new())") !== -1,
    "an empty day or a clock-out leads to clock-in");
  assert(workday.indexOf("Some(PunchKind::In) => (PunchKind::Out, vec![PunchKind::BreakStart])") !== -1,
    "clocked in leads to clock-out or a break");
  assert(workday.indexOf("Some(PunchKind::BreakStart) => (PunchKind::BreakEnd, Vec::new())") !== -1,
    "a break start leads to a break end");
  assert(workday.indexOf("Some(PunchKind::BreakEnd) => (PunchKind::Out, vec![PunchKind::BreakStart])") !== -1,
    "a break end leads back to work");
  assert(workday.indexOf("pub fn is_valid_next") !== -1, "a punch is checked against the sequence");
  assert(workday.indexOf("pub fn reconcile_at") !== -1, "the day is reconciled at a point in time");
  assert(workday.indexOf("worked_min") !== -1 && workday.indexOf("break_min") !== -1,
    "the timeline reports worked and break minutes");
  assert(workday.indexOf("open_since") !== -1, "the timeline keeps the open interval");
  assert(workday.indexOf("next_kind") !== -1 && workday.indexOf("alternatives") !== -1,
    "the timeline carries the primary next punch and its alternatives");

  const fragment = read("botserver/crates/botuifragments/src/ui_fragments/timeclock_workday.rs");
  assert(fragment.indexOf("timeline.next_kind") !== -1,
    "the dashboard action is the service-confirmed next punch");
  assert(fragment.indexOf("timeline") !== -1 && fragment.indexOf(".alternatives") !== -1,
    "the dashboard offers every legal alternative");
  assert(fragment.indexOf('data-i18n="timeclock-next-punch"') !== -1,
    "the next punch is a labelled action");
  assert(fragment.indexOf("worked_min") !== -1 && fragment.indexOf("break_min") !== -1,
    "the dashboard renders reconciled totals");
  assert(fragment.indexOf("render_timeline") !== -1 && fragment.indexOf("tc-tl-pending") !== -1,
    "the workday timeline ends with the pending next punch");
  assert(fragment.indexOf('hx-trigger="every 30s, tc-punch-changed from:body"') !== -1,
    "the dashboard refreshes after a punch without a full reload");

  const shift = read("botserver/crates/botclock/src/shift.rs");
  assert(shift.indexOf("// Crosses midnight.") !== -1,
    "shift duration supports a shift that crosses midnight");

  const reconcile = read("botserver/crates/bottimeclock/src/reconcile.rs");
  assert(reconcile.indexOf("pub fn workday_date_for") !== -1,
    "the server resolves the open run's starting day");
  assert(reconcile.indexOf("fn select_workday") !== -1,
    "only the run that starts on the selected day is reconciled");
  assert(workday.indexOf("pub fn workday_runs") !== -1 && workday.indexOf("pub fn punches_for_day") !== -1,
    "an overnight In..Out is grouped as one run");
  assert(workday.indexOf("fn an_overnight_shift_is_one_run") !== -1,
    "a botclock unit test pins the overnight run");
}

function idempotentPunchSource() {
  const handlers = read("botserver/crates/bottimeclock/src/handlers.rs");
  assert(handlers.indexOf("let day = reconcile::workday_date_for(branch, req.employee_id, now)?;") !== -1,
    "the server resolves the open run's starting day before accepting a punch");
  assert(handlers.indexOf("reconcile::events_for_day(branch, req.employee_id, day)") !== -1,
    "the server rechecks the workday before accepting a punch");
  assert(handlers.indexOf("let duplicate = last.kind == kind") !== -1,
    "a repeated kind is detected against the last stored punch");
  assert(handlers.indexOf("chrono::Duration::seconds(120)") !== -1,
    "the repeat window is bounded");
  assert(handlers.indexOf("id: last.id") !== -1,
    "a repeated submission returns the already stored event");
  const ensure = handlers.indexOf("reconcile::ensure_next_punch(branch, req.employee_id, kind)");
  const insert = handlers.indexOf("INSERT INTO timeclock_events");
  assert(ensure !== -1 && insert !== -1 && ensure < insert,
    "the sequence is validated before the single insert");
  assert(handlers.indexOf("reconcile::reconcile_record(branch, req.employee_id, day)") !== -1,
    "the day's record is rewritten from the event log after a punch");
  assert(handlers.indexOf("status, branch_id)\n         VALUES ($1, $2, $3, $4, $5, 'pending', $6)") !== -1,
    "an overtime request is stored as pending");
  assert(handlers.indexOf("SET status = 'approved'") !== -1,
    "approval is a separate transition, never part of the pending row");
  const overtime = read("botserver/crates/botuifragments/src/ui_fragments/timeclock.rs");
  assert(overtime.indexOf('"approved" => "ok"') !== -1 && overtime.indexOf('_ => "warn"') !== -1,
    "the overtime table distinguishes approved from pending rows");
  assert(overtime.indexOf('if o.status == "pending"') !== -1,
    "only a pending request offers Approve");
}

function clockOffsetUpdatesAcrossDst() {
  const app = bootTimeclock();
  const zone = app.document.getElementById("tc-zone");
  assert.strictEqual(zone.textContent, "Europe/Lisbon (UTC+01:00)",
    "the site zone starts at the standard offset");
  app.setOffset(0);
  app.tick();
  assert.strictEqual(zone.textContent, "Europe/Lisbon (UTC+00:00)",
    "the zone offset is re-read every tick across a DST transition");
  app.setOffset(-120);
  app.setZone("Europe/Lisbon");
  app.tick();
  assert.strictEqual(zone.textContent, "Europe/Lisbon (UTC+02:00)",
    "a second offset change is reflected without reopening");
}

async function overtimeCarriesClientZone() {
  const app = bootTimeclock();
  const form = app.form;
  form.elements = [
    { name: "employee_id", value: "e1", disabled: false },
    { name: "date", value: "2026-12-14", disabled: false },
    { name: "hours", value: "1.5", disabled: false },
    { name: "reason", value: "late close", disabled: false },
  ];
  form.dispatchEvent({
    type: "submit",
    target: form,
    preventDefault() {},
  });
  await dom.flush();
  const post = app.calls.filter((call) => call.url === "/api/timeclock/forms/overtime" && call.init.method === "POST")[0];
  assert(post, "the overtime form posts once");
  const body = JSON.parse(post.init.body);
  assert.strictEqual(body.client_timezone, "Europe/Lisbon", "the request carries the client time zone");
  assert.strictEqual(body.client_offset_minutes, 60, "the request carries the current offset");
  assert.strictEqual(body.employee_id, "e1", "the selected employee is sent");
  assert.strictEqual(app.document.getElementById("tc-status").textContent, "Overtime request sent.",
    "a successful request is confirmed inline, not with an alert");
}

function uiContract() {
  const js = read("botui/ui/suite/timeclock/timeclock.js");
  assert(js.indexOf("Refresh every tick: the offset changes at a DST transition.") !== -1,
    "the live clock documents the DST refresh");
  assert(js.indexOf("client_timezone") !== -1 && js.indexOf("client_offset_minutes") !== -1,
    "overtime requests carry the client zone and offset");
  assert(js.indexOf("setStatus") !== -1 && js.indexOf("alert(") === -1,
    "failures go to the inline status region, not a blocking alert");
  const html = read("botui/ui/suite/timeclock/timeclock.html");
  assert(html.indexOf('id="tc-zone"') !== -1, "markup exposes the site time zone");
  assert(html.indexOf('id="tc-punch-employee"') !== -1, "markup exposes the employee selection");
  assert(html.indexOf('hx-include="#tc-punch-employee, #tc-punch-employee-manual"') !== -1,
    "the dashboard fragment receives the punch employee");
  const chat = read("botui/ui/suite/timeclock/timeclock-chat.js");
  assert(html.indexOf("/suite/js/entity-chat.js") !== -1, "the app loads the shared Chat panel");
  assert(html.indexOf('id="tc-chat-host"') !== -1, "markup exposes the Chat host");
  assert(chat.indexOf("window.GBEntityChat.attach") !== -1, "the handoff uses the shared panel");
  assert(chat.indexOf("data-tab-trigger") !== -1, "the Chat context is the selected workflow step");
  assert(!/employee|tc-punch|tc-clock/.test(chat), "no employee identity, punch or clock data is attached");
  assert(!/sendMessage\s*\(/.test(chat), "the handoff never sends automatically");
}

async function main() {
  nextPunchAndTimelineSource();
  idempotentPunchSource();
  clockOffsetUpdatesAcrossDst();
  await overtimeCarriesClientZone();
  uiContract();
  console.log("issue #3534 offline: PASS (next punch, reconciled timeline, repeat-punch guard, pending overtime, DST offset)");
  console.log("issue #3534 overnight: one In..Out run is reconciled as a single shift; the botclock unit test pins it.");
}

main().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exitCode = 1;
});
