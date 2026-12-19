"use strict";

/*
 * Lists — selected-list detail panel and modal keyboard support (#4185).
 *
 * Clicking a card calls window.GBListsDetail.render(list, api) so the list's
 * formatted details (type, count, rule, description) appear in the panel below
 * the grid without replacing the workspace or the membership modal. Actions
 * stay delegated through api callbacks so 07_membership.js can still own the
 * members modal when it is mounted.
 */
(function (window, document) {
  if (window.GBListsDetail) return;

  function fallbackT(key, fallback, params) {
    var text = typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
    if (params) Object.keys(params).forEach(function (name) {
      text = String(text).split("{" + name + "}").join(String(params[name]));
    });
    return text;
  }

  function isFocusable(el, root) {
    if (!el || el.disabled || el.hidden || el.getAttribute("tabindex") === "-1") return false;
    if (String(el.tagName || "").toUpperCase() === "INPUT" && String(el.type || "").toLowerCase() === "hidden") return false;
    for (var node = el; node && node !== root.parentNode; node = node.parentNode) {
      if (node.hidden) return false;
      if (node.style && node.style.display === "none") return false;
      if (node.getAttribute && node.getAttribute("aria-hidden") === "true") return false;
    }
    return true;
  }

  function escapeHtml(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }

  function ensurePanel() {
    var panel = document.getElementById("lists-detail");
    if (panel) return panel;
    var grid = document.getElementById("listsList");
    if (!grid) return null;
    panel = document.createElement("section");
    panel.id = "lists-detail";
    panel.className = "lists-detail";
    panel.hidden = true;
    panel.setAttribute("aria-live", "polite");
    panel.setAttribute("aria-label", fallbackT("lists-detail-title", "List details"));
    if (grid.parentNode) grid.parentNode.insertBefore(panel, grid.nextSibling);
    else document.body.appendChild(panel);
    return panel;
  }

  function conditionText(cond) {
    if (!cond || typeof cond !== "object") return "";
    var ns = window.GBSegments;
    var field = ns && typeof ns.fieldLabel === "function" ? ns.fieldLabel(cond.field || "") : String(cond.field || "");
    var op = ns && typeof ns.operatorLabel === "function" ? ns.operatorLabel(cond.op || "") : String(cond.op || "");
    var value = cond.value;
    if (value == null || value === "") return (field + " " + op).trim();
    if (Array.isArray(value)) value = value.join(", ");
    else if (typeof value === "object") {
      try { value = JSON.stringify(value); } catch (error) { value = String(value); }
    }
    return (field + " " + op + " " + value).trim();
  }

  function describeCriteria(node, t) {
    if (!node || typeof node !== "object") return "";
    if (!Array.isArray(node.groups)) return conditionText(node);
    var parts = node.groups.map(function (child) {
      return Array.isArray(child && child.groups) ? describeCriteria(child, t) : conditionText(child);
    }).filter(Boolean);
    if (!parts.length) return "";
    if (parts.length === 1) return parts[0];
    var mode = node.match === "any"
      ? t("segments-match-any", "Any condition (OR)")
      : t("segments-match-all", "All conditions (AND)");
    return mode + ": " + parts.join(" · ");
  }

  function describeRule(list, t) {
    var criteria = list && list.criteria;
    if (typeof criteria === "string") {
      try { criteria = JSON.parse(criteria); } catch (error) { criteria = null; }
    }
    var structured = describeCriteria(criteria, t);
    if (structured) return structured;
    var raw = String(list && list.query_text || "").trim();
    if (raw) {
      try {
        var parsed = describeCriteria(JSON.parse(raw), t);
        if (parsed) return parsed;
      } catch (error) { void error; }
      return raw;
    }
    return t("lists-rule-manual", "Manual membership");
  }

  function typeLabel(type, t) {
    return type === "dynamic" ? t("lists-dynamic", "Dynamic") : t("lists-static", "Static");
  }

  function formatDate(value) {
    if (!value) return "";
    var date = new Date(value);
    if (isNaN(date.getTime())) return "";
    try { return date.toLocaleDateString(); } catch (error) { return date.toISOString().slice(0, 10); }
  }

  function render(list, api) {
    var panel = ensurePanel();
    if (!panel) return;
    if (!list) {
      panel.hidden = true;
      panel.innerHTML = "";
      return;
    }
    var safe = api && typeof api.t === "function" ? api.t : fallbackT;
    var esc = api && typeof api.escapeHtml === "function" ? api.escapeHtml : escapeHtml;
    var id = String(list.id || "");
    var type = list.list_type || "static";
    var count = list.member_count != null ? list.member_count : (list.contact_count != null ? list.contact_count : 0);
    var rule = describeRule(list, safe);
    var updated = formatDate(list.updated_at || list.created_at);
    var description = String(list.description || "").trim();
    panel.hidden = false;
    panel.innerHTML = '<div class="lists-detail-header">'
      + '<div class="lists-detail-heading">'
      + '<h2 class="lists-detail-title">' + esc(list.name || safe("lists-unnamed", "List")) + "</h2>"
      + '<div class="lists-detail-meta">'
      + '<span class="list-type ' + esc(type) + '">' + esc(typeLabel(type, safe)) + "</span>"
      + '<span class="lists-detail-count">' + esc(safe("lists-member-count", "{count} members", { count: count })) + "</span>"
      + (updated ? '<span class="lists-detail-updated">' + esc(safe("lists-updated", "Updated {date}", { date: updated })) + "</span>" : "")
      + "</div></div>"
      + '<div class="lists-detail-actions">'
      + '<button type="button" class="btn-primary" data-detail-action="edit" data-id="' + esc(id) + '">' + esc(safe("action-edit", "Edit")) + "</button>"
      + '<button type="button" class="btn-secondary" data-detail-action="members" data-id="' + esc(id) + '">' + esc(safe("lists-members-title", "Members")) + "</button>"
      + '<button type="button" class="btn-secondary" data-detail-action="export" data-id="' + esc(id) + '">' + esc(safe("action-export", "Export")) + "</button>"
      + '<button type="button" class="btn-danger" data-detail-action="delete" data-id="' + esc(id) + '">' + esc(safe("action-delete", "Delete")) + "</button>"
      + "</div></div>"
      + '<div class="lists-detail-grid">'
      + '<div class="lists-detail-field"><span class="lists-detail-label">' + esc(safe("lists-rule-label", "Rule")) + "</span>"
      + '<div class="lists-detail-value">' + esc(rule) + "</div></div>"
      + (description
        ? '<div class="lists-detail-field"><span class="lists-detail-label">' + esc(safe("lists-description-label", "Description"))
          + '</span><div class="lists-detail-value">' + esc(description) + "</div></div>"
        : "")
      + "</div>";
    panel.querySelectorAll("[data-detail-action]").forEach(function (btn) {
      btn.addEventListener("click", function () {
        var action = btn.getAttribute("data-detail-action");
        var listId = btn.getAttribute("data-id");
        if (action === "edit" && api && api.edit) api.edit(listId);
        else if (action === "members" && api && api.members) api.members(listId);
        else if (action === "export" && api && api.exportList) api.exportList(listId);
        else if (action === "delete" && api && api.remove) api.remove(listId);
      });
    });
  }

  function onKeydown(event) {
    if (!event) return;
    var openIds = ["list-modal", "delete-modal", "import-modal"];
    var openModal = null;
    var openId = "";
    for (var i = 0; i < openIds.length; i++) {
      var candidate = document.getElementById(openIds[i]);
      if (candidate && candidate.style.display !== "none") { openModal = candidate; openId = openIds[i]; break; }
    }
    if (!openModal) return;
    if (event.key === "Escape") {
      event.preventDefault();
      if (openId === "list-modal" && typeof window.hideListModal === "function") window.hideListModal();
      else if (openId === "delete-modal" && typeof window.hideDeleteModal === "function") window.hideDeleteModal();
      else if (typeof window.hideImportModal === "function") window.hideImportModal();
      return;
    }
    if (event.key !== "Tab") return;
    var focusable = Array.prototype.slice.call(openModal.querySelectorAll("button, input, select, textarea, [tabindex]")).filter(function (el) {
      return isFocusable(el, openModal);
    });
    if (!focusable.length) return;
    var first = focusable[0];
    var last = focusable[focusable.length - 1];
    if (event.shiftKey && document.activeElement === first) {
      event.preventDefault();
      last.focus();
    } else if (!event.shiftKey && document.activeElement === last) {
      event.preventDefault();
      first.focus();
    }
  }

  function onQueryInput(event) {
    if (!event || !event.target || event.target.id !== "list-form-query") return;
    var hidden = document.getElementById("list-form-segment-json");
    if (hidden && hidden.value) hidden.value = "";
  }

  if (!document.__gbListsDetailKeys) {
    document.__gbListsDetailKeys = true;
    document.addEventListener("keydown", onKeydown);
    document.addEventListener("input", onQueryInput);
  }

  window.GBListsDetail = {
    ensurePanel: ensurePanel,
    render: render,
    describeRule: describeRule
  };
})(window, document);
