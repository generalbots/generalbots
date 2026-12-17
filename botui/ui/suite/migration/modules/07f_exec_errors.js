"use strict";

/* Execution console — errors and the dead-letter queue (#3135 "Errors").
 *
 * Grouping happens in the browser because the engine already sends one row per
 * failed item: the console groups by surface + error code + provider, shows
 * counts and the first/last occurrence, and exposes the detail on demand.
 *
 * Export is local (CSV/JSON from the rows on screen): it works without a new
 * endpoint, it never leaves the machine, and it contains exactly what the
 * operator sees — item ids, safe messages and retry counts, no content, no
 * address (redacted on the way out by 07b_exec_state.js). */

(function (namespace) {
  var M = namespace;
  var exec = M.exec;
  var util = M.execUtil;

  var selected = {};

  function q(selector) {
    return document.querySelector(selector);
  }

  function t(key, fallback, params) {
    return M.t(key, fallback, params);
  }

  function groupKey(row) {
    return [row.surface, row.code, row.provider || "-"].join("|");
  }

  function groups() {
    var map = {};
    exec.errors.forEach(function (row) {
      var key = groupKey(row);
      if (!map[key]) {
        map[key] = {
          key: key,
          surface: row.surface,
          code: row.code,
          provider: row.provider || "",
          count: 0,
          retries: 0,
          first: row.firstSeen || row.lastSeen || "",
          last: row.lastSeen || row.firstSeen || "",
          action: row.action || "",
          items: []
        };
      }
      var group = map[key];
      group.count += 1;
      group.retries += row.retries || 0;
      if (row.firstSeen && (!group.first || row.firstSeen < group.first)) group.first = row.firstSeen;
      if (row.lastSeen && (!group.last || row.lastSeen > group.last)) group.last = row.lastSeen;
      if (!group.action && row.action) group.action = row.action;
      group.items.push(row);
    });
    return Object.keys(map).map(function (key) { return map[key]; }).sort(function (a, b) {
      return b.count - a.count;
    });
  }

  function renderSummary() {
    var box = q("[data-exec-errors-summary]");
    if (!box) return;
    box.textContent = "";
    var list = groups();
    if (!list.length) {
      box.appendChild(M.el("span", "gb-mig-pill", t("migration-exec-errors-none", "No failed item")));
      return;
    }
    var total = exec.errors.reduce(function (sum, row) { return sum + 1; }, 0);
    var headline = M.el("span", "gb-mig-pill", t("migration-exec-errors-total",
      "{count} failed item(s) in {groups} group(s)", { count: M.fmtInt(total), groups: list.length }));
    headline.setAttribute("data-state", "failed");
    box.appendChild(headline);
    list.slice(0, 4).forEach(function (group) {
      var chip = M.el("span", "gb-mig-pill", group.code + " × " + M.fmtInt(group.count));
      chip.setAttribute("data-state", "warn");
      box.appendChild(chip);
    });
  }

  function renderGroups() {
    var host = q("[data-exec-errors]");
    if (!host) return;
    host.textContent = "";
    var list = groups();
    if (!list.length) {
      host.appendChild(M.el("p", "gb-mig-note", t("migration-exec-errors-empty",
        "No item failed. A rate limit or a retry is not an error: it is reported in the log.")));
      return;
    }
    list.forEach(function (group) {
      var card = M.el("details", "gb-mig-exec-error-group");
      var head = M.el("summary", "gb-mig-exec-error-head");
      head.appendChild(M.el("span", "gb-mig-exec-error-code", group.code));
      head.appendChild(M.el("span", "gb-mig-exec-error-surface", M.surfaceLabel(group.surface)));
      head.appendChild(M.el("span", "gb-mig-exec-error-count",
        t("migration-exec-errors-group-count", "{count} item(s), {retries} retries", {
          count: M.fmtInt(group.count),
          retries: M.fmtInt(group.retries)
        })));
      card.appendChild(head);

      var meta = M.el("p", "gb-mig-exec-error-window",
        t("migration-exec-errors-window", "First {first} · last {last} · provider {provider}", {
          first: util.fmtClock(group.first),
          last: util.fmtClock(group.last),
          provider: group.provider || "—"
        }));
      card.appendChild(meta);
      if (group.action) {
        card.appendChild(M.el("p", "gb-mig-exec-error-action",
          t("migration-exec-errors-action", "Suggested action: {action}", { action: group.action })));
      }

      var table = M.el("ul", "gb-mig-exec-error-items");
      group.items.slice(0, 50).forEach(function (row) {
        var item = M.el("li", "gb-mig-exec-error-item");
        item.appendChild(M.el("code", "gb-mig-mono", util.redact(row.item)));
        item.appendChild(M.el("span", "gb-mig-exec-error-message", util.redact(row.message)));
        item.appendChild(M.el("span", "gb-mig-exec-error-retries",
          t("migration-exec-errors-retries", "retries {count}", { count: M.fmtInt(row.retries) })));
        table.appendChild(item);
      });
      card.appendChild(table);
      host.appendChild(card);
    });
  }

  /* --- dead-letter queue ---------------------------------------------- */

  function uncheckedLetters() {
    return exec.deadLetters.filter(function (letter) {
      return !letter.reason;
    });
  }

  function renderDeadLetters() {
    var host = q("[data-exec-dead-letters]");
    if (!host) return;
    host.textContent = "";
    if (!exec.deadLetters.length) {
      host.appendChild(M.el("p", "gb-mig-note", t("migration-exec-dead-empty",
        "The dead-letter queue is empty: every failed item still has retries left.")));
      renderSkipControls();
      return;
    }
    exec.deadLetters.forEach(function (letter) {
      var row = M.el("label", "gb-mig-exec-dead-row");
      var box = M.el("input", "");
      box.type = "checkbox";
      box.setAttribute("data-exec-dead-item", letter.itemId);
      box.checked = selected[letter.itemId] === true;
      if (letter.reason) box.disabled = true;
      row.appendChild(box);
      row.appendChild(M.el("code", "gb-mig-mono", util.redact(letter.itemId)));
      row.appendChild(M.el("span", "", M.surfaceLabel(letter.surface)));
      row.appendChild(M.el("span", "", letter.code));
      row.appendChild(M.el("span", "gb-mig-exec-error-retries",
        t("migration-exec-errors-retries", "retries {count}", { count: M.fmtInt(letter.retries) })));
      if (letter.reason) {
        row.appendChild(M.el("span", "gb-mig-exec-dead-reason",
          t("migration-exec-dead-skipped", "Skipped: {reason}", { reason: util.redact(letter.reason) })));
      }
      host.appendChild(row);
    });
    renderSkipControls();
  }

  function renderSkipControls() {
    var button = q("[data-exec-action=skip]");
    if (!button) return;
    var count = Object.keys(selected).filter(function (key) { return selected[key]; }).length;
    button.disabled = count === 0;
    button.textContent = t("migration-exec-dead-skip-count", "Skip selected ({count})", { count: count });
  }

  function skipSelected() {
    var ids = Object.keys(selected).filter(function (key) { return selected[key]; });
    var reasonInput = q("[data-exec-dead-reason]");
    var reason = reasonInput && reasonInput.value ? reasonInput.value.trim() : "";
    if (!ids.length) {
      M.status(t("migration-exec-dead-skip-none", "Select at least one dead-letter item."), "error");
      return Promise.resolve(null);
    }
    if (!reason) {
      M.status(t("migration-exec-dead-skip-reason", "A written reason is required to skip a dead-letter item."), "error");
      return Promise.resolve(null);
    }
    return M.execApi.skip({ item_ids: ids, reason: reason }).then(function (payload) {
      selected = {};
      if (reasonInput) reasonInput.value = "";
      var job = payload && (payload.job || payload);
      if (job && job.dead_letters) {
        util.applySnapshot(job);
        render();
      }
      M.status(t("migration-exec-dead-skip-done",
        "{count} item(s) skipped with a reason. Verification will list them as accepted exceptions.", { count: ids.length }), "ok");
      return payload;
    }).catch(function (error) {
      if (M.execApi && typeof M.execApi.isStale === "function" && M.execApi.isStale(error)) {
        return null;
      }
      M.status(M.execApi.describe(error), "error");
      return null;
    });
  }

  /* --- export ---------------------------------------------------------- */

  function csvCell(value) {
    var text = String(value === undefined || value === null ? "" : value);
    return '"' + text.replace(/"/g, '""') + '"';
  }

  function rowsForExport() {
    return exec.errors.map(function (row) {
      return {
        surface: row.surface,
        code: row.code,
        provider: row.provider,
        item: util.redact(row.item),
        message: util.redact(row.message),
        retries: row.retries,
        first_seen: row.firstSeen,
        last_seen: row.lastSeen,
        action: row.action
      };
    });
  }

  function exportFile(format) {
    var rows = rowsForExport();
    var name = "migration-errors-" + String(M.state.jobId || "job") + "." + (format === "csv" ? "csv" : "json");
    var body;
    if (format === "csv") {
      var header = ["surface", "code", "provider", "item", "message", "retries", "first_seen", "last_seen", "action"];
      var lines = [header.map(csvCell).join(",")];
      rows.forEach(function (row) {
        lines.push(header.map(function (key) { return csvCell(row[key]); }).join(","));
      });
      body = lines.join("\n");
    } else {
      body = JSON.stringify({ job_id: M.state.jobId, exported_at: new Date().toISOString(), errors: rows }, null, 2);
    }
    var type = format === "csv" ? "text/csv" : "application/json";
    var blob = new Blob([body], { type: type + ";charset=utf-8" });
    var url = URL.createObjectURL(blob);
    var link = document.createElement("a");
    link.href = url;
    link.download = name;
    link.rel = "noopener";
    document.body.appendChild(link);
    link.click();
    document.body.removeChild(link);
    setTimeout(function () { URL.revokeObjectURL(url); }, 2000);
    M.status(t("migration-exec-errors-exported", "Exported {count} row(s) for offline triage.", { count: rows.length }), "ok");
  }

  function render() {
    renderSummary();
    renderGroups();
    renderDeadLetters();
  }

  M.execErrors = {
    render: render,
    groups: groups,
    pendingLetters: uncheckedLetters,
    skipSelected: skipSelected,
    exportFile: exportFile,
    toggle: function (itemId, checked) {
      if (checked) selected[itemId] = true;
      else delete selected[itemId];
      renderSkipControls();
    }
  };
})(window.GBMigration = window.GBMigration || {});
