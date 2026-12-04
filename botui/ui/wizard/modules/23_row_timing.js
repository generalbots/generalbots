(function () {
  "use strict";

  var App = window.GBWizardApp;
  var rows = {};
  var tick = null;
  var run = 1;

  function seconds(value) {
    var locale = window.WizardI18n ? window.WizardI18n.getLocale() : undefined;
    try { return new Intl.NumberFormat(locale, { minimumFractionDigits: 1, maximumFractionDigits: 1 }).format(value); }
    catch (e) { return value.toFixed(1); }
  }

  function wholeTime(ms) {
    var total = Math.max(0, Math.floor(ms / 1000));
    return total < 60 ? total + "s" : Math.floor(total / 60) + "m " + (total % 60) + "s";
  }

  function finishedTime(ms) {
    if (ms == null || ms <= 0) { return ""; }
    if (ms < 1000) { return Math.round(ms) + "ms"; }
    if (ms < 60000) { return seconds(ms / 1000) + "s"; }
    return wholeTime(ms);
  }

  function inProgress(id) {
    var row = rows[id];
    return !!(row && row.start && row.duration === null);
  }

  function text(id) {
    var row = rows[id];
    if (!row) { return ""; }
    if (row.duration !== null) { return finishedTime(row.duration); }
    return row.start ? wholeTime(Date.now() - row.start) : "";
  }

  function durationNode(id) {
    var key = window.CSS && window.CSS.escape ? window.CSS.escape(id) : id;
    return document.querySelector('[data-comp="' + key + '"] .install-step-dur');
  }

  function stopTick() {
    if (tick) { clearInterval(tick); tick = null; }
  }

  function refresh() {
    var open = Object.keys(rows).filter(inProgress);
    open.forEach(function (id) {
      var node = durationNode(id);
      if (node) { node.textContent = text(id); }
    });
    if (!open.length) { stopTick(); }
  }

  function ensureTick() {
    if (!tick) { tick = setInterval(refresh, 1000); }
  }

  function note(id, stateName, elapsedMs) {
    var row = rows[id];
    if (!row) { row = rows[id] = { start: 0, duration: null, run: run }; }
    if (row.duration !== null) {
      if (stateName !== "starting" || row.run === run) { return; }
      row.start = 0;
      row.duration = null;
    }
    if (stateName === "starting") {
      if (!row.start) { row.start = Date.now(); row.run = run; ensureTick(); }
    } else if (stateName === "ready" || stateName === "failed") {
      row.duration = row.start ? Date.now() - row.start : (elapsedMs || 0);
      if (!Object.keys(rows).some(inProgress)) { stopTick(); }
    }
  }

  function freezeOpen() {
    Object.keys(rows).filter(inProgress).forEach(function (id) {
      rows[id].duration = Date.now() - rows[id].start;
      var node = durationNode(id);
      if (node) { node.textContent = text(id); }
    });
    stopTick();
  }

  function reset() {
    rows = {};
    stopTick();
  }

  function retry(ids) {
    run += 1;
    (ids || []).forEach(function (id) { delete rows[id]; });
    stopTick();
  }

  function running() { return !!tick; }

  App.rowTimer = { note: note, text: text, inProgress: inProgress, freezeOpen: freezeOpen, reset: reset, retry: retry, running: running };
})();
