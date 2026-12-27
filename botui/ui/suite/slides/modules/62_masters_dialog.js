"use strict";
(function (window) {
  var M = (window.GBSlidesMasters = window.GBSlidesMasters || {});
  var seq = 0;
  var t = M.tr;

  M.el = function (tag, cls, key, fallback) {
    var node = document.createElement(tag);
    if (cls) node.className = cls;
    if (key) {
      node.setAttribute("data-i18n", key);
      node.textContent = t(key, fallback);
    }
    return node;
  };
  M.labelled = function (node, attr, key, fallback) {
    node.setAttribute(attr, key);
    var value = t(key, fallback);
    if (attr === "data-i18n") node.textContent = value;
    else if (attr === "data-i18n-placeholder") node.setAttribute("placeholder", value);
    else if (attr === "data-i18n-title") node.setAttribute("title", value);
    else if (attr === "data-i18n-aria-label") node.setAttribute("aria-label", value);
    return node;
  };
  M.button = function (key, fallback, onClick, variant) {
    var node = M.el("button", "sm-btn" + (variant ? " sm-btn-" + variant : ""), key, fallback);
    node.type = "button";
    if (typeof onClick === "function") node.addEventListener("click", onClick);
    return node;
  };
  M.textField = function (key, fallback, value, placeholderKey, placeholderFallback) {
    var wrap = document.createElement("label");
    wrap.className = "sm-field";
    M.labelled(wrap, "data-i18n", key, fallback);
    var input = document.createElement("input");
    input.type = "text";
    input.value = value === undefined || value === null ? "" : String(value);
    if (placeholderKey) M.labelled(input, "data-i18n-placeholder", placeholderKey, placeholderFallback);
    wrap.appendChild(input);
    wrap.controlNode = input;
    return wrap;
  };
  M.selectField = function (key, fallback, options, selected) {
    var wrap = document.createElement("label");
    wrap.className = "sm-field";
    M.labelled(wrap, "data-i18n", key, fallback);
    var select = document.createElement("select");
    options.forEach(function (opt) {
      var o = document.createElement("option");
      o.value = opt.value;
      o.textContent = opt.label;
      if (opt.value === selected) o.selected = true;
      select.appendChild(o);
    });
    wrap.appendChild(select);
    wrap.controlNode = select;
    return wrap;
  };
  M.localNote = function () {
    if (M.themeSourceReady && M.themeSourceReady()) {
      return M.el("p", "sm-local-note", "slides-masters-source-theme-note",
        "Theme colors save to the original presentation. Other master controls remain local drafts.");
    }
    return M.el("p", "sm-local-note", "slides-masters-local-only", "Local only — not saved to the server");
  };
  M.section = function (titleKey, titleFallback) {
    var box = document.createElement("section");
    box.className = "sm-section";
    box.appendChild(M.el("h3", "sm-section-title", titleKey, titleFallback));
    return box;
  };
  M.status = function (api, key, fallback, params) {
    api.setStatus(t(key, fallback, params));
  };
  M.hasEditableFields = function (root) {
    if (!root || typeof root.querySelectorAll !== "function") return false;
    var sections = root.querySelectorAll(".sm-section");
    var fields = root.querySelectorAll("input,select,textarea");
    var masterFields = root.querySelectorAll(".sm-theme-select,.sm-token-input");
    return sections.length > 0 && fields.length > 0 && masterFields.length > 0;
  };
  M.unavailablePanel = function (api) {
    var box = document.createElement("div");
    box.className = "sm-empty";
    box.appendChild(M.el("h3", "sm-empty-title", "slides-masters-empty-title",
      "The master editor could not be loaded"));
    box.appendChild(M.el("p", "sm-empty-hint", "slides-masters-empty-body",
      "No theme or layout fields were rendered. Nothing was changed."));
    var retry = M.button("slides-masters-empty-retry", "Reload editor", function () {
      api.rebuild();
    }, "primary");
    retry.className += " sm-empty-retry";
    box.appendChild(retry);
    return box;
  };

  function focusables(root) {
    return Array.prototype.slice.call(root.querySelectorAll(
      "button:not([disabled]),input:not([disabled]),select:not([disabled]),textarea:not([disabled]),[tabindex]:not([tabindex=\"-1\"])"
    ));
  }

  M.openDialog = function (options) {
    options = options || {};
    var previous = document.activeElement;
    var overlay = document.createElement("div");
    overlay.className = "sm-overlay";
    var dialog = document.createElement("div");
    dialog.className = "sm-dialog";
    dialog.setAttribute("role", "dialog");
    dialog.setAttribute("aria-modal", "true");
    var titleId = "sm-title-" + (++seq);
    dialog.setAttribute("aria-labelledby", titleId);

    var head = document.createElement("div");
    head.className = "sm-dialog-head";
    var title = M.el("h2", "sm-dialog-title", "slides-masters-title", "Slide masters & brand kit");
    title.id = titleId;
    head.appendChild(title);
    var close = document.createElement("button");
    close.type = "button";
    close.className = "sm-dialog-close";
    close.textContent = "\u00d7";
    M.labelled(close, "data-i18n-aria-label", "slides-masters-close", "Close");
    head.appendChild(close);
    dialog.appendChild(head);

    var body = document.createElement("div");
    body.className = "sm-dialog-body";
    dialog.appendChild(body);
    var status = document.createElement("div");
    status.className = "sm-dialog-status";
    status.setAttribute("role", "status");
    status.setAttribute("aria-live", "polite");
    status.setAttribute("data-state", "pending");
    status.textContent = "";
    dialog.appendChild(status);

    var closed = false;
    var entry = null;
    var api = {
      root: dialog,
      body: body,
      setStatus: function (text) { status.textContent = text; return api; },
      rebuild: function () {
        while (body.firstChild) body.removeChild(body.firstChild);
        var wasReady = status.getAttribute("data-state") === "ready";
        status.setAttribute("data-state", "pending");
        if (!wasReady) status.textContent = "";
        var built = false;
        try {
          if (typeof options.onBuild === "function") options.onBuild(api);
          built = M.hasEditableFields(body);
        } catch (error) {
          /* #3871 — a construction failure must never leave “Ready” behind. */
          api.lastBuildError = error;
          built = false;
        }
        if (!built) {
          while (body.firstChild) body.removeChild(body.firstChild);
          body.appendChild(M.unavailablePanel(api));
          status.setAttribute("data-state", "unavailable");
          status.textContent = t("slides-masters-status-unavailable",
            "Editor unavailable — nothing was changed. Reload to try again.");
        } else {
          status.setAttribute("data-state", "ready");
          if (!wasReady) status.textContent = t("slides-masters-status-ready", "Ready");
        }
        var first = focusables(built ? body : dialog)[0];
        if (first) first.focus();
        return api;
      },
      addFooter: function () {},
      close: function () {
        if (closed) return;
        if (entry) {
          entry.close("dismiss");
          return;
        }
        closed = true;
        document.removeEventListener("keydown", onKey, true);
        if (overlay.parentNode) overlay.parentNode.removeChild(overlay);
        if (previous && typeof previous.focus === "function") previous.focus();
      }
    };
    close.addEventListener("click", function () { api.close(); });

    function onKey(event) {
      if (closed) return;
      if (event.key === "Escape") {
        /* #3884 — the dialog layer owns Escape so only the topmost dialog
           closes and the shell never exits fullscreen behind it. */
        if (entry) return;
        event.preventDefault(); event.stopPropagation(); api.close();
      } else if (event.key === "Tab") {
        var items = focusables(dialog);
        if (!items.length) { event.preventDefault(); return; }
        var first = items[0], last = items[items.length - 1];
        if (event.shiftKey && document.activeElement === first) {
          event.preventDefault(); last.focus();
        } else if (!event.shiftKey && document.activeElement === last) {
          event.preventDefault(); first.focus();
        }
      }
    }
    overlay.appendChild(dialog);
    var layer = window.GBSlidesDialogLayer;
    if (layer && typeof layer.open === "function") {
      entry = layer.open({
        overlay: overlay,
        dialog: dialog,
        onClose: function () {
          closed = true;
          document.removeEventListener("keydown", onKey, true);
        }
      });
    } else {
      document.body.appendChild(overlay);
    }
    document.addEventListener("keydown", onKey, true);
    api.rebuild();
    return api;
  };
})(typeof window !== "undefined" ? window : globalThis);
