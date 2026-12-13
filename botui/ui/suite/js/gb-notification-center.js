"use strict";
// #3603 — DOM for the notification center owned by GBToasts.
//
// GBToasts owns the data (server feed + local toasts) and all state changes;
// this module only renders the panel and delegates clicks. Splitting it keeps
// gb-toasts.js below the file-size limit and makes the delivered/seen/acted
// labels testable without a browser.
(function (window) {
  if (!window || window.GBNotificationCenter) return;

  function esc(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;");
  }

  function itemHtml(item) {
    var stateClass = "gb-nc-state-" + esc(item.state || "delivered");
    var actions = (item.actions || []).map(function (action) {
      return '<button type="button" class="gb-nc-action" data-nc-action="' + esc(action.action) +
        '" data-nc-id="' + esc(item.id) + '">' + esc(action.label) + "</button>";
    }).join("");
    var open = item.appId
      ? '<button type="button" class="gb-nc-open" data-nc-id="' + esc(item.id) +
        '" data-app="' + esc(item.appId) + '" data-params="' + esc(JSON.stringify(item.params || {})) +
        '">' + esc(item.openLabel) + "</button>"
      : "";
    return '<article class="gb-nc-item gb-nc-' + esc(item.kind || "info") + '" data-nc-item="' + esc(item.id) + '">' +
      '<div class="gb-nc-title">' + esc(item.title) + "</div>" +
      '<div class="gb-nc-msg">' + esc(item.body) + "</div>" +
      '<div class="gb-nc-meta"><span class="gb-nc-badge ' + stateClass + '">' + esc(item.stateLabel) + "</span>" +
      '<span class="gb-nc-time">' + esc(item.time) + "</span></div>" +
      '<div class="gb-nc-actions">' + open + actions + "</div>" +
      "</article>";
  }

  function render(center, model) {
    model = model || {};
    var items = model.items || [];
    center.setAttribute("role", "dialog");
    center.setAttribute("aria-modal", "false");
    center.setAttribute("aria-label", model.title || "");
    center.innerHTML =
      '<div class="gb-nc-header"><h3>' + esc(model.title) + '</h3>' +
      '<button id="gbNcClear" type="button">' + esc(model.clearLabel) + "</button></div>" +
      '<div class="gb-nc-list" role="list">' +
      (items.length
        ? items.map(function (item) {
            return '<div role="listitem">' + itemHtml(item) + "</div>";
          }).join("")
        : '<div class="gb-nc-empty">' + esc(model.empty) + "</div>") +
      "</div>";
  }

  function closest(node, selector) {
    while (node) {
      if (node.matches && node.matches(selector)) return node;
      node = node.parentNode;
    }
    return null;
  }

  function bind(center, model) {
    center.addEventListener("click", function (event) {
      var target = event.target || {};
      var clear = closest(target, "#gbNcClear");
      if (clear) {
        event.stopPropagation();
        if (typeof model.onClear === "function") model.onClear();
        return;
      }
      var action = closest(target, "[data-nc-action]");
      if (action) {
        event.stopPropagation();
        if (typeof model.onAction === "function") {
          model.onAction(action.getAttribute("data-nc-id"), action.getAttribute("data-nc-action"));
        }
        return;
      }
      var open = closest(target, ".gb-nc-open");
      if (!open) return;
      event.stopPropagation();
      var params = {};
      try {
        params = JSON.parse(open.getAttribute("data-params") || "{}");
      } catch (e) {
        if (window.gbLogError) window.gbLogError(e, "notification center:params");
      }
      if (typeof model.onOpen === "function") {
        model.onOpen(open.getAttribute("data-nc-id"), open.getAttribute("data-app"), params);
      }
    });
  }

  function focusFirst(center) {
    if (!center || !center.querySelector) return;
    var button = center.querySelector(".gb-nc-open") || center.querySelector("[data-nc-action]") ||
      center.querySelector("#gbNcClear");
    if (button && typeof button.focus === "function") button.focus();
  }

  window.GBNotificationCenter = {
    render: render,
    bind: bind,
    focusFirst: focusFirst,
    escape: esc
  };
})(window);
