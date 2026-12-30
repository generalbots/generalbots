"use strict";
/* #3680 — residual Calendar gaps: per-instance recurrence override storage,
   timezone record/local display, review inspector real-event resolution,
   explicit notifications, undo restoring the original slot, and Mail follow-up
   participant collection/forwarding.
 * Run: node botui/ui/suite/tests/issue_3680_calendar_recurrence_timezone_offline.js */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

(async function () {
  // ---- Server/server-side contract ------------------------------------
  const migration = read("botserver/migrations/7.0.8-calendar-recurrence-timezone/up.sql");
  assert(/ADD COLUMN IF NOT EXISTS timezone/.test(migration), "migration records event timezone");
  assert(/ADD COLUMN IF NOT EXISTS recurrence_original_start/.test(migration), "migration stores occurrence identity");
  assert(/idx_calendar_events_recurrence_original/.test(migration), "migration enforces one override per occurrence");
  const schema = read("botschema/src/calendar.rs");
  assert(/timezone -> Nullable<Varchar>/.test(schema) && /recurrence_original_start -> Nullable<Timestamptz>/.test(schema),
    "shared schema exposes timezone and override identity");
  const models = read("botserver/crates/botcalendar/src/models.rs");
  assert(/pub recurrence_scope: Option<String>/.test(models), "input carries instance-vs-series scope");
  assert(/alias = "original_start"/.test(models), "input accepts original_start alias");
  assert(/pub recurrence_original_start: Option<DateTime<Utc>>/.test(models), "event exposes override identity");
  const eventsHandler = read("botserver/crates/botcalendar/src/handlers/events.rs");
  assert(/parse_recurrence_scope/.test(eventsHandler) && /validate_timezone/.test(eventsHandler),
    "event handlers validate scope and timezone");
  assert(/apply_event_update/.test(eventsHandler), "update uses recurrence-aware helper");
  const recurrence = read("botserver/crates/botcalendar/src/recurrence.rs");
  assert(/upsert_instance_override/.test(recurrence), "per-instance override is created/updated");
  assert(/recurrence_id: Some\(previous\.recurrence_id\.unwrap_or\(previous\.id\)\)/.test(recurrence),
    "override links to its series");
  assert(/if !is_recurring\(previous\)/.test(recurrence) && /StatusCode::BAD_REQUEST/.test(recurrence),
    "server rejects instance scope for non-recurring events");
  assert(/requested != existing/.test(recurrence) && /original < previous\.start_time/.test(recurrence),
    "server validates original occurrence identity");
  const caldav = read("botserver/crates/botcalendar/src/convert.rs");
  assert(/recurrence_original_start: record\.recurrence_original_start/.test(caldav) &&
    /record\.metadata[\s\S]*?timezone/.test(caldav), "event mapping exposes timezone record and override identity");

  const followupServer = read("botserver/crates/botemail/src/thread_followup.rs");
  assert(/conversation_messages\(&pool, user_id, thread_uuid\)/.test(followupServer),
    "follow-up collects participants from the thread when the request omits them");
  assert(/participants\.is_empty\(\)[\s\S]*?normalized_followup_emails/.test(followupServer),
    "participant fallback is normalized and deduplicated");
  assert(/data-followup-participants="\{participants_attr\}"/.test(followupServer),
    "preview forwards the participant list to the destination");

  // ---- Review inspector resolves actual event + timezone + scope ------
  function makeDom() {
    const doc = { _ids: {}, readyState: "complete", activeElement: null };
    function El(tag) {
      this.tagName = String(tag || "div").toUpperCase();
      this.id = "";
      this.className = "";
      this.children = [];
      this.parentNode = null;
      this._text = "";
      this._attrs = {};
      this._listeners = {};
      this.hidden = false;
      this.dataset = {};
      this.classList = { add() {}, remove() {}, toggle() {}, contains() { return false; } };
    }
    Object.defineProperty(El.prototype, "id", {
      get() { return this._id || ""; },
      set(v) { this._id = String(v); doc._ids[this._id] = this; }
    });
    Object.defineProperty(El.prototype, "textContent", {
      get() { return this._text + this.children.map(c => c.textContent || "").join(" "); },
      set(v) { this._text = String(v); }
    });
    El.prototype.setAttribute = function (k, v) { this._attrs[k] = String(v); if (k === "id") this.id = v; };
    El.prototype.getAttribute = function (k) { return this._attrs[k] == null ? null : this._attrs[k]; };
    El.prototype.addEventListener = function (t, fn) { (this._listeners[t] = this._listeners[t] || []).push(fn); };
    El.prototype.appendChild = function (c) { c.parentNode = this; this.children.push(c); if (c.id) doc._ids[c.id] = c; return c; };
    El.prototype.removeChild = function (c) {
      this.children = this.children.filter(x => x !== c);
      if (c.id) delete doc._ids[c.id];
      c.parentNode = null;
    };
    El.prototype.focus = function () { doc.activeElement = this; };
    El.prototype.click = function () { (this._listeners.click || []).forEach(fn => fn({ target: this })); };
    doc.createElement = (tag) => new El(tag);
    doc.getElementById = (id) => doc._ids[id] || null;
    doc.body = new El("body");
    doc.documentElement = new El("html");
    doc.addEventListener = () => {};
    doc.removeEventListener = () => {};
    return { doc, El };
  }
  function allByClass(node, cls, out) {
    out = out || [];
    if (String(node.className || "").split(/\s+/).indexOf(cls) !== -1) out.push(node);
    (node.children || []).forEach(c => allByClass(c, cls, out));
    return out;
  }
  const dom = makeDom();
  let fetchCalls = 0;
  const actualEvent = {
    id: "e1", title: "Weekly sync", calendar_id: "cal-1",
    attendees: ["ana@example.com", "bo@example.com", "cy@example.com"],
    organizer: "owner@example.com", recurrence: "FREQ=WEEKLY",
    timezone: "America/New_York",
    start_time: "2026-12-30T15:00:00Z", end_time: "2026-12-30T16:00:00Z"
  };
  const win = {
    console, JSON, Object, String, Date, Math, RegExp, Promise, setTimeout, clearTimeout,
    Intl, isFinite, document: dom.doc,
    fetch: () => { fetchCalls += 1; return Promise.reject(new Error("must not fetch")); },
    gbT: (key, fallback, params) => {
      let text = fallback == null ? key : String(fallback);
      if (params) Object.keys(params).forEach(k => { text = text.split("{" + k + "}").join(String(params[k])); });
      return text;
    },
    CalendarPermissions: { isReadOnly: () => false, reason: () => "read only" },
    __calCS: {
      events: [
        actualEvent,
        { id: "e2", title: "Other", start_time: "2026-12-30T15:30:00Z", end_time: "2026-12-30T16:30:00Z" }
      ],
      calendars: [{ id: "cal-1", timezone: "America/New_York" }]
    }
  };
  win.window = win; win.globalThis = win;
  vm.createContext(win);
  vm.runInContext(read("botui/ui/suite/calendar/modules/13b_calendar_review.js"), win, { filename: "13b_calendar_review.js" });
  const review = win.CalendarReview;
  const promise = review.request({
    action: "time-change",
    event: { id: "e1", title: "Weekly sync", calendar_id: "cal-1", attendees: ["stale@example.com"], timezone: "UTC" },
    before: { start: "2026-12-30T15:00:00Z", end: "2026-12-30T16:00:00Z" },
    after: { start: "2026-12-30T16:00:00Z", end: "2026-12-30T17:00:00Z" },
    attendees: ["stale@example.com"]
  });
  assert(fetchCalls === 0, "opening review never sends");
  const inspector = dom.doc.getElementById("calendar-review-inspector");
  const text = inspector.textContent;
  assert(/3 guest\(s\) will be notified/.test(text), "participant count comes from the actual event");
  assert(/ana@example\.com/.test(text) && !/stale@example\.com/.test(text), "participants list comes from actual event data");
  assert(/America\/New_York/.test(text), "recorded timezone is shown");
  assert(/Overlaps with 1 existing event/.test(text), "conflict count comes from actual loaded events");
  const scopeSelects = allByClass(inspector, "calendar-review-scope");
  assert(scopeSelects.length === 1, "recurring event exposes instance-vs-series choice");
  const optionValues = scopeSelects[0].children.map(o => o.value);
  assert(optionValues.indexOf("instance") !== -1 && optionValues.indexOf("series") !== -1,
    "both instance and series choices exist");
  scopeSelects[0].value = "series";
  allByClass(inspector, "calendar-review-confirm")[0].click();
  assert((await promise) === true, "confirm resolves true");
  assert(review.lastScope() === "series", "selected recurrence scope is exposed to callers");
  assert(fetchCalls === 0, "confirm itself performs no network write");

  // ---- Timezone/scope payload + explicit notifications + undo ---------
  let reviewResolve = null;
  const reviewRequests = [];
  let askCalls = 0;
  const fetchRequests = [];
  const mod = { drawEvents() {}, loadEvents() {}, showEventPopup() {} };
  const persistDoc = { getElementById: () => null, addEventListener() {} };
  const persistWin = {
    console, JSON, Object, String, Date, Math, RegExp, Promise, setTimeout, clearTimeout,
    Intl, isFinite, document: persistDoc,
    __calCS: { events: [], calendars: [{ id: "cal-1", timezone: "America/New_York" }] },
    CalendarModule: mod,
    CalendarPermissions: { isReadOnly: () => false, reason: () => "" },
    CalendarReview: {
      request(options) {
        reviewRequests.push(options);
        return new Promise(resolve => { reviewResolve = resolve; });
      },
      lastScope() { return "instance"; },
      timezoneFor(options) {
        return (options && options.event && options.event.timezone) || "America/New_York";
      }
    },
    CalendarPrompt: {
      askNotify() { askCalls += 1; return Promise.resolve("always"); },
      toast() {}
    },
    CalendarSelect: { timezoneFor: () => "America/New_York" },
    fetch(url, options) {
      const body = JSON.parse(options.body);
      fetchRequests.push({ url, method: options.method, body });
      if (fetchRequests.length === 1) {
        return Promise.resolve({ ok: true, status: 200, json: async () => ({
          id: "override-1", start_time: body.start_time, end_time: body.end_time
        }) });
      }
      return Promise.resolve({ ok: true, status: 200, json: async () => ({
        id: body.id || "override-1", start_time: body.start_time, end_time: body.end_time
      }) });
    }
  };
  persistWin.window = persistWin; persistWin.globalThis = persistWin;
  vm.createContext(persistWin);
  vm.runInContext(read("botui/ui/suite/calendar/modules/10_calendar_persist.js"), persistWin, { filename: "10_calendar_persist.js" });
  const evt = {
    id: "series-1", title: "Weekly sync", calendar_id: "cal-1",
    attendees: ["ana@example.com"], recurrence: "FREQ=WEEKLY",
    timezone: "America/New_York",
    start_time: "2026-12-30T15:00:00Z", end_time: "2026-12-30T16:00:00Z"
  };
  const moving = persistWin.CalendarPersist.applyTimeChange(
    evt,
    new Date("2026-12-30T16:00:00Z"),
    new Date("2026-12-30T17:00:00Z"),
    { start: new Date("2026-12-30T15:00:00Z"), end: new Date("2026-12-30T16:00:00Z") }
  );
  assert(reviewRequests.length === 1 && reviewRequests[0].action === "time-change", "time change opens review");
  assert(fetchRequests.length === 0, "review open sends no PUT");
  assert(askCalls === 0, "no notification decision before confirm");
  reviewResolve(true);
  assert((await moving) === true, "confirmed move resolves true");
  assert(fetchRequests.length === 1, "confirmed move sends one PUT");
  const firstBody = fetchRequests[0].body;
  assert(firstBody.recurrence_scope === "instance", "instance choice sends recurrence_scope instance");
  assert(firstBody.recurrence_original_start === "2026-12-30T15:00:00.000Z", "instance sends original occurrence start");
  assert(firstBody.timezone === "America/New_York", "PUT records the timezone");
  assert(firstBody.notify === "always", "confirm explicitly sends chosen notification policy");
  assert(askCalls === 1, "notification prompt shown after confirmation");
  assert(persistWin.CalendarPersist.canUndo() === true, "move creates undo entry");
  persistWin.CalendarPersist.undoLast();
  await new Promise(resolve => setTimeout(resolve, 0));
  assert(fetchRequests.length === 2, "undo writes the original slot back");
  assert(reviewRequests.length === 1, "undo is quiet and does not reopen review");
  assert(askCalls === 1, "undo sends no notification prompt");
  const undoBody = fetchRequests[1].body;
  assert(undoBody.start_time === "2026-12-30T15:00:00.000Z" && undoBody.end_time === "2026-12-30T16:00:00.000Z",
    "undo restores original start and end");
  assert(undoBody.recurrence_scope === "instance" &&
    undoBody.recurrence_original_start === "2026-12-30T15:00:00.000Z", "undo restores the original occurrence");
  assert(undoBody.notify === "never", "undo never sends mail");

  // ---- Mail follow-up handoff forwards participants -------------------
  const handoffDoc = {
    createElement() {
      return { style: {}, setAttribute() {}, innerHTML: "", className: "" };
    },
    dispatchEvent() {},
    addEventListener() {},
    querySelector() { return null; }
  };
  const handoffWin = {
    console, JSON, Object, String, Date, Math, RegExp, Promise, setTimeout, clearTimeout,
    document: handoffDoc, gbT: (key, fallback, params) => {
      let text = fallback == null ? key : String(fallback);
      if (params) Object.keys(params).forEach(k => { text = text.split("{" + k + "}").join(String(params[k])); });
      return text;
    }
  };
  handoffWin.window = handoffWin; handoffWin.globalThis = handoffWin;
  vm.createContext(handoffWin);
  vm.runInContext(read("botui/ui/suite/js/mail-followup-handoff.js"), handoffWin, { filename: "mail-followup-handoff.js" });
  const handoff = handoffWin.GBMailFollowup;
  assert.deepStrictEqual(Array.from(handoff.participantsOf({ participants: ["A@x.com", "a@x.com", " b@x.com "] })),
    ["A@x.com", "b@x.com"], "handoff deduplicates participants");
  const description = handoff.contextDescription({ fromMail: "t1", title: "Budget", participants: ["a@x.com", "b@x.com"] });
  assert(/Participants: a@x\.com, b@x\.com/.test(description), "handoff context description lists participants");
  const banner = handoff.reviewBanner({ fromMail: "t1", title: "Budget", participants: ["a@x.com"] }, "calendar");
  assert(/a@x\.com/.test(banner.innerHTML), "review banner includes participants");
  const mailModule = read("botui/ui/suite/mail/modules/09_thread_context.js");
  assert(/function collectedParticipants/.test(mailModule) &&
    /participants: collectedParticipants\(container\)/.test(mailModule),
    "Mail follow-up collects and forwards participant list");

  console.log("issue 3680 calendar recurrence/timezone + mail participants: PASS");
})();
