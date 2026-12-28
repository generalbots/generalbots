"use strict";

/*
 * Lists — CSV import preview (#3479).
 *
 * The file is parsed in the browser and classified before anything is written:
 * ready rows, duplicates (repeated in the file or already in the list) and
 * invalid rows (no usable e-mail). Only ready rows are posted. A failed row is
 * kept in a retryable list and the summary reports the resulting unique member
 * count returned by the API.
 */
(function (window, document) {
  var M = window.GBListMembership;
  if (!M) return;
  if (M.importReady) return;
  M.importReady = true;

  var importState = null;

  function t(key, fallback, params) { return M.t(key, fallback, params); }
  function esc(value) { return M.esc(value); }

  function parseCsv(text) {
    var csv = String(text || "").replace(/^\uFEFF/, "");
    var rows = [], cells = [], value = "", quoted = false;
    var line = 1, start = 1, first = true;
    for (var i = 0; i <= csv.length; i += 1) {
      var ch = csv[i];
      if (ch === '"') {
        if (quoted && csv[i + 1] === '"') { value += '"'; i += 1; }
        else quoted = !quoted;
      } else if (ch === "," && !quoted) {
        cells.push(value.trim());
        value = "";
      } else if (ch === "\r" || ch === "\n" || i === csv.length) {
        if (ch === "\r" && csv[i + 1] === "\n") i += 1;
        line += 1;
        if (quoted && i < csv.length) {
          value += "\n";
          continue;
        }
        if (cells.length || value.trim() || quoted) {
          cells.push(value.trim());
          if (quoted || !first || !/^name$/i.test(cells[0]) || !/^email$/i.test(cells[1])) {
            // An unterminated record must never import a partial address.
            rows.push({ name: cells[0], email: quoted ? "" : (cells[1] || "").toLowerCase(), line: start });
          }
          first = false;
        }
        cells = [];
        value = "";
        start = line;
      } else {
        value += ch;
      }
    }
    return rows;
  }

  function notify(message, kind) {
    if (message && window.GBToasts && typeof window.GBToasts.show === "function") {
      window.GBToasts.show("Lists", message, kind || "success");
    }
  }

  function refreshOuterLists() {
    if (typeof window.GBListsRefresh === "function") return window.GBListsRefresh();
    return Promise.resolve();
  }

  function usableEmail(email) {
    var value = String(email || "").trim();
    var parts = value.split("@");
    return parts.length === 2 && parts[0].length > 0 && parts[1].length > 0 &&
      !/[\s,;<>]/.test(value) && !/[\u0000-\u001f\u007f]/.test(value);
  }

  function knownReason(value) {
    if (value === "suppressed" || value === "duplicate" || value === true) {
      return value === "suppressed" ? "suppressed" : "list";
    }
    return value ? String(value) : "";
  }

  function classifyRows(rows, known) {
    var seen = {};
    var valid = [];
    var duplicates = [];
    var suppressed = [];
    var invalid = [];
    (rows || []).forEach(function (row) {
      if (!usableEmail(row.email)) { invalid.push(row); return; }
      if (seen[row.email]) { duplicates.push(Object.assign({ reason: "file" }, row)); return; }
      var reason = knownReason(known[row.email]);
      if (reason === "suppressed") {
        suppressed.push(Object.assign({ reason: "optout" }, row));
        return;
      }
      if (reason) { duplicates.push(Object.assign({ reason: "list" }, row)); return; }
      seen[row.email] = true;
      valid.push(row);
    });
    return { valid: valid, duplicates: duplicates, suppressed: suppressed, invalid: invalid };
  }

  function previewImport(rows, listId, known, meta) {
    var classified = classifyRows(rows, known);
    var valid = classified.valid;
    var duplicates = classified.duplicates;
    var suppressed = classified.suppressed;
    var invalid = classified.invalid;
    importState = {
      listId: listId, valid: valid, duplicates: duplicates, suppressed: suppressed,
      invalid: invalid, failed: [], undoCount: 0,
      source: meta && meta.source ? String(meta.source) : "",
      calculatedAt: meta && meta.calculatedAt ? meta.calculatedAt : Date.now(),
    };
    var host = document.getElementById("import-preview");
    if (!host) return;
    var sourceLine = importState.source
      ? t("lists-import-source", "Source: {source}", { source: importState.source }) : "";
    if (importState.calculatedAt) {
      sourceLine += (sourceLine ? " · " : "") + t("lists-import-calculated",
        "Calculated {time}", { time: new Date(importState.calculatedAt).toLocaleTimeString() });
    }
    var counts = [
      ["valid", valid.length, t("lists-import-included", "{count} included", { count: valid.length })],
      ["duplicates", duplicates.length, t("lists-import-dupes", "{count} duplicates", { count: duplicates.length })],
      ["suppressed", suppressed.length, t("lists-import-suppressed", "{count} suppressed", { count: suppressed.length })],
      ["invalid", invalid.length, t("lists-import-invalids", "{count} invalid", { count: invalid.length })],
    ];
    var html = '<h3>' + esc(t("lists-import-preview-title", "Preview")) + "</h3>";
    if (sourceLine) html += '<p class="lm-import-source">' + esc(sourceLine) + "</p>";
    html += '<div class="lm-import-counts" role="group" aria-label="' +
      esc(t("lists-import-counts-label", "Import row counts")) + '">';
    counts.forEach(function (entry) {
      html += '<button type="button" class="lm-import-count" data-import-filter="' + entry[0] +
        '" aria-pressed="' + (entry[0] === "valid") + '">' + esc(entry[2]) + "</button>";
    });
    html += "</div>";
    html += '<div class="lm-import-rows" id="lm-import-rows">';
    html += '<section data-import-section="valid"' + (valid.length ? "" : " hidden") +
      '><ul class="lm-import-list">';
    valid.slice(0, 8).forEach(function (row) {
      html += "<li>" + esc(row.name || row.email) + " · " + esc(row.email) + "</li>";
    });
    if (valid.length > 8) {
      html += "<li>" + esc(t("lists-import-more", "+{count} more",
        { count: valid.length - 8 })) + "</li>";
    }
    html += "</ul></section>";
    html += '<section data-import-section="duplicates" hidden><ul class="lm-import-list">';
    duplicates.slice(0, 20).forEach(function (row) {
      html += "<li>" + esc(row.email) + " · " + esc(row.reason === "file"
        ? t("lists-import-dup-file", "repeated in the file")
        : t("lists-import-dup-list", "already in this list")) + "</li>";
    });
    html += "</ul></section>";
    html += '<section data-import-section="suppressed" hidden><ul class="lm-import-list">';
    suppressed.slice(0, 20).forEach(function (row) {
      html += "<li>" + esc(row.email) + " · " +
        esc(t("lists-import-dup-optout", "already opted out; kept suppressed")) + "</li>";
    });
    html += "</ul></section>";
    html += '<section data-import-section="invalid" hidden><ul class="lm-import-list">';
    invalid.slice(0, 20).forEach(function (row) {
      html += "<li>" + esc(t("lists-import-line", "Line {line}: no valid e-mail",
        { line: row.line })) + "</li>";
    });
    html += "</ul></section></div>";
    html += '<button type="button" class="lm-btn lm-btn-primary" id="lm-import-run"' +
      (valid.length ? "" : " disabled") + '>' +
      esc(t("lists-import-run", "Import {count} rows", { count: valid.length })) + "</button>";
    host.innerHTML = html;
    var filterButtons = host.querySelectorAll("[data-import-filter]");
    Array.prototype.forEach.call(filterButtons, function (button) {
      button.addEventListener("click", function () {
        var wanted = button.getAttribute("data-import-filter");
        Array.prototype.forEach.call(filterButtons, function (other) {
          other.setAttribute("aria-pressed", String(other === button));
        });
        Array.prototype.forEach.call(host.querySelectorAll("[data-import-section]"), function (section) {
          section.hidden = section.getAttribute("data-import-section") !== wanted;
        });
      });
    });
    var run = document.getElementById("lm-import-run");
    if (run) run.addEventListener("click", runImport);
  }

  function postRow(listId, row) {
    return M.request("/api/xrm/lists/" + encodeURIComponent(listId) + "/members", {
      method: "POST",
      body: JSON.stringify({ name: row.name, email: row.email }),
    });
  }

  function recordImportUndo(listId, row, data) {
    var contactId = data && (data.contact_id || data.contactId);
    if (!contactId || data.added === false) return false;
    M.undoStackFor(listId).push({
      listId: listId, op: "add", contactId: contactId, email: row.email, name: row.name,
    });
    return true;
  }

  function runImport() {
    if (!importState || !importState.valid.length) return Promise.resolve();
    var state = importState;
    var failures = [];
    var undos = 0, imported = 0, duplicates = 0, suppressed = 0;
    var chain = Promise.resolve();
    state.valid.forEach(function (row) {
      chain = chain.then(function () {
        return postRow(state.listId, row).then(function (data) {
          if (data && data.added === false) { duplicates += 1; return; }
          imported += 1;
          if (data && data.suppressed === true) suppressed += 1;
          if (recordImportUndo(state.listId, row, data)) undos += 1;
        }).catch(function (error) {
          failures.push({ row: row, reason: error && error.message ? error.message : String(error) });
        });
      });
    });
    return chain.then(function () {
      state.failed = failures;
      state.undoCount = undos;
      return M.request("/api/xrm/lists/" + encodeURIComponent(state.listId) + "/members")
        .then(function (data) {
          var unique = (data && data.unique_count != null)
            ? data.unique_count : ((data && data.members) || []).length;
          var host = document.getElementById("import-preview");
          if (!host) return;
          var html = '<h3>' + esc(t("lists-import-result-title", "Import result")) + "</h3>";
          html += '<p class="lm-count" role="status" aria-live="polite">' +
            esc(t("lists-import-result",
              "{imported} imported · {failed} failed · {unique} unique members", {
                imported: imported,
                failed: failures.length,
                unique: unique,
              })) + "</p>";
          if (duplicates) {
            html += '<p class="lm-count">' + esc(t("lists-import-dupes",
              "{count} duplicates", { count: duplicates })) + "</p>";
          }
          if (suppressed) {
            html += '<p class="lm-count">' + esc(t("lists-import-suppressed",
              "{count} suppressed", { count: suppressed })) + "</p>";
          }
          if (failures.length) {
            html += '<ul class="lm-import-list">';
            failures.forEach(function (failure) {
              html += "<li>" + esc(failure.row.email) + " · " + esc(failure.reason) + "</li>";
            });
            html += "</ul>";
            html += '<button type="button" class="lm-btn" id="lm-import-retry">' +
              esc(t("lists-import-retry", "Retry failed rows")) + "</button>";
          }
          if (undos) {
            html += '<button type="button" class="lm-btn" id="lm-import-undo">' +
              esc(t("lists-import-undo", "Undo import ({count})", { count: undos })) + "</button>";
          }
          html += '<button type="button" class="lm-btn lm-btn-primary" id="lm-import-done">' +
            esc(t("action-close", "Close")) + "</button>";
          host.innerHTML = html;
          var retry = document.getElementById("lm-import-retry");
          if (retry) retry.addEventListener("click", retryFailed);
          var undo = document.getElementById("lm-import-undo");
          if (undo) undo.addEventListener("click", undoImport);
          var done = document.getElementById("lm-import-done");
          if (done) done.addEventListener("click", function () {
            if (window.hideImportModal) window.hideImportModal();
            M.load(state.listId);
          });
          M.load(state.listId);
          refreshOuterLists();
        });
    }).catch(function (error) {
      var host = document.getElementById("import-preview");
      if (host) {
        host.textContent = t("lists-members-load-failed",
          "Could not load this audience: {reason}", {
            reason: error && error.message ? error.message : String(error),
          });
      }
    });
  }

  function undoImport() {
    if (!importState || !importState.undoCount) return Promise.resolve();
    var state = importState;
    var stack = M.undoStackFor(state.listId);
    var count = Math.min(state.undoCount, stack.length);
    var entries = stack.splice(stack.length - count, count);
    var failed = [];
    var chain = Promise.resolve();
    entries.slice().reverse().forEach(function (entry) {
      chain = chain.then(function () {
        return M.request("/api/xrm/lists/" + encodeURIComponent(entry.listId) + "/members/" +
          encodeURIComponent(entry.contactId), { method: "DELETE" })
          .catch(function () { failed.push(entry); });
      });
    });
    return chain.then(function () {
      Array.prototype.push.apply(stack, failed);
      state.undoCount = failed.length;
      var host = document.getElementById("import-preview");
      if (host) {
        host.innerHTML = '<h3>' + esc(t("lists-import-result-title", "Import result")) + "</h3>" +
          '<p class="lm-count" role="status" aria-live="polite">' +
          esc(t("lists-import-undone", "Import undone. Existing memberships were not changed.")) +
          "</p>";
      }
      refreshOuterLists();
      return M.load(state.listId);
    });
  }

  function retryFailed() {
    if (!importState || !importState.failed.length) return;
    var retry = importState.failed.map(function (failure) { return failure.row; });
    importState.valid = retry;
    importState.failed = [];
    runImport();
  }

  function processImport() {
    var fileInput = document.getElementById("import-csv-file");
    var listSelect = document.getElementById("import-target-list");
    var preview = document.getElementById("import-preview");
    var file = fileInput && fileInput.files && fileInput.files[0];
    var listId = listSelect && listSelect.value;
    if (!file) {
      var noFile = t("lists-import-no-file", "Choose a CSV file to import.");
      if (preview) preview.textContent = noFile;
      notify(noFile, "error");
      return;
    }
    if (!listId) {
      var noList = t("lists-import-no-list", "Choose a target list.");
      if (preview) preview.textContent = noList;
      notify(noList, "error");
      return;
    }
    var reader = new FileReader();
    reader.onload = function (event) {
      M.request("/api/xrm/lists/" + encodeURIComponent(listId) + "/members")
        .then(function (data) {
          var known = {};
          ((data && data.members) || []).forEach(function (member) {
            var email = String(member.email || "").toLowerCase();
            if (!email) return;
            known[email] = member.subscribed === false ||
              String(member.status || member.lifecycle_status || "").toLowerCase() === "unsubscribed"
              ? "suppressed" : "duplicate";
          });
          previewImport(parseCsv(event.target.result), listId, known, {
            source: file.name, calculatedAt: Date.now(),
          });
        })
        .catch(function (error) {
          var message = M.t("lists-members-load-failed",
            "Could not load this audience: {reason}", {
              reason: error && error.message ? error.message : String(error),
            });
          if (preview) preview.textContent = message;
          notify(message, "error");
        });
    };
    reader.onerror = function () {
      var message = t("lists-import-read-failed", "Could not read that file.");
      if (preview) preview.textContent = message;
      notify(message, "error");
    };
    reader.readAsText(file);
  }

  window.processImport = processImport;
  M.parseCsv = parseCsv;
  M.importPreview = previewImport;
  M.classifyImport = classifyRows;
})(window, document);
