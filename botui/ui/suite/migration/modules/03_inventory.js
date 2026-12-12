"use strict";

/* Inventory panel: server snapshot → summary, folder tree and item list.
 * Everything rendered here is read from GET /api/migrations/:id/inventory;
 * no row is synthesised in the browser. */

(function (namespace) {
  var M = namespace;
  var state = M.state;
  var ROW_HEIGHT = 32;

  /* Windowed list: only the visible slice lives in the DOM, so a 10k-row
   * inventory or mapping never builds 10k nodes (#3134 "virtualizes long
   * tables"). Returns a repaint function for callers that mutate rows. */
  function virtualList(container, options) {
    if (!container) return null;
    var rows = options.rows || [];
    var renderRow = options.renderRow;
    var rowHeight = options.rowHeight || ROW_HEIGHT;
    var emptyKey = options.emptyKey;
    var emptyText = options.emptyText;

    if (container._migPaint) {
      container.removeEventListener("scroll", container._migPaint);
      container._migPaint = null;
    }
    container.innerHTML = "";
    if (!rows.length) {
      container.appendChild(M.el("div", "gb-mig-empty", M.t(emptyKey, emptyText)));
      return null;
    }

    var spacer = M.el("div", "gb-mig-vspacer");
    spacer.style.height = rows.length * rowHeight + "px";
    var win = M.el("div", "gb-mig-vwin");
    spacer.appendChild(win);
    container.appendChild(spacer);

    function paint() {
      var viewport = container.clientHeight || 380;
      var start = Math.max(0, Math.floor(container.scrollTop / rowHeight) - 4);
      var end = Math.min(rows.length, Math.ceil((container.scrollTop + viewport) / rowHeight) + 4);
      win.style.transform = "translateY(" + start * rowHeight + "px)";
      var fragment = document.createDocumentFragment();
      for (var index = start; index < end; index += 1) {
        fragment.appendChild(renderRow(rows[index], index));
      }
      win.textContent = "";
      win.appendChild(fragment);
    }

    container._migPaint = paint;
    container.addEventListener("scroll", paint, { passive: true });
    paint();
    return paint;
  }

  function flatten(nodes, expanded, depth, out) {
    var list = out || [];
    (nodes || []).forEach(function (node) {
      var row = Object.assign({}, node, { depth: depth });
      list.push(row);
      var children = node.children || node.nodes || [];
      if (children.length && expanded[row.id] !== false) {
        flatten(children, expanded, depth + 1, list);
      }
    });
    return list;
  }

  function ingest(payload) {
    var inventory = state.inventory;
    var snapshot = M.pick(payload, ["snapshot", "current_snapshot"], null);
    inventory.snapshotId = M.pick(payload, ["snapshot_id", "run_id"], null) ||
      M.pick(snapshot, ["id"], inventory.snapshotId);
    inventory.snapshots = M.pick(payload, ["snapshots", "versions"], inventory.snapshots) || [];
    inventory.totals = M.pick(payload, ["totals", "summary"], null);
    inventory.tables = M.pick(payload, ["tables"], []) || [];
    inventory.surfaces = M.pick(payload, ["surfaces", "by_surface"], []) || [];
    inventory.nodes = M.pick(payload, ["tree", "folders", "nodes"], []) || [];
    inventory.items = M.pick(payload, ["items", "entries"], []) || [];
    inventory.loadedAt = new Date().toISOString();
    inventory.selectedPath = "";
    renderSnapshotOptions();
  }

  function renderSnapshotOptions() {
    var select = document.querySelector("[data-snapshot]");
    if (!select) return;
    select.textContent = "";
    var snapshots = state.inventory.snapshots || [];
    if (!snapshots.length) {
      var option = M.el("option", null, M.t("migration-inventory-snapshot-current", "Current snapshot"));
      option.value = state.inventory.snapshotId || "";
      select.appendChild(option);
      return;
    }
    snapshots.forEach(function (snapshot) {
      var item = M.el(
        "option",
        null,
        (M.t("migration-inventory-snapshot-version", "Snapshot {version}") + " · " +
          (snapshot.created_at || ""))
          .replace("{version}", snapshot.version === undefined ? "—" : String(snapshot.version))
      );
      item.value = snapshot.id || "";
      if (snapshot.id === state.inventory.snapshotId) item.selected = true;
      select.appendChild(item);
    });
  }

  function statusTone(itemStatus) {
    if (itemStatus === "unsupported") return "warn";
    if (itemStatus === "oversized") return "warn";
    return null;
  }

  function renderStats() {
    var host = document.querySelector("[data-inventory-stats]");
    if (!host) return;
    host.textContent = "";
    var totals = state.inventory.totals;
    if (!totals) {
      host.appendChild(M.el("div", "gb-mig-empty",
        M.t("migration-inventory-no-totals", "The snapshot has no totals.")));
      return;
    }
    if (M.pick(totals, ["tables"], null) !== null) {
      var xrmCards = [
        {
          key: "tables",
          label: M.t("migration-inventory-xrm-tables", "Legacy tables"),
          value: M.fmtInt(M.pick(totals, ["tables"], 0))
        },
        {
          key: "rows",
          label: M.t("migration-inventory-xrm-rows", "Legacy rows"),
          value: M.fmtInt(M.pick(totals, ["rows"], 0))
        },
        {
          key: "archive",
          label: M.t("migration-inventory-xrm-archive", "Archive-only tables"),
          value: M.fmtInt(M.pick(totals, ["archive_only_tables"], 0)),
          tone: M.pick(totals, ["archive_only_tables"], 0) > 0 ? "warn" : null
        },
        {
          key: "unreviewed",
          label: M.t("migration-inventory-xrm-unreviewed", "Unreviewed tables"),
          value: M.fmtInt(M.pick(totals, ["unreviewed_tables"], 0)),
          tone: M.pick(totals, ["unreviewed_tables"], 0) > 0 ? "warn" : null
        }
      ];
      xrmCards.forEach(function (card) {
        var node = M.el("div", "gb-mig-stat");
        if (card.tone) node.setAttribute("data-tone", card.tone);
        node.appendChild(M.el("span", "gb-mig-stat-label", card.label));
        node.appendChild(M.el("span", "gb-mig-stat-value", card.value));
        host.appendChild(node);
      });
      return;
    }
    var largest = M.pick(totals, ["largest", "largest_item"], null);
    var cards = [
      {
        key: "items",
        label: M.t("migration-inventory-total-items", "Items"),
        value: M.fmtInt(M.pick(totals, ["items", "item_count", "count"], 0))
      },
      {
        key: "bytes",
        label: M.t("migration-inventory-total-bytes", "Total size"),
        value: M.fmtBytes(M.pick(totals, ["bytes", "total_bytes"], 0))
      },
      {
        key: "largest",
        label: M.t("migration-inventory-largest", "Largest item"),
        value: largest
          ? M.fmtBytes(M.pick(largest, ["bytes", "size"], 0))
          : M.t("migration-inventory-none", "None")
      },
      {
        key: "unsupported",
        label: M.t("migration-inventory-unsupported", "Unsupported types"),
        value: M.fmtInt(M.pick(totals, ["unsupported", "unsupported_items"], 0)),
        tone: M.pick(totals, ["unsupported"], 0) > 0 ? "warn" : null
      },
      {
        key: "quota",
        label: M.t("migration-inventory-quota", "Estimated target storage"),
        value: M.fmtBytes(M.pick(totals, ["estimated_storage", "estimated_bytes", "quota_bytes"], 0))
      }
    ];
    cards.forEach(function (card) {
      var node = M.el("div", "gb-mig-stat");
      if (card.tone) node.setAttribute("data-tone", card.tone);
      node.appendChild(M.el("span", "gb-mig-stat-label", card.label));
      node.appendChild(M.el("span", "gb-mig-stat-value", card.value));
      host.appendChild(node);
    });
    if (largest && M.pick(largest, ["name"], "")) {
      var note = M.el("p", "gb-mig-note gb-mig-mono", M.pick(largest, ["name"], ""));
      host.appendChild(note);
    }
  }

  function renderSurfaceFilters() {
    var host = document.querySelector("[data-surface-filters]");
    if (!host) return;
    host.textContent = "";
    var surfaces = state.inventory.surfaces || [];
    if (!surfaces.length) return;
    surfaces.forEach(function (surface) {
      var key = surface.key || surface.surface || "identity";
      var chip = M.el(
        "button",
        "gb-mig-chip",
        M.surfaceLabel(key) + " · " + M.fmtInt(M.pick(surface, ["items", "count"], 0))
      );
      chip.type = "button";
      chip.setAttribute("data-surface", key);
      chip.setAttribute("aria-pressed", String(state.inventory.surface === key));
      chip.addEventListener("click", function () {
        state.inventory.surface = state.inventory.surface === key ? "all" : key;
        renderSurfaceFilters();
        renderItems();
      });
      host.appendChild(chip);
    });
  }

  function filteredItems() {
    var inventory = state.inventory;
    var query = (inventory.query || "").toLowerCase();
    return (inventory.items || []).filter(function (item) {
      var surface = item.surface || item.surface_key || "";
      if (inventory.surface !== "all" && surface !== inventory.surface) return false;
      var itemStatus = item.status || "supported";
      if (inventory.status !== "all" && itemStatus !== inventory.status) return false;
      if (inventory.selectedPath) {
        var path = String(item.path || "");
        if (path.indexOf(inventory.selectedPath) !== 0) return false;
      }
      if (!query) return true;
      var haystack = [item.name, item.owner, item.path, item.id].join(" ").toLowerCase();
      return haystack.indexOf(query) !== -1;
    });
  }

  function renderItems() {
    var host = document.querySelector("[data-inventory-list]");
    var count = document.querySelector("[data-inventory-count]");
    if (!host) return;
    var rows = filteredItems();
    if (count) {
      count.textContent = M.t("migration-inventory-shown", "{shown} of {total}", {
        shown: M.fmtInt(rows.length),
        total: M.fmtInt((state.inventory.items || []).length)
      });
    }
    virtualList(host, {
      rows: rows,
      emptyKey: "migration-inventory-items-empty",
      emptyText: "No items match this filter.",
      renderRow: function (item) {
        var row = M.el("div", "gb-mig-row gb-mig-tree-row gb-mig-item-row");
        row.setAttribute("role", "listitem");
        var name = M.el("span", "gb-mig-name", item.name || item.id || "");
        if (item.owner) name.title = String(item.owner);
        row.appendChild(name);
        var surface = M.el("span", "gb-mig-num", M.surfaceLabel(item.surface || ""));
        row.appendChild(surface);
        var size = M.el("span", "gb-mig-num", M.fmtBytes(M.pick(item, ["bytes", "size"], 0)));
        if (statusTone(item.status)) {
          size.setAttribute("data-status", item.status);
          size.title = M.t(M.key("status", item.status || "supported"), item.status || "");
        }
        row.appendChild(size);
        return row;
      }
    });
  }

  function renderTree() {
    var host = document.querySelector("[data-inventory-tree]");
    if (!host) return;
    if (!state.inventory.nodes.length) {
      host.textContent = "";
      host.appendChild(M.el("div", "gb-mig-empty",
        M.t("migration-inventory-tree-empty", "The snapshot has no folder tree.")));
      return;
    }
    var expanded = state.inventory.expanded || {};
    state.inventory.expanded = expanded;
    var rows = flatten(state.inventory.nodes, expanded, 0, []);
    virtualList(host, {
      rows: rows,
      emptyKey: "migration-inventory-tree-empty",
      emptyText: "The snapshot has no folder tree.",
      renderRow: function (node) {
        var row = M.el("div", "gb-mig-row gb-mig-tree-row");
        row.setAttribute("role", "treeitem");
        row.setAttribute("aria-level", String(node.depth + 1));
        row.setAttribute("data-depth", String(node.depth));
        var children = node.children || node.nodes || [];
        if (children.length) {
          row.setAttribute("aria-expanded", String(expanded[node.id] !== false));
        }
        var nameWrap = M.el("span", "gb-mig-tree-name");
        nameWrap.style.paddingLeft = node.depth * 14 + "px";
        var caret = M.el("button", "gb-mig-caret");
        caret.type = "button";
        caret.setAttribute("aria-label",
          M.t("migration-inventory-toggle", "Expand or collapse"));
        caret.setAttribute("data-expanded", String(expanded[node.id] !== false));
        if (!children.length) caret.setAttribute("data-leaf", "true");
        caret.addEventListener("click", function () {
          expanded[node.id] = expanded[node.id] === false;
          renderTree();
        });
        nameWrap.appendChild(caret);
        nameWrap.appendChild(M.el("span", "gb-mig-name", node.name || node.id || ""));
        row.appendChild(nameWrap);
        row.appendChild(M.el("span", "gb-mig-num", M.fmtInt(M.pick(node, ["items", "count"], 0))));
        row.appendChild(M.el("span", "gb-mig-num", M.fmtBytes(M.pick(node, ["bytes", "size"], 0))));
        row.addEventListener("click", function (event) {
          if (event.target === caret) return;
          state.inventory.selectedPath = state.inventory.selectedPath === node.path ? "" : (node.path || node.id || "");
          renderItems();
        });
        return row;
      }
    });
  }

  function renderXrmTables() {
    var host = document.querySelector("[data-inventory-list]");
    var count = document.querySelector("[data-inventory-count]");
    if (!host) return;
    var rows = state.inventory.tables || [];
    if (count) {
      count.textContent = M.t("migration-inventory-xrm-shown", "{count} legacy tables", {
        count: M.fmtInt(rows.length)
      });
    }
    virtualList(host, {
      rows: rows,
      rowHeight: 40,
      emptyKey: "migration-inventory-xrm-empty",
      emptyText: "The snapshot reported no legacy table.",
      renderRow: function (table) {
        var row = M.el("div", "gb-mig-row gb-mig-item-row gb-mig-xrm-row");
        row.setAttribute("role", "listitem");
        row.appendChild(M.el("span", "gb-mig-name", table.table || ""));
        row.appendChild(M.el("span", "gb-mig-num", table.area || ""));
        row.appendChild(M.el("span", "gb-mig-num", M.fmtInt(table.source_rows || 0)));
        var checksum = M.el("span", "gb-mig-num gb-mig-mono",
          String(table.checksum || "").slice(0, 12));
        if (table.checksum) checksum.title = table.checksum;
        row.appendChild(checksum);
        var archive = M.el("span", "gb-mig-pill",
          table.archive_only
            ? M.t("migration-inventory-xrm-archive-only", "Archive only")
            : M.t("migration-inventory-xrm-mapped", "Mappable"));
        archive.setAttribute("data-state", table.archive_only ? "stale" : "ready");
        if (table.reason) archive.title = table.reason;
        row.appendChild(archive);
        return row;
      }
    });
  }

  function render() {
    renderStats();
    if ((state.inventory.tables || []).length) {
      renderXrmTables();
      return;
    }
    renderSurfaceFilters();
    renderTree();
    renderItems();
  }

  M.inventory = {
    load: function (snapshotId) {
      return M.api.getInventory(snapshotId).then(function (payload) {
        ingest(payload);
        render();
        return payload;
      });
    },
    rescan: function () {
      return M.api.rescan().then(function () {
        return M.inventory.load();
      });
    },
    render: render,
    virtualList: virtualList
  };
})(window.GBMigration = window.GBMigration || {});
