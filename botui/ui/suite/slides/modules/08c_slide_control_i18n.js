"use strict";
// #4776 — keep Slides controls localized when their markup is produced by
// shared helpers or server-rendered thumbnail fragments. Static toolbar
// controls carry data-i18n-* keys; thumbnail duplicate/delete buttons are
// rewritten here from their hx-post action so pt-BR never leaks English
// tooltips or accessible names.
(function (window, document) {
  if (!window || !document) return;

  function tr(key, fallback, params) {
    var text = typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
    if (text === undefined || text === null) text = fallback === undefined || fallback === null ? key : fallback;
    return String(text);
  }

  function setRuleLabel(node, rule) {
    if (!node || !node.setAttribute) return;
    var value = tr(rule.key, rule.fallback);
    (rule.attrs || []).forEach(function (attr) {
      if (attr === "title") node.setAttribute("data-i18n-title", rule.key);
      else if (attr === "aria-label") node.setAttribute("data-i18n-aria-label", rule.key);
      node.setAttribute(attr, value);
    });
  }

  var CONTROL_RULES = [
    { id: "presenterBtn", key: "slides-present-view", fallback: "Presenter View", attrs: ["title", "aria-label"] },
    { id: "newSlideBtn", key: "slides-insert-new-slide", fallback: "New slide", attrs: ["title", "aria-label"] },
    { id: "slDeleteBtn", key: "slides-delete-element", fallback: "Delete element", attrs: ["title", "aria-label"] },
    { id: "slZoomPct", key: "slides-zoom-level", fallback: "Zoom level", attrs: ["aria-label"] },
    { id: "slZoomPct", key: "slides-zoom-reset", fallback: "100%", attrs: ["title"] }
  ];

  function actionFor(button) {
    if (!button || !button.getAttribute) return null;
    var post = String(button.getAttribute("hx-post") || "");
    if (/\/api\/slides\/slide\/duplicate(?:\?|$)/.test(post)) {
      return { key: "slides-duplicate-slide", fallback: "Duplicate slide" };
    }
    if (/\/api\/slides\/slide\/delete(?:\?|$)/.test(post)) {
      return { key: "slides-delete-slide", fallback: "Delete slide" };
    }
    var raw = String(button.getAttribute("title") || button.getAttribute("aria-label") || "").trim();
    if (raw === "Duplicate slide") return { key: "slides-duplicate-slide", fallback: "Duplicate slide" };
    if (raw === "Delete slide") return { key: "slides-delete-slide", fallback: "Delete slide" };
    return null;
  }

  function localizeButton(button) {
    var action = actionFor(button);
    if (!action) return false;
    setRuleLabel(button, {
      key: action.key,
      fallback: action.fallback,
      attrs: ["title", "aria-label"]
    });
    return true;
  }

  function collectButtons(node, out) {
    if (!node) return out;
    if (String(node.tagName || "").toUpperCase() === "BUTTON" && node.getAttribute) out.push(node);
    var children = node.children || [];
    for (var i = 0; i < children.length; i += 1) collectButtons(children[i], out);
    return out;
  }

  function lookup(root, id) {
    if (root && typeof root.getElementById === "function") {
      var direct = root.getElementById(id);
      if (direct) return direct;
    }
    if (root && typeof root.querySelector === "function") {
      try { return root.querySelector("#" + id); } catch (error) { return null; }
    }
    return null;
  }

  function localize(root) {
    var isDocument = !root || typeof root.getElementById === "function";
    var docScope = isDocument ? (root || document) : document;
    CONTROL_RULES.forEach(function (rule) {
      setRuleLabel(lookup(docScope, rule.id), rule);
    });
    var base = isDocument
      ? (docScope.body || docScope.documentElement)
      : root;
    var buttons = collectButtons(base, []);
    var changed = 0;
    buttons.forEach(function (button) {
      if (localizeButton(button)) changed += 1;
    });
    return changed;
  }

  function bind() {
    localize(document);
    if (document.addEventListener) {
      document.addEventListener("htmx:afterSwap", function (event) {
        var target = event && event.detail && event.detail.target;
        localize(target || document);
      });
      document.addEventListener("htmx:afterSettle", function (event) {
        var target = event && event.detail && event.detail.target;
        localize(target || document);
      });
    }
    if (window.addEventListener) {
      window.addEventListener("i18n:localeChanged", function () { localize(document); });
      window.addEventListener("localeChanged", function () { localize(document); });
    }
    if (typeof window.MutationObserver === "function" && document.body) {
      try {
        var observer = new window.MutationObserver(function (mutations) {
          (mutations || []).forEach(function (mutation) {
            (mutation.addedNodes || []).forEach(function (node) {
              if (node && node.nodeType === 1) localize(node);
            });
          });
        });
        observer.observe(document.body, { childList: true, subtree: true });
      } catch (error) { /* observer unavailable in lightweight harnesses */ }
    }
  }

  window.GBSlidesControlI18n = {
    localize: localize,
    localizeButton: localizeButton,
    actionFor: actionFor,
    keys: CONTROL_RULES.map(function (rule) { return rule.key; })
  };

  if (document.readyState === "loading" && document.addEventListener) {
    document.addEventListener("DOMContentLoaded", bind);
  } else {
    bind();
  }
})(typeof window !== "undefined" ? window : null,
  typeof document !== "undefined" ? document : null);
