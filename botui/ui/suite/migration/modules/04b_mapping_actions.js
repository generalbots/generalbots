"use strict";

/* Mapping actions: bulk map, skip with a reason, save (versioned), CSV export
 * and CSV import with row-level validation. Saves invalidate the dry run. */

(function (namespace) {
  var M = namespace;
  var state = M.state;
  var mapping = M.mapping;
  var EMAIL = /^[^@\s]+@[^@\s]+\.[^@\s]+$/;

  function bulkMap() {
    var chosen = mapping.selectedRows();
    if (!chosen.length) {
      M.status(M.t("migration-mapping-select-first", "Select at least one identity first."), "error");
      return;
    }
    var missing = 0;
    chosen.forEach(function (row) {
      var suggestion = mapping.suggestionFor(row);
      if (!suggestion) {
        missing += 1;
        return;
      }
      row.target = suggestion;
      row.action = "map";
    });
    mapping.markDirty("map");
    mapping.render();
    if (missing) {
      M.status(M.t("migration-mapping-bulk-partial",
        "{mapped} identities mapped, {missing} had no suggestion to apply.", {
          mapped: M.fmtInt(chosen.length - missing),
          missing: M.fmtInt(missing)
        }), "error");
      return;
    }
    M.status(M.t("migration-mapping-bulk-done", "{count} identities mapped.", {
      count: M.fmtInt(chosen.length)
    }), "ok");
  }

  function bulkSkip() {
    var chosen = mapping.selectedRows();
    var reasonField = document.querySelector("[data-skip-reason]");
    var reason = reasonField ? reasonField.value.trim() : "";
    if (!chosen.length) {
      M.status(M.t("migration-mapping-select-first", "Select at least one identity first."), "error");
      return;
    }
    if (!reason) {
      M.status(M.t("migration-mapping-skip-reason-required",
        "Type a reason before skipping identities; the reason is audited."), "error");
      return;
    }
    chosen.forEach(function (row) {
      row.target = "";
      row.action = "skip";
      row.reason = reason;
    });
    mapping.markDirty("map");
    mapping.render();
    M.status(M.t("migration-mapping-skipped", "{count} identities skipped with a reason.", {
      count: M.fmtInt(chosen.length)
    }), "ok");
  }

  function save() {
    var payload = {
      version: state.mapping.version,
      rows: mapping.rows().map(function (row) {
        return {
          id: row.id,
          target: row.target || "",
          action: row.action,
          reason: row.reason || ""
        };
      })
    };
    return M.api.saveMap(payload).then(function (response) {
      var version = M.pick(response, ["version", "map_version"], state.mapping.version);
      state.mapping.version = version;
      state.mapping.savedVersion = version;
      mapping.rows().forEach(function (row) {
        row.savedTarget = row.target || "";
        row.savedAction = row.action || "";
        row.savedReason = row.reason || "";
      });
      state.mapping.dirty = false;
      state.mapping.savedVersion = version;
      mapping.renderVersion();
      mapping.renderTable();
      if (M.mappingReview && typeof M.mappingReview.render === "function") M.mappingReview.render();
      M.dryRun.invalidate("map");
      M.status(M.t("migration-mapping-saved", "Map saved as version {version}. The dry run is now stale.", {
        version: version === null ? "—" : String(version)
      }), "ok");
      return response;
    });
  }

  function csvEscape(value) {
    return '"' + String(value === undefined || value === null ? "" : value).replace(/"/g, '""') + '"';
  }

  function exportMap() {
    var header = ["source", "target", "action", "reason"];
    var lines = [header.join(",")];
    mapping.rows().forEach(function (row) {
      lines.push([row.address, row.target, row.action, row.reason].map(csvEscape).join(","));
    });
    var stamp = new Date().toISOString().replace(/[:.]/g, "-");
    var blob = new Blob([lines.join("\n")], { type: "text/csv" });
    var url = URL.createObjectURL(blob);
    var anchor = document.createElement("a");
    anchor.href = url;
    anchor.download = "identity-map-" + stamp + ".csv";
    document.body.appendChild(anchor);
    anchor.click();
    anchor.remove();
    URL.revokeObjectURL(url);
    M.status(M.t("migration-mapping-exported", "Identity map exported."), "ok");
  }

  /* Minimal CSV reader: quoted cells, doubled quotes, CRLF. The file is a
   * map export; anything else is rejected by the per-row validation below. */
  function parseCsv(text) {
    var rowsOut = [];
    var row = [];
    var cell = "";
    var quoted = false;
    for (var i = 0; i < text.length; i += 1) {
      var character = text[i];
      if (quoted) {
        if (character === '"' && text[i + 1] === '"') {
          cell += '"';
          i += 1;
        } else if (character === '"') {
          quoted = false;
        } else {
          cell += character;
        }
        continue;
      }
      if (character === '"') {
        quoted = true;
      } else if (character === ",") {
        row.push(cell);
        cell = "";
      } else if (character === "\n") {
        row.push(cell);
        rowsOut.push(row);
        row = [];
        cell = "";
      } else if (character !== "\r") {
        cell += character;
      }
    }
    if (cell.length || row.length) {
      row.push(cell);
      rowsOut.push(row);
    }
    return rowsOut;
  }

  function validateImport(text) {
    var parsed = parseCsv(text);
    if (!parsed.length) {
      return { error: M.t("migration-import-empty", "The file is empty.") };
    }
    var header = parsed[0].map(function (column) { return column.trim().toLowerCase(); });
    var sourceIndex = header.indexOf("source");
    var targetIndex = header.indexOf("target");
    if (sourceIndex === -1 || targetIndex === -1) {
      return {
        error: M.t("migration-import-header", "The CSV needs a source and a target column.")
      };
    }
    var byAddress = {};
    mapping.rows().forEach(function (row) {
      byAddress[String(row.address).toLowerCase()] = row;
    });
    var matched = 0;
    var unknown = 0;
    var invalid = 0;
    var updates = [];
    for (var line = 1; line < parsed.length; line += 1) {
      var cells = parsed[line];
      var source = (cells[sourceIndex] || "").trim();
      var target = (cells[targetIndex] || "").trim();
      if (!source && !target) continue;
      var row = byAddress[source.toLowerCase()];
      if (!row) {
        unknown += 1;
        continue;
      }
      if (target && !EMAIL.test(target)) {
        invalid += 1;
        continue;
      }
      updates.push({ row: row, target: target });
      matched += 1;
    }
    return { updates: updates, matched: matched, unknown: unknown, invalid: invalid };
  }

  function importFile() {
    var input = document.querySelector("[data-map-file]");
    var banner = document.querySelector("[data-import-summary]");
    if (!input || !input.files || !input.files.length) {
      M.status(M.t("migration-import-choose", "Choose a CSV file first."), "error");
      return;
    }
    var file = input.files[0];
    var reader = new FileReader();
    reader.onload = function () {
      var result = validateImport(String(reader.result || ""));
      if (!banner) return;
      banner.hidden = false;
      banner.removeAttribute("data-tone");
      if (result.error) {
        banner.textContent = result.error;
        banner.setAttribute("data-tone", "danger");
        return;
      }
      var text = M.t(
        "migration-import-summary",
        "{matched} rows can be applied, {unknown} source addresses are not in this job, {invalid} target addresses are invalid.",
        {
          matched: M.fmtInt(result.matched),
          unknown: M.fmtInt(result.unknown),
          invalid: M.fmtInt(result.invalid)
        }
      );
      banner.textContent = text;
      if (result.invalid) banner.setAttribute("data-tone", "danger");
      if (!result.matched) return;
      result.updates.forEach(function (update) {
        update.row.target = update.target;
        update.row.action = update.target ? "map" : "unmatched";
      });
      mapping.markDirty("map");
      mapping.render();
    };
    reader.onerror = function () {
      M.status(M.t("migration-import-read-failed", "The CSV file could not be read."), "error");
    };
    reader.readAsText(file);
  }

  mapping.bulkMap = bulkMap;
  mapping.bulkSkip = bulkSkip;
  mapping.save = save;
  mapping.export = exportMap;
  mapping.importFile = importFile;
})(window.GBMigration = window.GBMigration || {});
