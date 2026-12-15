"use strict";
(function () {
  var A = window.GBApprovals;
  var api = A.api;
  var sweepPending = false;

  function format(key, fallback, params) {
    var text = A.t(key, fallback);
    Object.keys(params || {}).forEach(function (name) {
      text = text.split("{" + name + "}").join(String(params[name]));
    });
    return text;
  }

  function simulatedTime() {
    return new Date(Date.now() + 30 * 24 * 60 * 60 * 1000).toISOString();
  }

  function count(events) {
    var reminders = 0;
    var escalations = 0;
    (events || []).forEach(function (event) {
      if (!event) return;
      if (event.kind === "escalation") escalations += 1;
      else reminders += 1;
    });
    return { reminders: reminders, escalations: escalations };
  }

  // #3980 — this preview only asks what would be due. It never marks an event
  // as sent, so a future timestamp stays confined to a read-only simulation.
  function breach(record) {
    if (!record) return Promise.resolve(null);
    return api.checkSla(record.id, { at: simulatedTime() }).then(function (payload) {
      A.setStatus(format("approvals-sla-preview-result",
        "Read-only simulation: {reminders} reminder(s) and {escalations} escalation(s) would be due. Nothing was marked as sent.",
        count(payload.events)));
    }).catch(function (err) { A.setStatus(err.message, true); });
  }

  function release(button) {
    sweepPending = false;
    if (!button) return;
    button.disabled = false;
    button.removeAttribute("aria-busy");
  }

  // #3980 — the operational sweep runs on the server clock. Sending a client
  // timestamp let the toolbar advance the queue by 30 days and mark future
  // reminders and escalations as sent.
  function sweep(button, refresh) {
    if (sweepPending) return Promise.resolve(null);
    sweepPending = true;
    if (button) {
      button.disabled = true;
      button.setAttribute("aria-busy", "true");
    }
    A.setStatus(A.t("approvals-sla-sweep-pending", "Running SLA sweep…"));
    return api.slaSweep({}).then(function (payload) {
      var total = count(payload.events);
      release(button);
      A.setStatus(format("approvals-sla-sweep-result",
        "SLA sweep finished: {reminders} reminder(s) and {escalations} escalation(s) sent.", total));
      return refresh ? refresh() : null;
    }).catch(function (err) {
      release(button);
      A.setStatus(format("approvals-sla-sweep-failed", "SLA sweep failed: {error}",
        { error: err.message }), true);
      return null;
    });
  }

  A.sla = { breach: breach, sweep: sweep };
})();
