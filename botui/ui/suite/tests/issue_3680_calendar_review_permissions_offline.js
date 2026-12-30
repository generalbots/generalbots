"use strict";
/* #3680 — Calendar share permission, read-only UI/server enforcement and the
 * shared narrow review inspector (old/proposed local times + timezone,
 * organizer, attendee impact; no PUT/send on open/cancel).
 * Run: node botui/ui/suite/tests/issue_3680_calendar_review_permissions_offline.js */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

(async function () {
  // Server: permission exposed + typed read-only 403 enforced on writes.
  const sharing = read("botserver/crates/botcalendar/src/sharing.rs");
  assert(/pub\(crate\) fn normalize_share_permission/.test(sharing), "share permission normalized");
  assert(/"read" \| "read_only" \| "read-only" \| "readonly" \| "view" \| "viewer" => Some\("read"\)/.test(sharing),
    "read-only share spellings normalize to read");
  assert(/pub\(crate\) fn permission_for_caller/.test(sharing), "share permission resolved for caller");
  assert(/pub\(crate\) async fn ensure_calendar_writable/.test(sharing), "write guard exists");
  assert(/StatusCode::FORBIDDEN/.test(sharing) && /calendar_read_only/.test(sharing),
    "read-only writes answer typed 403 calendar_read_only");
  assert(/Some\("read"\)/.test(sharing), "read permission rejected");
  assert(/"error": self\.code[\s\S]*?"code": self\.code/.test(sharing), "typed error body carries code");

  const events = read("botserver/crates/botcalendar/src/handlers/events.rs");
  assert(/ensure_calendar_writable\(&state, &headers, calendar_id\)/.test(events),
    "create_event enforces writable calendar");
  assert(/ensure_calendar_writable\(&state, &headers, calendar_id\)\.await\?/.test(events),
    "update_event enforces writable calendar");
  assert(/CalendarWriteError/.test(events), "event handlers return typed write errors");
  const del = read("botserver/crates/botcalendar/src/handlers/delete_event.rs");
  assert(/permission_for_caller/.test(del) && /permission\.as_deref\(\) == Some\("read"\)/.test(del),
    "delete_event refuses read-only calendars");
  assert(/CalendarWriteError::read_only/.test(del), "delete answers typed read-only error");

  const calendarsHandler = read("botserver/crates/botcalendar/src/handlers/calendars.rs");
  assert(/effective_permission_for_caller/.test(calendarsHandler), "calendar list resolves caller permission");
  assert(/object\.insert\("permission"/.test(calendarsHandler) && /object\.insert\(\s*"read_only"/.test(calendarsHandler),
    "calendar list exposes permission and read_only");
  const uiList = read("botserver/crates/botcalendar/src/ui_list.rs");
  assert(/"permission": permission/.test(uiList) && /"read_only":/.test(uiList),
    "calendar API exposes permission and read_only");
  assert(/is_shared\.eq\(true\)/.test(sharing), "sharing marks calendar is_shared");

  // UI: read-only option + disabled controls with localized reason.
  const select = read("botui/ui/suite/calendar/modules/03_calendar_select.js");
  assert(/calendar-share-permission-read/.test(select), "read-only label localized on option");
  assert(/data-read-only/.test(select) && /data-permission/.test(select), "calendar option exposes permission");
  const perms = read("botui/ui/suite/calendar/modules/14_calendar_permissions.js");
  assert(/calendar-read-only-reason/.test(perms), "localized read-only reason shown");
  assert(/disableButton\(document\.getElementById\("edit-event"\), blocked\)/.test(perms) &&
    /disableButton\(document\.getElementById\("delete-event"\), blocked\)/.test(perms),
    "read-only popup disables edit/delete");
  assert(/form\.setAttribute\("data-readonly-blocked"/.test(perms) &&
    /button\[type="submit"\], button\.btn-primary/.test(perms),
    "read-only form disables primary submit");
  assert(/"calendar:event-opened"/.test(perms) && /applyPopup\(\)/.test(perms), "opening inspector re-applies permission");
  assert(!/fetch\([^)]*method:\s*["'](POST|PUT|DELETE)["']/.test(perms), "permission UI never sends writes");
  assert(/calendar-readonly-reason/.test(read("botui/ui/suite/calendar/calendar-review.css")),
    "narrow read-only reason styled");
  assert(/calendar-review\.css/.test(read("botui/ui/suite/calendar/calendar.html")),
    "review stylesheet linked");
  assert(/13b_calendar_review\.js/.test(read("botui/ui/suite/calendar/calendar.html")) &&
    /14_calendar_permissions\.js/.test(read("botui/ui/suite/calendar/calendar.html")),
    "review and permission modules loaded");

  // All change paths go through the shared review and guard read-only.
  assert(/CalendarReview\.request/.test(read("botui/ui/suite/calendar/modules/10_calendar_persist.js")),
    "drag/keyboard time change routes through CalendarReview");
  assert(/CalendarReview\.request/.test(read("botui/ui/suite/calendar/modules/05_popup_actions.js")),
    "edit form routes through CalendarReview");
  assert(/CalendarReview\.request/.test(read("botui/ui/suite/calendar/modules/calendar-more.js")),
    "create form routes through CalendarReview");
  assert(/CalendarReview\.request/.test(read("botui/ui/suite/calendar/modules/calendar-invite-prompt.js")),
    "quick create routes through CalendarReview");
  const persist = read("botui/ui/suite/calendar/modules/10_calendar_persist.js");
  assert(/CalendarPermissions\.isReadOnly\(evt\.calendar_id\)/.test(persist), "time-change guard refuses read-only");
  const direct = read("botui/ui/suite/calendar/modules/calendar-direct.js");
  assert(/CalendarPermissions\.isReadOnly\(evt\.calendar_id\)/.test(direct), "drag/keyboard guard refuses read-only");
  const popup = read("botui/ui/suite/calendar/modules/05_popup_actions.js");
  assert(/CalendarPermissions\.isReadOnly\(evt\.calendar_id\)/.test(popup), "edit guard refuses read-only");
  assert(/CalendarPermissions\.isReadOnly\(existing\.calendar_id\)/.test(popup), "delete guard refuses read-only");
  assert(/CalendarPermissions\.isReadOnly\(calendarId\)/.test(read("botui/ui/suite/calendar/modules/calendar-more.js")),
    "create form guard refuses read-only");
  assert(/CalendarPermissions\.isReadOnly\(values\.calendar\)/.test(read("botui/ui/suite/calendar/modules/calendar-invite-prompt.js")),
    "quick create guard refuses read-only");

  // Behavioral: review inspector shows required fields and only resolves on confirm.
  function makeDom() {
    const doc = { _ids: {}, _listeners: {}, readyState: "complete", activeElement: null };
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
      get() {
        return this._text + this.children.map(c => c.textContent || "").join(" ");
      },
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
  const win = {
    console, JSON, Object, String, Date, Math, RegExp, Promise, setTimeout, clearTimeout,
    Intl, document: dom.doc,
    fetch: () => { fetchCalls += 1; return Promise.reject(new Error("must not fetch")); },
    gbT: (key, fallback, params) => {
      let text = fallback == null ? key : String(fallback);
      if (params) Object.keys(params).forEach(k => { text = text.split("{" + k + "}").join(String(params[k])); });
      return text;
    },
    CalendarPermissions: {
      isReadOnly: () => false,
      reason: () => "read only"
    }
  };
  win.window = win; win.globalThis = win;
  vm.createContext(win);
  vm.runInContext(read("botui/ui/suite/calendar/modules/13b_calendar_review.js"), win, { filename: "13b_calendar_review.js" });
  const review = win.CalendarReview;
  assert(review, "CalendarReview exposed");
  const promise = review.request({
    action: "move",
    event: { id: "e1", title: "Planning", calendar_id: "cal-1", attendees: ["a@x", "b@x"] },
    before: { start: "2026-12-30T10:00:00Z", end: "2026-12-30T11:00:00Z" },
    after: { start: "2026-12-30T12:00:00Z", end: "2026-12-30T13:00:00Z" },
    organizer: "owner@example.com"
  });
  assert(fetchCalls === 0, "opening review inspector sends no request");
  const inspector = dom.doc.getElementById("calendar-review-inspector");
  assert(inspector, "inspector opened");
  const text = inspector.textContent;
  assert(/Previous time/.test(text) && /Proposed time/.test(text), "old and proposed times shown");
  assert(/Time zone:/.test(text), "timezone shown");
  assert(/Organizer: owner@example\.com/.test(text), "organizer shown");
  assert(/2 guest\(s\) will be notified/.test(text), "attendee impact shown");
  assert(/Nothing is saved or sent until you confirm/.test(text), "no-send hint shown");
  assert(allByClass(inspector, "calendar-review-confirm").length === 1, "one confirm action");
  allByClass(inspector, "calendar-review-cancel")[0].click();
  assert((await promise) === false, "cancel resolves false without writes");
  assert(fetchCalls === 0, "cancel sends no PUT/POST");

  const promise2 = review.request({
    action: "resize",
    event: { id: "e1", title: "Planning", calendar_id: "cal-1", attendees: [] },
    before: { start: "2026-12-30T10:00:00Z", end: "2026-12-30T11:00:00Z" },
    after: { start: "2026-12-30T10:00:00Z", end: "2026-12-30T12:00:00Z" }
  });
  const inspector2 = dom.doc.getElementById("calendar-review-inspector");
  assert(/No guests are affected/.test(inspector2.textContent), "zero guest impact shown");
  allByClass(inspector2, "calendar-review-confirm")[0].click();
  assert((await promise2) === true, "confirm resolves true");
  assert(fetchCalls === 0, "confirm itself lets caller perform the write");

  win.CalendarPermissions.isReadOnly = () => true;
  const blocked = await review.request({
    action: "move",
    event: { id: "e1", calendar_id: "read-only" },
    before: { start: "2026-12-30T10:00:00Z", end: "2026-12-30T11:00:00Z" },
    after: { start: "2026-12-30T12:00:00Z", end: "2026-12-30T13:00:00Z" }
  });
  assert(blocked === false && !dom.doc.getElementById("calendar-review-inspector"),
    "read-only calendar refuses to even open confirm");
  assert(fetchCalls === 0, "read-only refusal sends no request");

  console.log("issue 3680 calendar review/permissions: PASS");
})();
