"use strict";

/* Inventory export: CSV and JSON built only from the snapshot the server
 * returned. No row, count or size is produced locally. */

(function (namespace) {
  var M = namespace;
  var state = M.state;

  function download(name, mime, body) {
    var blob = new Blob([body], { type: mime });
    var url = URL.createObjectURL(blob);
    var anchor = document.createElement("a");
    anchor.href = url;
    anchor.download = name;
    document.body.appendChild(anchor);
    anchor.click();
    anchor.remove();
    URL.revokeObjectURL(url);
  }

  function csvCell(value) {
    var text = value === undefined || value === null ? "" : String(value);
    return '"' + text.replace(/"/g, '""') + '"';
  }

  function exportInventory(format) {
    var inventory = state.inventory;
    if (!inventory.loadedAt) {
      M.status(M.t("migration-inventory-export-empty", "Load an inventory before exporting."), "error");
      return;
    }
    var stamp = new Date().toISOString().replace(/[:.]/g, "-");
    if (format === "json") {
      download(
        "inventory-" + stamp + ".json",
        "application/json",
        JSON.stringify({
          snapshot: inventory.snapshotId,
          totals: inventory.totals,
          surfaces: inventory.surfaces,
          tree: inventory.nodes,
          items: inventory.items
        }, null, 2)
      );
      M.status(M.t("migration-inventory-exported", "Inventory exported from the server snapshot."), "ok");
      return;
    }
    var header = ["id", "surface", "name", "owner", "path", "bytes", "status"];
    var lines = [header.map(csvCell).join(",")];
    inventory.items.forEach(function (item) {
      lines.push(header.map(function (column) {
        return csvCell(item[column]);
      }).join(","));
    });
    download("inventory-" + stamp + ".csv", "text/csv", lines.join("\n"));
    M.status(M.t("migration-inventory-exported", "Inventory exported from the server snapshot."), "ok");
  }

  M.inventory.export = exportInventory;
})(window.GBMigration = window.GBMigration || {});
