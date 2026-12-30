"use strict";
/* #3680 — Mail rail resize, archive Undo placement, draft snapshot/dock,
 * client_draft_key retry idempotency, single Reply menu and create-event
 * review prefill.
 * Run: node botui/ui/suite/tests/issue_3680_mail_workflow_offline.js */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

(async function () {
  // Resizable folder rail: keyboard + pointer persist per account via prefs.
  const root = {
    style: {
      _v: {},
      setProperty(k, v) { this._v[k] = v; },
      getPropertyValue(k) { return this._v[k] || ""; }
    },
    getBoundingClientRect() { return { left: 0, width: 1000 }; }
  };
  const handle = {
    dataset: {},
    attrs: { "aria-valuenow": "224" },
    listeners: {},
    setAttribute(k, v) { this.attrs[k] = String(v); },
    getAttribute(k) { return this.attrs[k] == null ? null : this.attrs[k]; },
    addEventListener(t, fn) { (this.listeners[t] = this.listeners[t] || []).push(fn); },
    removeEventListener(t, fn) { this.listeners[t] = (this.listeners[t] || []).filter(f => f !== fn); },
    setPointerCapture() {},
    getBoundingClientRect() { return { left: parseFloat(root.style.getPropertyValue("--mail-rail-width")) || 224 }; }
  };
  let prefs = { railWidth: 280 };
  const writes = [];
  const docRail = {
    readyState: "complete",
    getElementById: (id) => id === "mail-rail-resizer" ? handle : null,
    querySelector: (sel) => sel === ".mail-layout" ? root : null,
    addEventListener: () => {}
  };
  const railWin = {
    console, JSON, Object, String, Date, Math, RegExp, Promise, setTimeout, clearTimeout,
    document: docRail,
    GBMailUI: {
      readPrefs: () => Object.assign({}, prefs),
      writePrefs: (patch) => { writes.push(patch); Object.assign(prefs, patch); return prefs; }
    }
  };
  railWin.window = railWin; railWin.globalThis = railWin;
  vm.createContext(railWin);
  vm.runInContext(read("botui/ui/suite/mail/modules/12d_mail_rail_resize.js"), railWin, { filename: "12d_mail_rail_resize.js" });
  const rail = railWin.GBMailRailResize;
  assert(rail, "rail resize API exposed");
  assert(root.style.getPropertyValue("--mail-rail-width") === "280px", "persisted width restored on mount");
  handle.listeners.keydown[0]({ key: "ArrowRight", preventDefault() {} });
  assert(root.style.getPropertyValue("--mail-rail-width") === "296px", "keyboard ArrowRight widens rail");
  assert(writes[writes.length - 1].railWidth === 296, "keyboard width persisted per account");
  handle.listeners.keydown[0]({ key: "Home", preventDefault() {} });
  assert(root.style.getPropertyValue("--mail-rail-width") === "180px", "Home clamps to minimum");
  handle.listeners.keydown[0]({ key: "End", preventDefault() {} });
  assert(root.style.getPropertyValue("--mail-rail-width") === "420px", "End clamps to maximum");
  handle.listeners.pointerdown[0]({ button: 0, clientX: 420, pointerId: 1, preventDefault() {} });
  handle.listeners.pointermove[0]({ clientX: 300 });
  assert(root.style.getPropertyValue("--mail-rail-width") === "300px", "pointer drag updates rail width");
  handle.listeners.pointerup[0]({});
  assert(writes[writes.length - 1].railWidth === 300, "pointer drag width persisted");
  prefs = { railWidth: 250 };
  rail.applyFromPrefs();
  assert(root.style.getPropertyValue("--mail-rail-width") === "250px", "account switch applies that account's width");
  assert(/role="separator"[\s\S]*?aria-valuemin="180"[\s\S]*?aria-valuemax="420"[\s\S]*?tabindex="0"/.test(read("botui/ui/suite/mail/mail-layout.js")),
    "rail resizer is keyboard reachable separator");
  assert(/var\(--mail-rail-width, 224px\)/.test(read("botui/ui/suite/mail/mail/08_mail_list_viewer.css")),
    "rail width is a CSS variable in the grid");

  // Archive Undo sits next to selection/bulk status.
  const archive = read("botui/ui/suite/mail/modules/09_mail_archive.js");
  assert(/document\.getElementById\("bulk-actions"\) \|\| document\.getElementById\("mail-status"\)/.test(archive),
    "Undo anchor prefers the bulk selection status row");
  assert(/insertBefore\(undo, anchor\.nextSibling\)/.test(archive), "Undo is inserted adjacent to bulk status");

  // Draft snapshot captures caret/selection/scroll/filter and one dock exists.
  const drafts = read("botui/ui/suite/mail/modules/02b_drafts.js");
  for (const field of ["clientDraftKey", "caretStart", "caretEnd", "scrollTop", "formScrollTop", "filters"]) {
    assert(drafts.includes(field), `draft snapshot includes ${field}`);
  }
  assert(/restoreSelection\(body, data\)/.test(drafts) && /restoreFilters\(data\.filters\)/.test(drafts),
    "draft restore reapplies selection and filters");
  assert(/compose-minimized-dock/.test(drafts) && /function showDock/.test(drafts), "single minimized draft dock exists");
  assert(/function reopen/.test(drafts) && /GBMailDrafts\.reopen/.test(read("botui/ui/suite/mail/modules/01_compose.js")),
    "openCompose reopens the same minimized draft");
  assert(/compose-minimized-dock/.test(read("botui/ui/suite/mail/mail/05_compose_status.css")),
    "minimized dock has local styles");
  assert(/form\.removeAttribute\("data-client-draft-key"\)/.test(read("botui/ui/suite/mail/modules/01_compose.js")),
    "new composition starts with a fresh client draft key");

  // client_draft_key retry reuses the same key (network retry + conflict copy).
  function makeForm() {
    const attrs = {};
    return {
      attrs,
      getAttribute(k) { return attrs[k] == null ? null : attrs[k]; },
      setAttribute(k, v) { attrs[k] = String(v); },
      removeAttribute(k) { delete attrs[k]; }
    };
  }
  const form = makeForm();
  form.setAttribute("data-client-draft-key", "cdk-fixed-1");
  const calls = [];
  let attempt = 0;
  const docSrv = { getElementById: (id) => id === "compose-form" ? form : null };
  const srvWin = {
    console, JSON, Object, String, Date, Math, RegExp, Promise, setTimeout, clearTimeout,
    AbortController, document: docSrv,
    fetch: (url, options) => {
      calls.push(JSON.parse(options.body));
      attempt += 1;
      if (attempt === 1) return Promise.reject(Object.assign(new Error("network"), { name: "TypeError" }));
      return Promise.resolve({ ok: true, status: 200, json: async () => ({ id: "draft-1", client_draft_key: "cdk-fixed-1" }) });
    }
  };
  srvWin.window = srvWin; srvWin.globalThis = srvWin;
  vm.createContext(srvWin);
  vm.runInContext(read("botui/ui/suite/mail/modules/02d_drafts_server.js"), srvWin, { filename: "02d_drafts_server.js" });
  const saved = await srvWin.GBMailDraftsServer.save({
    accountId: "acct-1", to: "a@example.com", subject: "Hi", body: "text", attachments: []
  });
  assert(saved.copied === false, "draft saved after retry");
  assert(calls.length === 2, "network failure retried once");
  assert(calls[0].client_draft_key === "cdk-fixed-1" && calls[1].client_draft_key === "cdk-fixed-1",
    "retry sends the same client_draft_key");
  assert(form.getAttribute("data-draft-id") === "draft-1", "saved draft id stored on form");

  // 404/409 copy keeps client_draft_key but drops stale draft_id.
  let copyCalls = [];
  const form2 = makeForm();
  form2.setAttribute("data-client-draft-key", "cdk-fixed-2");
  const srvWin2 = {
    console, JSON, Object, String, Date, Math, RegExp, Promise, setTimeout, clearTimeout,
    AbortController, document: { getElementById: (id) => id === "compose-form" ? form2 : null },
    fetch: (url, options) => {
      copyCalls.push(JSON.parse(options.body));
      if (copyCalls.length === 1) return Promise.resolve({ ok: false, status: 404, json: async () => ({}) });
      return Promise.resolve({ ok: true, status: 200, json: async () => ({ id: "draft-copy", client_draft_key: "cdk-fixed-2" }) });
    }
  };
  srvWin2.window = srvWin2; srvWin2.globalThis = srvWin2;
  vm.createContext(srvWin2);
  vm.runInContext(read("botui/ui/suite/mail/modules/02d_drafts_server.js"), srvWin2, { filename: "02d_drafts_server.js" });
  const copied = await srvWin2.GBMailDraftsServer.save({
    accountId: "acct-1", to: "a@example.com", subject: "Hi", body: "text", draftId: "draft-old", attachments: []
  });
  assert(copied.copied === true, "missing draft saves as copy");
  assert(copyCalls[0].draft_id === "draft-old" && !copyCalls[1].draft_id, "copy drops stale draft id");
  assert(copyCalls[0].client_draft_key === "cdk-fixed-2" && copyCalls[1].client_draft_key === "cdk-fixed-2",
    "copy retry reuses the same client key");

  // Server draft handler + migration support idempotent client key.
  const handler = read("botserver/crates/botemail/src/draft_handler.rs");
  assert(/pub client_draft_key: Option<String>/.test(handler), "DraftRequest accepts client_draft_key");
  assert(/Invalid client draft key/.test(handler), "malformed client key rejected");
  assert(/client_draft_key = COALESCE\(\$9, client_draft_key\)/.test(handler), "update stores client key");
  assert(/ON CONFLICT \(user_id, client_draft_key\) WHERE client_draft_key IS NOT NULL DO NOTHING/.test(handler),
    "insert is idempotent on client key");
  assert(fs.existsSync(path.join(ROOT, "botserver/migrations/7.0.7-email-draft-client-key/up.sql")),
    "migration adds client_draft_key");
  assert(/CREATE UNIQUE INDEX IF NOT EXISTS idx_email_drafts_user_client_key/.test(
    read("botserver/migrations/7.0.7-email-draft-client-key/up.sql")), "migration indexes client key per user");
  assert(/client_draft_key -> Nullable<Varchar>/.test(read("botschema/src/mail.rs")),
    "schema exposes email_drafts.client_draft_key");

  // One primary Reply with secondary actions behind one menu.
  const render = read("botserver/crates/botemail/src/conversation_render.rs");
  assert(/class="btn-primary thread-reply-primary"/.test(render), "reading pane keeps primary Reply");
  assert(/<div class="thread-reply">[\s\S]*?thread-reply-more[\s\S]*?email-reply-all[\s\S]*?mail-thread-forward/.test(render),
    "reply-all/forward live behind the single reply menu");
  assert(/<div class="thread-msg-actions"><button type="button" class="thread-msg-action" data-reply-from="[\s\S]*?<details class="thread-more">/.test(render),
    "per-message actions expose Reply plus one More menu");

  // Create-event review payload: editable subject, participants preview, calendar prefill, no create/send on open.
  const calMore = read("botui/ui/suite/calendar/modules/calendar-more.js");
  assert(!/\|\|\s*"Follow-up from email"/.test(calMore), "hardcoded Follow-up from email fallback removed");
  assert(/mail-followup-from-email/.test(calMore), "subject fallback localized");
  const applyStart = calMore.indexOf("function applyMailFollowupPayload");
  const applyEnd = calMore.indexOf("window.__gbCalendarApplyMailFollowup");
  const applyBody = calMore.slice(applyStart, applyEnd);
  assert(/data-followup-editable-subject/.test(applyBody), "subject remains editable in review");
  assert(/mail-followup-participants-preview/.test(applyBody), "participants preview rendered");
  assert(/data-followup-calendar-prefill/.test(applyBody), "calendar select prefilled");
  assert(/data-followup-review/.test(applyBody), "form marked as review only");
  assert(!/fetch\(/.test(applyBody) && !/method:\s*['"]POST['"]/.test(applyBody),
    "opening the mail follow-up review performs no create/send request");
  assert(!/\/api\/calendar\/events/.test(applyBody), "opening review does not POST events");

  const followup = read("botserver/crates/botemail/src/thread_followup.rs");
  assert(/pub participants: Vec<String>/.test(followup) && /pub calendar_id: Option<String>/.test(followup),
    "follow-up request carries participants and calendar prefill");
  assert(/data-followup-participants=/.test(followup) && /data-followup-calendar=/.test(followup),
    "follow-up preview passes participants and calendar to destination");

  console.log("issue 3680 mail workflow: PASS");
})();
