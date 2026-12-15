"use strict";
// #4129 — one sidebar row renderer for the offline fallback. The server renders
// the same card from `DocumentMetadata`; this module keeps the fallback list
// honest about shares instead of showing a shared document as an owned file.
(function () {
  var ROLE_FALLBACK = {
    viewer: "Can view",
    commenter: "Can comment",
    editor: "Can edit",
    owner: "Owner"
  };

  function escapeHtml(value) {
    return String(value === null || value === undefined ? "" : value)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;");
  }

  function t(key, fallback, params) {
    var text = fallback;
    if (typeof docsT === "function") text = docsT(key, fallback, params);
    else if (typeof window.gbT === "function") text = window.gbT(key, fallback, params);
    if (params && typeof params === "object") {
      Object.keys(params).forEach(function (name) {
        text = String(text).replace(
          new RegExp("\\{\\s*\\$?" + name + "\\s*\\}", "g"),
          String(params[name])
        );
      });
    }
    return text;
  }

  function roleLabel(row) {
    var role = String((row && (row.shared_role || row.sharedRole)) || "").toLowerCase();
    if (!ROLE_FALLBACK[role]) return "";
    return t("docs-role-" + role, ROLE_FALLBACK[role]);
  }

  function shareBadge(row) {
    if (!row || row.shared !== true) return "";
    var owner = String(row.owner_name || row.ownerName || "").trim();
    var label = owner
      ? t("docs-shared-by", "Shared by { $owner }", { owner: owner })
      : t("docs-shared-with-you", "Shared with you");
    var role = roleLabel(row);
    var badge = '<span class="dc-share-badge">' + escapeHtml(label) + "</span>";
    return badge + (role ? '<span class="dc-share-role">' + escapeHtml(role) + "</span>" : "");
  }

  function rowHtml(item) {
    var title = (item && item.title) || "Untitled Document";
    var badge = shareBadge(item || {});
    return (
      '<button type="button" class="dc-file-row" data-doc-id="' +
      escapeHtml(item && item.id) +
      '" style="display:block;width:100%;text-align:left;padding:10px 12px;margin:0 0 4px;border:0;border-radius: var(--id-radius-sm);background:transparent;color:var(--id-ink);font-size: var(--id-text-xs);cursor:pointer;">' +
      escapeHtml(title) +
      (badge ? '<span class="dc-share-line">' + badge + "</span>" : "") +
      "</button>"
    );
  }

  function html(items) {
    return (items || []).map(rowHtml).join("");
  }

  window.DocsSidebarRows = { badge: shareBadge, html: html, roleLabel: roleLabel, row: rowHtml };
})();
