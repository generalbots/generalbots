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

  function parseCsvLine(line) {
    // RFC 4180 style: a comma inside a quoted cell is data, not a separator,
    // and a doubled quote inside a quoted cell is a literal quote.
    var cells = [];
    var value = "";
    var quoted = false;
    for (var i = 0; i < line.length; i += 1) {
      var ch = line.charAt(i);
      if (ch === '"') {
        if (quoted && line.charAt(i + 1) === '"') { value += '"'; i += 1; }
        else { quoted = !quoted; }
      } else if (ch === "," && !quoted) {
        cells.push(value.trim());
        value = "";
      } else {
        value += ch;
      }
    }
    cells.push(value.trim());
    return cells;
  }

  function parseCsv(text) {
    var lines = String(text || "").split(/\r?\n/).filter(function (line) { return line.trim(); });
    var rows = [];
    lines.forEach(function (line, index) {
      var clean = line.replace(/^\uFEFF/, "");
      var cols = parseCsvLine(clean);
      if (index === 0 && /name/i.test(cols[0] || "") && /email/i.test(cols[1] || "")) return;
      rows.push({ name: cols[0] || "", email: (cols[1] || "").toLowerCase(), line: index + 1 });
    });
    return rows;
  }

  function usableEmail(email) {
    var value = String(email || "").trim();
    var parts = value.split("@");
    return parts.length === 2 && parts[0].length > 0 && parts[1].length > 0 &&
      !/[\s,;<>]/.test(value) && !/[\u0000-\u001f\u007f]/.test(value);
  }

  function previewImport(rows, listId, known) {
    var seen = {};
    var valid = [];
    var duplicates = [];
    var invalid = [];
    rows.forEach(function (row) {
      if (!usableEmail(row.email)) { invalid.push(row); return; }
      if (seen[row.email]) { duplicates.push(Object.assign({ reason: "file" }, row)); return; }
      if (known[row.email]) { duplicates.push(Object.assign({ reason: "list" }, row)); return; }
      seen[row.email] = true;
      valid.push(row);
    });
    importState = { listId: listId, valid: valid, duplicates: duplicates, invalid: invalid, failed: [] };
    var host = document.getElementById("import-preview");
    if (!host) return;
    var html = '<h3>' + esc(t("lists-import-preview-title", "Preview")) + "</h3>";
    html += '<p class="lm-count" role="status" aria-live="polite">' +
      esc(t("lists-import-preview-count",
        "{valid} ready · {duplicates} duplicates · {invalid} invalid", {
          valid: valid.length, duplicates: duplicates.length, invalid: invalid.length,
        })) + "</p>";
    if (valid.length) {
      html += '<ul class="lm-import-list">';
      valid.slice(0, 8).forEach(function (row) {
        html += "<li>" + esc(row.name || row.email) + " · " + esc(row.email) + "</li>";
      });
      if (valid.length > 8) {
        html += "<li>" + esc(t("lists-import-more", "+{count} more",
          { count: valid.length - 8 })) + "</li>";
      }
      html += "</ul>";
    }
    if (invalid.length) {
      html += '<details><summary>' + esc(t("lists-import-invalid", "Invalid rows ({count})",
        { count: invalid.length })) + '</summary><ul class="lm-import-list">';
      invalid.slice(0, 20).forEach(function (row) {
        html += "<li>" + esc(t("lists-import-line", "Line {line}: no valid e-mail",
          { line: row.line })) + "</li>";
      });
      html += "</ul></details>";
    }
    if (duplicates.length) {
      html += '<details><summary>' + esc(t("lists-import-duplicates", "Duplicates ({count})",
        { count: duplicates.length })) + '</summary><ul class="lm-import-list">';
      duplicates.slice(0, 20).forEach(function (row) {
        html += "<li>" + esc(row.email) + " · " + esc(row.reason === "file"
          ? t("lists-import-dup-file", "repeated in the file")
          : t("lists-import-dup-list", "already in this list")) + "</li>";
      });
      html += "</ul></details>";
    }
    html += '<button type="button" class="lm-btn lm-btn-primary" id="lm-import-run">' +
      esc(t("lists-import-run", "Import {count} rows", { count: valid.length })) + "</button>";
    host.innerHTML = html;
    var run = document.getElementById("lm-import-run");
    if (run) run.addEventListener("click", runImport);
  }

  function postRow(listId, row) {
    return M.request("/api/xrm/lists/" + encodeURIComponent(listId) + "/members", {
      method: "POST",
      body: JSON.stringify({ name: row.name, email: row.email }),
    });
  }

  function runImport() {
    if (!importState || !importState.valid.length) return Promise.resolve();
    var state = importState;
    var failures = [];
    var chain = Promise.resolve();
    state.valid.forEach(function (row) {
      chain = chain.then(function () {
        return postRow(state.listId, row).catch(function (error) {
          failures.push({ row: row, reason: error && error.message ? error.message : String(error) });
        });
      });
    });
    return chain.then(function () {
      state.failed = failures;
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
                imported: state.valid.length - failures.length,
                failed: failures.length,
                unique: unique,
              })) + "</p>";
          if (failures.length) {
            html += '<ul class="lm-import-list">';
            failures.forEach(function (failure) {
              html += "<li>" + esc(failure.row.email) + " · " + esc(failure.reason) + "</li>";
            });
            html += "</ul>";
            html += '<button type="button" class="lm-btn" id="lm-import-retry">' +
              esc(t("lists-import-retry", "Retry failed rows")) + "</button>";
          }
          html += '<button type="button" class="lm-btn lm-btn-primary" id="lm-import-done">' +
            esc(t("action-close", "Close")) + "</button>";
          host.innerHTML = html;
          var retry = document.getElementById("lm-import-retry");
          if (retry) retry.addEventListener("click", retryFailed);
          var done = document.getElementById("lm-import-done");
          if (done) done.addEventListener("click", function () {
            if (window.hideImportModal) window.hideImportModal();
            M.load(state.listId);
          });
          M.load(state.listId);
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
    var file = fileInput && fileInput.files && fileInput.files[0];
    var listId = listSelect && listSelect.value;
    if (!file || !listId) return;
    var reader = new FileReader();
    reader.onload = function (event) {
      M.request("/api/xrm/lists/" + encodeURIComponent(listId) + "/members")
        .then(function (data) {
          var known = {};
          ((data && data.members) || []).forEach(function (member) {
            known[String(member.email || "").toLowerCase()] = true;
          });
          previewImport(parseCsv(event.target.result), listId, known);
        })
        .catch(function () {
          var host = document.getElementById("import-preview");
          if (host) host.textContent = t("lists-import-read-failed",
            "Could not read that file.");
        });
    };
    reader.readAsText(file);
  }

  window.processImport = processImport;
  M.importPreview = previewImport;
})(window, document);
