"use strict";

/* Preview source for the Migration console — RIG / REVIEW ONLY.
 *
 * Selected only when window.GB_MIGRATION_PREVIEW === true (never set by the
 * suite shell). It exists so the inventory, mapping and dry-run screens can be
 * reviewed and screenshotted while the engine (#3124) is still unbuilt. The
 * console labels the whole screen "preview data" while it is active; the live
 * path never touches this module.
 *
 * Deterministic, placeholder data only: example.com addresses, no tenant, no
 * token, no customer record. */

(function (namespace) {
  var M = namespace;
  var surfaces = M.SURFACES || ["identity", "mail", "calendar", "contacts", "files", "knowledge", "bots", "settings"];

  function pad(value, width) {
    var text = String(value);
    while (text.length < width) text = "0" + text;
    return text;
  }

  /* Seeded LCG keeps the fixture identical between reloads. */
  var seed = 20261208;
  function nextRandom() {
    seed = (seed * 1103515245 + 12345) % 2147483648;
    return seed / 2147483648;
  }

  function buildNodes(prefix, depth, index) {
    var count = depth === 1 ? 2 : 3;
    var nodes = [];
    for (var i = 0; i < count; i += 1) {
      var node = {
        id: prefix + "/" + pad(index * 10 + i, 2),
        name: "folder-" + pad(index * 10 + i, 2),
        depth: depth,
        items: 0,
        bytes: 0,
        unsupported: depth === 3 && i === 1 ? 2 : 0,
        children: []
      };
      if (depth < 3) {
        node.children = buildNodes(node.id, depth + 1, index * 10 + i);
      } else {
        node.items = 6 + Math.round(nextRandom() * 54);
        node.bytes = Math.round(nextRandom() * 2.4e8) + 4e5;
      }
      nodes.push(node);
    }
    return nodes;
  }

  function rollUp(nodes) {
    var total = { items: 0, bytes: 0, unsupported: 0 };
    nodes.forEach(function (node) {
      var nested = rollUp(node.children || []);
      node.items += nested.items;
      node.bytes += nested.bytes;
      total.items += node.items;
      total.bytes += node.bytes;
      total.unsupported += node.unsupported + nested.unsupported;
    });
    return total;
  }

  var folders = buildNodes("root", 1, 0);
  var folderTotals = rollUp(folders);

  var users = [];
  for (var i = 1; i <= 200; i += 1) {
    var aliasOnly = i % 17 === 0;
    var address = aliasOnly ? "legacy" + pad(i, 3) + "@example.com" : "user" + pad(i, 3) + "@example.com";
    users.push({
      id: "u-" + pad(i, 3),
      name: "Person " + pad(i, 3),
      address: address,
      aliases: aliasOnly ? ["user" + pad(i, 3) + "@example.com"] : [],
      type: i % 13 === 0 ? "shared" : "user",
      match: aliasOnly ? "alias" : i % 11 === 0 ? "none" : "exact",
      targetAddress: aliasOnly || i % 11 === 0 ? "" : address.replace("@example.com", "@target.example"),
      suggestions: aliasOnly || i % 11 === 0 ? [] : [address.replace("@example.com", "@target.example")],
      action: aliasOnly || i % 11 === 0 ? "unmatched" : "map"
    });
  }

  var longPrefix = "long.identity.with.shared.prefix.that.overflows.narrow.mapping.rows.";
  var longA = longPrefix + "source-aaaa@example.com";
  var longB = longPrefix + "source-bbbb@example.com";
  var longTargetA = longPrefix + "target-aaaa@target.example";
  var longTargetB = longPrefix + "target-bbbb@target.example";
  var duplicateTarget = "shared.destination@target.example";
  users.push({
    id: "u-201",
    name: "Person Same Name",
    address: longA,
    aliases: [],
    type: "user",
    match: "exact",
    targetAddress: longTargetA,
    suggestions: [longTargetA],
    action: "map"
  });
  users.push({
    id: "u-202",
    name: "Person Same Name",
    address: longB,
    aliases: [],
    type: "user",
    match: "exact",
    targetAddress: longTargetB,
    suggestions: [longTargetB],
    action: "map"
  });
  users.push({
    id: "u-203",
    name: "Duplicate One",
    address: "duplicate.one@example.com",
    aliases: [],
    type: "user",
    match: "duplicate",
    targetAddress: duplicateTarget,
    suggestions: [duplicateTarget],
    action: "map"
  });
  users.push({
    id: "u-204",
    name: "Duplicate Two",
    address: "duplicate.two@example.com",
    aliases: [],
    type: "user",
    match: "duplicate",
    targetAddress: duplicateTarget,
    suggestions: [duplicateTarget],
    action: "map"
  });
  users.push({
    id: "u-205",
    name: "Unmatched Long Name",
    address: "unmatched." + longPrefix + "omega@example.com",
    aliases: [],
    type: "user",
    match: "none",
    targetAddress: "",
    suggestions: [],
    action: "unmatched"
  });

  var mailItems = [];
  for (var m = 1; m <= 340; m += 1) {
    mailItems.push({
      id: "mail-" + pad(m, 4),
      surface: "mail",
      name: "message-" + pad(m, 4) + ".eml",
      owner: users[m % users.length].address,
      path: "/mail/user" + pad((m % users.length) + 1, 3) + "/INBOX",
      bytes: Math.round(nextRandom() * 240000) + 900,
      status: m % 97 === 0 ? "unsupported" : "supported"
    });
  }

  var filesItems = [];
  for (var f = 1; f <= 260; f += 1) {
    filesItems.push({
      id: "file-" + pad(f, 4),
      surface: "files",
      name: "document-" + pad(f, 4) + (f % 5 === 0 ? ".docx" : ".pdf"),
      owner: users[f % users.length].address,
      path: "/drives/shared/folder-" + pad(f % 20, 2),
      bytes: Math.round(nextRandom() * 5e7) + 12000,
      status: f % 53 === 0 ? "oversized" : "supported"
    });
  }

  var items = mailItems.concat(filesItems);
  var largest = items.reduce(function (best, item) {
    return !best || item.bytes > best.bytes ? item : best;
  }, null);

  var snapshots = [
    { id: "snap-prev", version: 1, created_at: "2026-12-04T09:12:00Z" },
    { id: "snap-current", version: 2, created_at: "2026-12-08T11:40:00Z" }
  ];

  var inventory = {
    job: { id: "job-preview", target_org: "target.example", source: "microsoft-365" },
    snapshot: { id: "snap-current", version: 2, created_at: "2026-12-08T11:40:00Z" },
    snapshots: snapshots,
    totals: {
      items: items.length + folderTotals.items,
      bytes: items.reduce(function (sum, item) { return sum + item.bytes; }, 0) + folderTotals.bytes,
      largest: largest ? { name: largest.name, bytes: largest.bytes } : null,
      unsupported: items.filter(function (item) { return item.status === "unsupported"; }).length,
      estimated_storage: Math.round((items.reduce(function (sum, item) { return sum + item.bytes; }, 0) + folderTotals.bytes) * 1.15)
    },
    surfaces: [
      { key: "identity", items: users.length, bytes: 0, unsupported: 0 },
      { key: "mail", items: mailItems.length, bytes: mailItems.reduce(function (s, i2) { return s + i2.bytes; }, 0), unsupported: mailItems.filter(function (i3) { return i3.status === "unsupported"; }).length },
      { key: "files", items: filesItems.length, bytes: filesItems.reduce(function (s, i4) { return s + i4.bytes; }, 0), unsupported: filesItems.filter(function (i5) { return i5.status === "oversized"; }).length },
      { key: "calendar", items: 412, bytes: 0, unsupported: 0 },
      { key: "contacts", items: 176, bytes: 0, unsupported: 0 },
      { key: "knowledge", items: 38, bytes: 0, unsupported: 0 },
      { key: "bots", items: 4, bytes: 0, unsupported: 0 },
      { key: "settings", items: 1, bytes: 0, unsupported: 0 }
    ],
    tree: folders,
    items: items
  };

  var mapVersion = 3;
  var mapping = {
    version: mapVersion,
    targets: users.slice(0, 40).map(function (user) {
      return { address: user.address.replace("@example.com", "@target.example"), name: user.name };
    }).concat([
      { address: longTargetA, name: "Person Same Name" },
      { address: longTargetB, name: "Person Same Name" },
      { address: duplicateTarget, name: "Duplicate Target" }
    ]),
    rows: users
  };

  function clone(value) {
    return JSON.parse(JSON.stringify(value));
  }

  window.GBMigrationPreview = {
    listJobs: function () {
      return Promise.resolve({ jobs: [{ id: "job-preview", state: "draft", target_org: "target.example" }] });
    },
    getJob: function () {
      return Promise.resolve({
        id: "job-preview",
        state: "draft",
        target_org: "target.example",
        source: "microsoft-365",
        targets: mapping.targets,
        map: { version: mapVersion, rows: mapping.rows }
      });
    },
    getInventory: function () {
      return Promise.resolve(clone(inventory));
    },
    rescan: function () {
      return Promise.resolve({ snapshot: snapshots[1], snapshots: snapshots });
    },
    saveMap: function (body) {
      mapVersion += 1;
      var saved = { version: mapVersion };
      if (body && Array.isArray(body.rows)) {
        body.rows.forEach(function (row) {
          mapping.rows.forEach(function (candidate) {
            if (candidate.id !== row.id) return;
            candidate.targetAddress = row.target || "";
            candidate.action = row.target ? "map" : row.action;
          });
        });
      }
      return Promise.resolve(saved);
    },
    dryRun: function (body) {
      var unmatched = mapping.rows.filter(function (row) { return !row.targetAddress; });
      var duplicates = {};
      mapping.rows.forEach(function (row) {
        var key = (row.targetAddress || "").toLowerCase();
        if (!key) return;
        duplicates[key] = (duplicates[key] || 0) + 1;
      });
      var conflicts = [];
      unmatched.slice(0, 40).forEach(function (row) {
        conflicts.push({
          class: "blocking",
          code: "unmapped_identity",
          surface: "identity",
          item: row.address,
          message: "No target user for " + row.address + "."
        });
      });
      Object.keys(duplicates).forEach(function (key) {
        if (duplicates[key] < 2) return;
        conflicts.push({
          class: "blocking",
          code: "duplicate_target_address",
          surface: "identity",
          item: key,
          message: "Target address " + key + " would be used " + duplicates[key] + " times."
        });
      });
      items.filter(function (item) { return item.status === "unsupported"; }).slice(0, 8).forEach(function (item) {
        conflicts.push({
          class: "info",
          code: "unsupported_type",
          surface: item.surface,
          item: item.name,
          message: "Unsupported type will be skipped: " + item.path + "."
        });
      });
      items.filter(function (item) { return item.status === "oversized"; }).slice(0, 6).forEach(function (item) {
        conflicts.push({
          class: "warning",
          code: "oversized_item",
          surface: item.surface,
          item: item.name,
          message: "Item is larger than the per-item limit (" + M.fmtBytes(item.bytes) + ")."
        });
      });
      var accepted = {};
      (body && body.acceptances ? body.acceptances : []).forEach(function (entry) {
        accepted[entry.code + "|" + entry.item] = entry.reason;
      });
      conflicts = conflicts.map(function (conflict) {
        if (conflict.class !== "warning") return conflict;
        var reason = accepted[conflict.code + "|" + conflict.item];
        return reason ? Object.assign({}, conflict, { accepted: true, reason: reason }) : conflict;
      });
      var blocking = conflicts.filter(function (c) { return c.class === "blocking"; }).length;
      return Promise.resolve({
        status: blocking ? "blocked" : "ready",
        snapshot_id: "snap-current",
        map_version: mapVersion,
        conflicts: conflicts,
        estimate: {
          bytes: 1.42e9,
          seconds_min: 3240,
          seconds_max: 5400,
          api_calls: 18240,
          quota_bytes: 1.9e9
        },
        report: {
          id: "report-dryrun-preview",
          signed_at: "2026-12-08T12:02:00Z",
          signature: "preview-not-a-real-signature"
        }
      });
    },
    reportUrl: function () {
      return "";
    }
  };
})(window.GBMigration = window.GBMigration || {});
