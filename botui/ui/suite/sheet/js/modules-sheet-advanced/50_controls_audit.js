"use strict";

// Audit trail (#3197).
//
// The authoritative trail is the server's: an entry is appended via
// `POST /api/sheet/policy/audit`, which stamps the verified identity and the
// server clock and refuses an entry older than the retention window. The list
// here is an optimistic mirror — it is replaced by the server copy on the next
// load, so what a reviewer sees is what the server will enforce.

(function () {
  var C = window.SheetControls;
  var MAX_RETENTION_DAYS = 3650;

  var HEADERS = [
    { key: "sheet-ctrl-audit-who", fallback: "Who" },
    { key: "sheet-ctrl-audit-when", fallback: "When" },
    { key: "sheet-ctrl-audit-cell", fallback: "Cell" },
    { key: "sheet-ctrl-audit-before", fallback: "Before" },
    { key: "sheet-ctrl-audit-after", fallback: "After" },
  ];

  function stamp(entry) {
    C.mutate(function (state) {
      state.audit.entries.push(entry);
      pruneIn(state);
    });
  }

  function serverAppend(kind, detail, done) {
    if (!window.SheetControlsApi || typeof window.SheetControlsApi.appendAudit !== "function") {
      if (typeof done === "function") done({ ok: false, offline: true });
      return;
    }
    window.SheetControlsApi.appendAudit(C.sheetId(), kind, detail).then(function (result) {
      if (result && result.ok && result.body) C.apply(result.body);
      if (typeof done === "function") done(result);
    });
  }

  function recordEdit(ref, before, after, formulaChanged, who, done) {
    var entry = {
      id: "e" + Date.now() + "-" + Math.floor(Math.random() * 100000),
      kind: "edit",
      who: who || (C.provenance().updatedBy || "local"),
      when: new Date().toISOString(),
      ref: String(ref || ""),
      before: String(before == null ? "" : before),
      after: String(after == null ? "" : after),
      formulaChanged: Boolean(formulaChanged),
    };
    stamp(entry);
    serverAppend("edit", entry.ref, done);
    return true;
  }

  function recordEvent(kind, detailKey, done) {
    var entry = {
      id: "e" + Date.now() + "-" + Math.floor(Math.random() * 100000),
      kind: String(kind || "event"),
      who: C.provenance().updatedBy || "local",
      when: new Date().toISOString(),
      ref: "",
      before: "",
      after: "",
      detailKey: String(detailKey || ""),
    };
    stamp(entry);
    serverAppend(entry.kind, entry.detailKey, done);
    return true;
  }

  function pruneIn(state) {
    var cutoff = Date.now() - state.audit.retentionDays * 86400000;
    var before = state.audit.entries.length;
    state.audit.entries = state.audit.entries.filter(function (entry) {
      var time = Date.parse(entry.when || entry.at);
      return Number.isFinite(time) ? time >= cutoff : true;
    });
    return before - state.audit.entries.length;
  }

  function prune() {
    return C.mutate(function (state) { return pruneIn(state); });
  }

  function setRetention(days) {
    var value = Number(days);
    if (!Number.isFinite(value) || value < 1 || value > MAX_RETENTION_DAYS) return false;
    C.mutate(function (state) { state.audit.retentionDays = Math.floor(value); });
    prune();
    return true;
  }

  function setOnExport(enabled) {
    C.mutate(function (state) { state.audit.onExport = Boolean(enabled); });
    return true;
  }

  // Only the optimistic mirror can be cleared; the server trail cannot be
  // erased from the browser and the next load restores it.
  function clear() {
    C.mutate(function (state) { state.audit.entries = []; });
    return true;
  }

  function whenOf(entry) {
    return Date.parse(entry && (entry.when || entry.at));
  }

  function visible(filter) {
    var text = String(filter || "").trim().toUpperCase();
    var cutoff = Date.now() - C.state().audit.retentionDays * 86400000;
    return C.state().audit.entries.filter(function (entry) {
      var time = whenOf(entry);
      if (Number.isFinite(time) && time < cutoff) return false;
      return !text || String(entry.ref || "").toUpperCase().indexOf(text) !== -1;
    });
  }

  function render(container, ctx) {
    var doc = container.ownerDocument || document;
    function make(tag, className, text) {
      var node = doc.createElement(tag);
      if (className) node.className = className;
      if (text != null) node.textContent = text;
      return node;
    }
    var editable = typeof C.canEdit === "function" ? C.canEdit() : true;
    var grid = make("div", "ss-ctrl-form");
    var controls = make("div", "ss-ctrl-row");

    var retention = make("input", "ss-ctrl-input");
    retention.type = "number";
    retention.min = "1";
    retention.max = String(MAX_RETENTION_DAYS);
    retention.id = "ss-ctrl-audit-retention";
    retention.value = String(C.state().audit.retentionDays);
    retention.disabled = !editable;
    var retentionLabel = make("label", "ss-ctrl-label", C.t("sheet-ctrl-audit-retention",
      "Retention window (days)"));
    retentionLabel.setAttribute("data-i18n", "sheet-ctrl-audit-retention");
    controls.appendChild(retentionLabel);
    controls.appendChild(retention);

    var onExportRow = make("label", "ss-ctrl-check");
    var onExport = make("input");
    onExport.type = "checkbox";
    onExport.id = "ss-ctrl-audit-on-export";
    onExport.checked = Boolean(C.state().audit.onExport);
    onExport.disabled = !editable;
    onExport.setAttribute("aria-label", C.t("sheet-ctrl-audit-on-export", "Audit every export"));
    onExport.setAttribute("data-i18n-aria-label", "sheet-ctrl-audit-on-export");
    onExportRow.appendChild(onExport);
    var onExportLabel = make("span", "", C.t("sheet-ctrl-audit-on-export",
      "Record every export in the trail"));
    onExportLabel.setAttribute("data-i18n", "sheet-ctrl-audit-on-export");
    onExportRow.appendChild(onExportLabel);
    controls.appendChild(onExportRow);

    var filter = make("input", "ss-ctrl-input");
    filter.type = "text";
    filter.id = "ss-ctrl-audit-filter";
    filter.placeholder = C.t("sheet-ctrl-audit-filter", "Filter by cell or range");
    filter.setAttribute("data-i18n-placeholder", "sheet-ctrl-audit-filter");
    controls.appendChild(filter);
    grid.appendChild(controls);

    var note = make("p", "ss-ctrl-scope-note", C.t("sheet-ctrl-audit-server-note",
      "The server records each entry with your account and its own clock; entries older than the retention window are refused."));
    note.setAttribute("data-i18n", "sheet-ctrl-audit-server-note");
    grid.appendChild(note);

    var table = make("table", "ss-ctrl-table");
    var head = make("thead");
    var headRow = make("tr");
    HEADERS.forEach(function (header) {
      var th = make("th", "", C.t(header.key, header.fallback));
      th.setAttribute("data-i18n", header.key);
      headRow.appendChild(th);
    });
    head.appendChild(headRow);
    table.appendChild(head);
    var body = make("tbody");
    body.id = "ss-ctrl-audit-rows";
    table.appendChild(body);
    grid.appendChild(table);
    container.appendChild(grid);

    function drawRows() {
      body.textContent = "";
      var entries = visible(filter.value);
      if (!entries.length) {
        var row = make("tr");
        var cell = make("td", "ss-ctrl-empty", C.t("sheet-ctrl-audit-empty",
          "No entries in the trail."));
        cell.colSpan = 5;
        cell.setAttribute("data-i18n", "sheet-ctrl-audit-empty");
        row.appendChild(cell);
        body.appendChild(row);
        return;
      }
      entries.forEach(function (entry) {
        var row = make("tr");
        row.setAttribute("data-ref", entry.ref || "");
        [
          entry.who,
          String(entry.when || entry.at || "").slice(0, 16).replace("T", " "),
          entry.ref || entry.detail || "",
          entry.before || "",
          entry.after || "",
        ].forEach(function (value) {
          row.appendChild(make("td", "", value));
        });
        body.appendChild(row);
      });
    }
    drawRows();

    retention.addEventListener("change", function () {
      var ok = setRetention(retention.value);
      ctx.setStatus(ok
        ? C.t("sheet-ctrl-audit-retention-saved", "Retention window saved by the server.")
        : C.t("sheet-ctrl-audit-invalid", "Enter 1 to {max} days.", { max: MAX_RETENTION_DAYS }), !ok);
      drawRows();
    });
    onExport.addEventListener("change", function () {
      setOnExport(onExport.checked);
      ctx.setStatus(C.t("sheet-ctrl-audit-retention-saved",
        "Retention window saved by the server."), false);
    });
    filter.addEventListener("input", drawRows);
  }

  window.SheetControlsAudit = {
    HEADERS: HEADERS,
    recordEdit: recordEdit,
    recordEvent: recordEvent,
    prune: prune,
    setRetention: setRetention,
    setOnExport: setOnExport,
    clear: clear,
    visible: visible,
    render: render,
  };
})();
