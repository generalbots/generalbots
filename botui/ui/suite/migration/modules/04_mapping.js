"use strict";

/* Mapping panel: the identity table and the unmatched queue. Actions (bulk,
 * save, CSV) live in 04b_mapping_actions.js; both share window.GBMigration.mapping. */

(function (namespace) {
  var M = namespace;
  var state = M.state;
  var ROW_HEIGHT = 40;

  function rows() {
    return state.mapping.rows || [];
  }

  function isUnmatched(row) {
    return !row.target;
  }

  function isDirty(row) {
    return (row.target || "") !== (row.savedTarget || "");
  }

  function suggestionFor(row) {
    var list = row.suggestions || row.matches || [];
    return list.length ? list[0] : "";
  }

  function ingest(payload) {
    var job = payload && typeof payload === "object" ? payload : {};
    var map = M.pick(job, ["map", "mapping"], {}) || {};
    var sourceRows = M.pick(map, ["rows", "identities", "users"], []) || [];
    state.mapping.rows = sourceRows.map(function (row) {
      var target = M.pick(row, ["target", "target_address", "targetAddress"], "") || "";
      return {
        id: row.id || row.source_id || row.address,
        name: M.pick(row, ["name", "display_name"], ""),
        address: M.pick(row, ["address", "primary_address", "email"], ""),
        aliases: M.pick(row, ["aliases"], []) || [],
        type: M.pick(row, ["type", "kind"], "user"),
        match: M.pick(row, ["match", "match_kind"], "none"),
        suggestions: M.pick(row, ["suggestions", "matches"], []) || [],
        target: target,
        savedTarget: target,
        action: M.pick(row, ["action"], target ? "map" : "unmatched"),
        reason: M.pick(row, ["reason"], "")
      };
    });
    state.mapping.version = M.pick(map, ["version", "map_version"], null);
    state.mapping.savedVersion = state.mapping.version;
    state.mapping.availableTargets = M.pick(job, ["targets", "target_users"], []) || [];
    state.mapping.selected = {};
    state.mapping.dirty = false;
    render();
  }

  function renderVersion() {
    var pill = document.querySelector("[data-map-version]");
    if (!pill) return;
    if (state.mapping.version === null) {
      pill.textContent = M.t("migration-map-version-none", "Map not saved yet");
      pill.removeAttribute("data-state");
      return;
    }
    pill.textContent = M.t("migration-map-version", "Map version {version}", {
      version: state.mapping.version
    });
    pill.setAttribute("data-state", state.mapping.dirty ? "stale" : "ready");
  }

  function visibleRows() {
    var host = document.querySelector("[data-map-filter]");
    var filter = host ? host.value : "all";
    var search = document.querySelector("[data-map-search]");
    var query = search ? search.value.trim().toLowerCase() : "";
    return rows().filter(function (row) {
      if (filter === "unmatched" && !isUnmatched(row)) return false;
      if (filter === "matched" && isUnmatched(row)) return false;
      if (filter === "dirty" && !isDirty(row)) return false;
      if (!query) return true;
      return [row.name, row.address, (row.aliases || []).join(" ")]
        .join(" ")
        .toLowerCase()
        .indexOf(query) !== -1;
    });
  }

  function targetOptions(row, select) {
    var blank = M.el("option", null, M.t("migration-mapping-unmatched-option", "Not mapped"));
    blank.value = "";
    select.appendChild(blank);
    var seen = {};
    (row.suggestions || []).forEach(function (value) {
      if (seen[value]) return;
      seen[value] = true;
      var option = M.el("option", null, value + " · " +
        M.t("migration-mapping-suggested", "suggested"));
      option.value = value;
      select.appendChild(option);
    });
    (state.mapping.availableTargets || []).forEach(function (target) {
      var value = typeof target === "string" ? target : M.pick(target, ["address", "email"], "");
      if (!value || seen[value]) return;
      seen[value] = true;
      var option = M.el("option", null, value);
      option.value = value;
      select.appendChild(option);
    });
    if (row.target && !seen[row.target]) {
      var current = M.el("option", null, row.target);
      current.value = row.target;
      select.appendChild(current);
    }
  }

  function rowNode(row) {
    var node = M.el("div", "gb-mig-row gb-mig-map-row");
    node.setAttribute("role", "row");
    node.setAttribute("data-selected", String(Boolean(state.mapping.selected[row.id])));

    var check = document.createElement("input");
    check.type = "checkbox";
    check.className = "gb-mig-check";
    check.checked = Boolean(state.mapping.selected[row.id]);
    check.setAttribute("aria-label", M.t("migration-mapping-select-row", "Select {name}", { name: row.name || row.address }));
    check.addEventListener("change", function () {
      state.mapping.selected[row.id] = check.checked;
      node.setAttribute("data-selected", String(check.checked));
    });
    node.appendChild(check);

    var source = M.el("span", "gb-mig-map-source");
    source.appendChild(M.el("span", "gb-mig-name", row.name || row.address));
    var detail = row.address;
    if ((row.aliases || []).length) detail += " · " + row.aliases.join(", ");
    if (row.match === "alias") detail += " · " + M.t("migration-mapping-alias-only", "alias only");
    source.appendChild(M.el("span", "gb-mig-sub", detail));
    node.appendChild(source);

    node.appendChild(M.el("span", "gb-mig-arrow", "\u2192"));

    var select = document.createElement("select");
    select.setAttribute("aria-label", M.t("migration-mapping-target", "Target user for {name}", { name: row.name || row.address }));
    targetOptions(row, select);
    select.value = row.target || "";
    select.setAttribute("data-state", row.match === "duplicate" ? "duplicate" : isUnmatched(row) ? "unmatched" : "matched");
    select.addEventListener("change", function () {
      row.target = select.value;
      row.action = select.value ? "map" : "unmatched";
      state.mapping.dirty = true;
      renderVersion();
      M.dryRun.invalidate("map");
    });
    node.appendChild(select);

    var badge = M.el(
      "span",
      "gb-mig-pill",
      row.match === "duplicate"
        ? M.t("migration-mapping-duplicate", "Duplicate target")
        : isUnmatched(row)
          ? M.t("migration-mapping-unmatched", "Unmatched")
          : M.t("migration-mapping-matched", "Matched")
    );
    badge.setAttribute("data-state", row.match === "duplicate" ? "blocked" : isUnmatched(row) ? "stale" : "ready");
    node.appendChild(badge);
    return node;
  }

  function renderTable() {
    var host = document.querySelector("[data-identity-table]");
    var count = document.querySelector("[data-identity-count]");
    if (!host) return;
    var list = visibleRows();
    if (count) {
      count.textContent = M.t("migration-mapping-shown", "{shown} of {total} identities", {
        shown: M.fmtInt(list.length),
        total: M.fmtInt(rows().length)
      });
    }
    M.inventory.virtualList(host, {
      rows: list,
      rowHeight: ROW_HEIGHT,
      emptyKey: "migration-mapping-empty",
      emptyText: "No identity matches this filter.",
      renderRow: rowNode
    });
  }

  function renderUnmatched() {
    var host = document.querySelector("[data-unmatched-queue]");
    var count = document.querySelector("[data-unmatched-count]");
    if (!host) return;
    var list = rows().filter(isUnmatched);
    state.mapping.unmatchedCount = list.length;
    if (count) {
      count.textContent = M.t("migration-unmatched-count", "{count} to resolve", {
        count: M.fmtInt(list.length)
      });
    }
    M.inventory.virtualList(host, {
      rows: list,
      rowHeight: ROW_HEIGHT,
      emptyKey: "migration-unmatched-empty",
      emptyText: "Every identity is mapped.",
      renderRow: function (row) {
        var node = M.el("div", "gb-mig-row gb-mig-unmatched-row");
        var info = M.el("span", "gb-mig-map-source");
        info.appendChild(M.el("span", "gb-mig-name", row.name || row.address));
        info.appendChild(M.el("span", "gb-mig-sub", row.address));
        node.appendChild(info);
        var select = document.createElement("select");
        select.setAttribute("aria-label", M.t("migration-mapping-target", "Target user for {name}", { name: row.name || row.address }));
        targetOptions(row, select);
        select.value = row.target || "";
        select.addEventListener("change", function () {
          row.target = select.value;
          row.action = select.value ? "map" : "unmatched";
          state.mapping.dirty = true;
          renderVersion();
          renderUnmatched();
          renderTable();
          M.dryRun.invalidate("map");
        });
        node.appendChild(select);
        return node;
      }
    });
  }

  function render() {
    renderVersion();
    renderTable();
    renderUnmatched();
  }

  function selectedRows() {
    return rows().filter(function (row) {
      return state.mapping.selected[row.id];
    });
  }

  M.mapping = {
    ingest: ingest,
    render: render,
    rows: rows,
    isUnmatched: isUnmatched,
    isDirty: isDirty,
    suggestionFor: suggestionFor,
    renderVersion: renderVersion,
    renderTable: renderTable,
    selectedRows: selectedRows,
    isDirtyNow: function () { return state.mapping.dirty; },
    unmatchedCount: function () { return state.mapping.unmatchedCount; }
  };
})(window.GBMigration = window.GBMigration || {});
