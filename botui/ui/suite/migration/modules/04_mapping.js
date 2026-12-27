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

  function isCompleteAction(action) {
    return action === "archive" || action === "skip";
  }

  function isUnmatched(row) {
    if (isCompleteAction(row.action)) return false;
    if (row.action === "unmatched" || row.action === "reject") return true;
    return !row.target;
  }

  function isDirty(row) {
    return (row.target || "") !== (row.savedTarget || "") ||
      (row.action || "") !== (row.savedAction || "") ||
      (row.reason || "") !== (row.savedReason || "");
  }

  function suggestionFor(row) {
    var list = row.suggestions || row.matches || [];
    return list.length ? list[0] : "";
  }

  /* Any edit path funnels through here so the plan revision, the change
   * summary and the prior dry run can never disagree with the visible rows. */
  function markDirty(reason) {
    state.mapping.dirty = true;
    state.mapping.dirtyReason = reason || "map";
    renderVersion();
    renderSummary();
    if (M.mappingReview && typeof M.mappingReview.render === "function") M.mappingReview.render();
    if (M.dryRun && typeof M.dryRun.invalidate === "function") M.dryRun.invalidate("map");
  }

  /* Reviewable difference between the saved map and what the operator has
   * edited. It is computed from the same rows the table renders, so the
   * summary before a dry run can never claim a change that is not visible. */
  function changes() {
    var summary = { added: [], changed: [], cleared: [], skipped: [], unresolved: [], total: 0 };
    var touched = {};
    function touch(row) {
      touched[row.id || row.address || row.name] = true;
    }
    rows().forEach(function (row) {
      var before = row.savedTarget || "";
      var after = row.target || "";
      var wasAction = row.savedAction || "";
      var nowAction = row.action || "";
      if (after && !before) {
        summary.added.push(row);
        touch(row);
      } else if (after && before && after !== before) {
        summary.changed.push(row);
        touch(row);
      } else if (!after && before) {
        summary.cleared.push(row);
        touch(row);
      } else if (wasAction && nowAction && wasAction !== nowAction && nowAction !== "skip") {
        summary.changed.push(row);
        touch(row);
      }
      if (nowAction === "skip" && (wasAction !== "skip" || before !== after)) {
        summary.skipped.push(row);
        touch(row);
      }
      if (isUnmatched(row)) summary.unresolved.push(row);
    });
    summary.total = Object.keys(touched).length;
    return summary;
  }

  function ingest(payload) {
    var envelope = payload && typeof payload === "object" ? payload : {};
    var job = envelope.job && typeof envelope.job === "object" ? envelope.job : envelope;
    var map = M.pick(envelope, ["map", "mapping"], null) || M.pick(job, ["map", "mapping"], null);
    if (!map && Array.isArray(envelope.entries)) {
      map = { version: M.pick(envelope, ["version", "map_version"], null), entries: envelope.entries };
    }
    if (!map && Array.isArray(job.entries)) {
      map = { version: M.pick(job, ["version", "map_version"], null), entries: job.entries };
    }
    map = map && typeof map === "object" ? map : {};
    var sourceRows = M.pick(map, ["rows", "identities", "users", "entries"], []) || [];
    var usedIds = Object.create(null);
    state.mapping.rows = sourceRows.map(function (row, index) {
      var table = M.pick(row, ["table"], "") || "";
      var target = M.pick(row, ["target", "target_address", "targetAddress"], "") || "";
      var action = M.pick(row, ["action", "decision"], target ? "map" : "unmatched");
      var reason = M.pick(row, ["reason", "transform"], "") || "";
      var address = M.pick(row, ["address", "primary_address", "email"], table);
      var baseId = row.id || row.source_id || table || address || "row-" + index;
      var id = String(baseId);
      if (usedIds[id]) {
        var suffix = 2;
        while (usedIds[id + "#" + suffix]) suffix += 1;
        id = id + "#" + suffix;
      }
      usedIds[id] = true;
      return {
        id: id,
        name: M.pick(row, ["name", "display_name"], table),
        address: address,
        aliases: M.pick(row, ["aliases"], []) || [],
        type: M.pick(row, ["type", "kind"], table ? "table" : "user"),
        match: M.pick(row, ["match", "match_kind"], "none"),
        suggestions: M.pick(row, ["suggestions", "matches"], []) || [],
        target: target,
        savedTarget: target,
        action: action,
        savedAction: action,
        reason: reason,
        savedReason: reason,
        archiveOnly: Boolean(M.pick(row, ["archive_only", "archiveOnly"], false)),
        transform: M.pick(row, ["transform"], "")
      };
    });
    state.mapping.version = M.pick(map, ["version", "map_version"], M.pick(job, ["map_version"], null));
    state.mapping.savedVersion = state.mapping.version;
    state.mapping.availableTargets = M.pick(envelope, ["targets", "target_users"], null) ||
      M.pick(job, ["targets", "target_users"], []) || [];
    state.mapping.scope = {
      jobId: state.jobId || M.pick(job, ["id"], null),
      target: M.pick(job, ["target_org", "target", "target_org_id"], ""),
      source: M.pick(job, ["source", "source_kind", "provider"], "")
    };
    state.mapping.selected = {};
    state.mapping.dirty = false;
    render();
    if (M.mappingReview && typeof M.mappingReview.render === "function") M.mappingReview.render();
  }

  function renderSummary() {
    var host = document.querySelector("[data-map-summary]");
    if (!host) return;
    var list = rows();
    var mapped = 0;
    var unmatched = 0;
    var duplicates = 0;
    var dirty = 0;
    list.forEach(function (row) {
      if (isUnmatched(row)) unmatched += 1;
      else mapped += 1;
      if (row.match === "duplicate") duplicates += 1;
      if (isDirty(row)) dirty += 1;
    });
    var source = M.pick(state, ["source", "source_kind"], "") || "";
    var target = M.pick(state, ["target", "target_org"], "") || "";
    var validation = state.dryRun && state.dryRun.status
      ? M.t("migration-map-validation-" + state.dryRun.status, state.dryRun.status)
      : M.t("migration-map-validation-none", "Not validated");
    host.textContent = M.t(
      "migration-map-summary",
      "{mapped} mapped · {unmatched} unresolved · {dirty} unsaved · {duplicates} duplicate · plan {plan} · {validation}",
      {
        mapped: M.fmtInt(mapped),
        unmatched: M.fmtInt(unmatched),
        dirty: M.fmtInt(dirty),
        duplicates: M.fmtInt(duplicates),
        plan: state.mapping.version === null
          ? M.t("migration-map-version-none", "Map not saved yet")
          : M.t("migration-map-version", "Map version {version}", { version: state.mapping.version }),
        validation: validation
      }
    );
    host.setAttribute("data-state", unmatched || duplicates ? "blocked" : dirty ? "stale" : "ready");
    if (source || target) host.setAttribute("title", source + " → " + target);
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

  function stableKey(row, index) {
    return row && row.id !== undefined && row.id !== null && row.id !== ""
      ? String(row.id)
      : String(index);
  }

  function identityLabel(row) {
    var name = row.name || row.address || "";
    var address = row.address || "";
    if (!address || address === name) return name;
    return name + " (" + address + ")";
  }

  function rowNode(row, index) {
    var unresolved = isUnmatched(row);
    var focusedId = stableKey(row, index);
    var node = M.el("div", "gb-mig-row gb-mig-map-row");
    node.setAttribute("role", "row");
    node.setAttribute("data-row-id", focusedId);
    node.setAttribute("data-selected", String(Boolean(state.mapping.selected[focusedId])));
    node.setAttribute("data-state", row.match === "duplicate" ? "blocked" : isUnmatched(row) ? "stale" : "ready");
    if (isUnmatched(row) || row.match === "duplicate") node.classList.add("is-unresolved");
    node.setAttribute("data-unresolved", String(unresolved));

    var check = document.createElement("input");
    check.type = "checkbox";
    check.className = "gb-mig-check";
    check.setAttribute("data-focus-key", "toggle");
    check.checked = Boolean(state.mapping.selected[focusedId]);
    check.setAttribute("aria-label", M.t("migration-mapping-select-row", "Select {name}", { name: identityLabel(row) }));
    check.addEventListener("change", function () {
      state.mapping.selected[focusedId] = check.checked;
      node.setAttribute("data-selected", String(check.checked));
    });
    node.appendChild(check);

    var source = M.el("span", "gb-mig-map-source");
    source.appendChild(M.el("span", "gb-mig-name", row.name || row.address));
    var detail = row.address;
    if ((row.aliases || []).length) detail += " · " + row.aliases.join(", ");
    if (row.match === "alias") detail += " · " + M.t("migration-mapping-alias-only", "alias only");
    source.appendChild(M.el("span", "gb-mig-sub", detail));
    source.title = (row.name || row.address) + " — " + detail;
    node.appendChild(source);

    node.appendChild(M.el("span", "gb-mig-arrow", "\u2192"));

    var select = document.createElement("select");
    select.setAttribute("data-focus-key", "target");
    select.setAttribute("aria-label", M.t("migration-mapping-target", "Target user for {name}", { name: identityLabel(row) }));
    targetOptions(row, select);
    select.value = row.target || "";
    select.setAttribute("data-state", row.match === "duplicate" ? "duplicate" : unresolved ? "unmatched" : "matched");
    select.setAttribute("aria-invalid", String(unresolved));
    if (unresolved) {
      select.setAttribute("title", M.t("migration-mapping-unresolved-field",
        "This field has no decision. Map it or skip it with a reason."));
    }
    var targetValue = M.el("span", "gb-mig-sub gb-mig-map-target-value",
      row.target || M.t("migration-mapping-unmatched-option", "Not mapped"));
    targetValue.setAttribute("aria-hidden", "true");
    var badge = M.el(
      "span",
      "gb-mig-pill",
      row.match === "duplicate"
        ? M.t("migration-mapping-duplicate", "Duplicate target")
        : unresolved
          ? M.t("migration-mapping-unmatched", "Unmatched")
          : M.t("migration-mapping-matched", "Matched")
    );
    badge.setAttribute("data-state", row.match === "duplicate" ? "blocked" : unresolved ? "stale" : "ready");

    select.addEventListener("change", function () {
      row.target = select.value;
      row.action = select.value ? "map" : "unmatched";
      unresolved = isUnmatched(row);
      node.setAttribute("data-unresolved", String(unresolved));
      select.setAttribute("data-state", row.match === "duplicate" ? "duplicate" : unresolved ? "unmatched" : "matched");
      select.setAttribute("aria-invalid", String(unresolved));
      targetValue.textContent = row.target || M.t("migration-mapping-unmatched-option", "Not mapped");
      badge.textContent = row.match === "duplicate"
        ? M.t("migration-mapping-duplicate", "Duplicate target")
        : unresolved
          ? M.t("migration-mapping-unmatched", "Unmatched")
          : M.t("migration-mapping-matched", "Matched");
      badge.setAttribute("data-state", row.match === "duplicate" ? "blocked" : unresolved ? "stale" : "ready");
      markDirty("map");
      renderUnmatched();
      var tableHost = document.querySelector("[data-identity-table]");
      if (tableHost && typeof tableHost._migPaint === "function") tableHost._migPaint();
    });

    node.appendChild(targetValue);
    node.appendChild(select);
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
      measureRows: true,
      rowKey: stableKey,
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
      measureRows: true,
      rowKey: stableKey,
      emptyKey: "migration-unmatched-empty",
      emptyText: "Every identity is mapped.",
      renderRow: function (row, index) {
        var node = M.el("div", "gb-mig-row gb-mig-unmatched-row");
        node.setAttribute("data-row-id", stableKey(row, index));
        node.setAttribute("data-unresolved", "true");
        var info = M.el("span", "gb-mig-map-source");
        info.appendChild(M.el("span", "gb-mig-name", row.name || row.address));
        info.appendChild(M.el("span", "gb-mig-sub", row.address));
        info.title = (row.name || row.address) + " — " + row.address;
        node.appendChild(info);
        var select = document.createElement("select");
        select.setAttribute("data-focus-key", "target");
        select.setAttribute("aria-label", M.t("migration-mapping-target", "Target user for {name}", { name: identityLabel(row) }));
        targetOptions(row, select);
        select.value = row.target || "";
        select.setAttribute("aria-invalid", String(isUnmatched(row)));
        select.addEventListener("change", function () {
          row.target = select.value;
          row.action = select.value ? "map" : "unmatched";
          markDirty("map");
          renderUnmatched();
          renderTable();
        });
        var targetValue = M.el("span", "gb-mig-sub gb-mig-map-target-value",
          row.target || M.t("migration-mapping-unmatched-option", "Not mapped"));
        targetValue.setAttribute("aria-hidden", "true");
        node.appendChild(targetValue);
        node.appendChild(select);
        return node;
      }
    });
  }

  function render() {
    renderVersion();
    renderSummary();
    renderTable();
    renderUnmatched();
    if (M.mappingReview && typeof M.mappingReview.render === "function") M.mappingReview.render();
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
    markDirty: markDirty,
    changes: changes,
    isDirtyNow: function () { return state.mapping.dirty; },
    unmatchedCount: function () { return state.mapping.unmatchedCount; },
    scope: function () { return state.mapping.scope; }
  };
})(window.GBMigration = window.GBMigration || {});
