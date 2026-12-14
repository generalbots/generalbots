"use strict";

/*
 * #3798 — Sheet Find panel. The form the toolbar fetches is converted into a
 * read-only search panel: Enter and the arrow controls only select a match.
 * Replacement is bound to two separate buttons ("Replace" and "Replace all").
 */
(function () {
  var C = window.GBSheetFindCore;
  if (!C) return;
  var state = C.state;
  var FORM_ID = "find-replace-form";
  var QUERY_ID = "sheet-find-query";
  var REPLACE_ID = "sheet-find-replacement";
  var statusNode = null;
  var globalBound = false;

  function renderStatus(text) {
    if (statusNode) {
      statusNode.textContent = text;
      if (statusNode.setAttribute) statusNode.setAttribute("aria-label", text);
    }
  }

  function button(id, key, fallback, primary) {
    var node = document.createElement("button");
    node.type = "button";
    node.id = id;
    if (primary) node.className = "sheet-find__primary";
    node.textContent = C.t(key, fallback);
    return node;
  }

  function field(labelKey, labelFallback, id, type) {
    var wrap = document.createElement("label");
    wrap.className = "sheet-find__field";
    var label = document.createElement("span");
    label.textContent = C.t(labelKey, labelFallback);
    wrap.appendChild(label);
    var input = document.createElement("input");
    input.type = type;
    input.id = id;
    input.setAttribute("autocomplete", "off");
    wrap.appendChild(input);
    return { wrap: wrap, input: input };
  }

  function onKeyDown(event) {
    if (!event) return;
    if (event.isComposing || event.keyCode === 229) return;
    if (event.key === "Enter") {
      if (event.preventDefault) event.preventDefault();
      if (event.stopPropagation) event.stopPropagation();
      C.go(event.shiftKey ? -1 : 1);
      return;
    }
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      if (event.preventDefault) event.preventDefault();
      if (event.stopPropagation) event.stopPropagation();
      C.go(event.key === "ArrowUp" ? -1 : 1);
      return;
    }
    if (event.key === "Escape") {
      if (event.preventDefault) event.preventDefault();
      if (event.stopPropagation) event.stopPropagation();
      close();
    }
  }

  function onSubmit(event) {
    if (!event) return;
    if (event.preventDefault) event.preventDefault();
    if (event.stopPropagation) event.stopPropagation();
    C.go(1);
  }

  function close() {
    var form = state.form;
    var modal = form && form.closest ? form.closest(".ss-modal") : null;
    if (modal && modal.parentNode) modal.parentNode.removeChild(modal);
    else if (form) form.hidden = true;
    C.reset();
    statusNode = null;
    var grid = C.gridOf(C.activeInstance());
    if (grid && grid.selectedRow !== undefined && typeof grid.selectCell === "function") {
      grid.selectCell(grid.selectedRow, grid.selectedCol);
    }
    return true;
  }

  function enhance(form) {
    if (!form || form.__gbSheetFindReady) return state.form;
    form.__gbSheetFindReady = true;
    // Never let the legacy form submit to the mutation endpoint.
    ["hx-post", "hx-vals", "hx-target", "hx-swap", "hx-trigger", "action"].forEach(function (name) {
      if (form.removeAttribute) form.removeAttribute(name);
    });
    if (form.setAttribute) form.setAttribute("novalidate", "novalidate");
    form.textContent = "";

    var head = document.createElement("div");
    head.className = "sheet-find__head";
    var title = document.createElement("strong");
    title.textContent = C.t("sheet-find-replace", "Find & Replace");
    head.appendChild(title);
    var closeBtn = button("sheet-find-close", "docs-find-close", "Close", false);
    head.appendChild(closeBtn);
    form.appendChild(head);

    var findField = field("docs-find", "Find", QUERY_ID, "search");
    form.appendChild(findField.wrap);

    var nav = document.createElement("div");
    nav.className = "sheet-find__row";
    var prev = button("sheet-find-previous", "pagination-previous", "Previous", false);
    var next = button("sheet-find-next", "pagination-next", "Next", false);
    statusNode = document.createElement("span");
    statusNode.className = "sheet-find__status";
    statusNode.id = "sheet-find-status";
    statusNode.setAttribute("role", "status");
    statusNode.setAttribute("aria-live", "polite");
    nav.appendChild(prev);
    nav.appendChild(next);
    nav.appendChild(statusNode);
    form.appendChild(nav);

    var replaceField = field("docs-lang-replace-with", "Replace with", REPLACE_ID, "text");
    form.appendChild(replaceField.wrap);

    var actions = document.createElement("div");
    actions.className = "sheet-find__row";
    var one = button("sheet-find-replace-one", "docs-replace", "Replace", true);
    var all = button("sheet-find-replace-all", "docs-find-replace-all", "Replace all", false);
    actions.appendChild(one);
    actions.appendChild(all);
    form.appendChild(actions);

    state.form = form;
    state.query = findField.input;
    state.replacement = replaceField.input;
    state.onStatus = renderStatus;
    findField.input.addEventListener("input", C.scan);
    findField.input.addEventListener("keydown", onKeyDown);
    replaceField.input.addEventListener("keydown", onKeyDown);
    form.addEventListener("submit", onSubmit);
    form.addEventListener("keydown", onKeyDown);
    prev.addEventListener("click", function () { C.go(-1); });
    next.addEventListener("click", function () { C.go(1); });
    one.addEventListener("click", C.replace);
    all.addEventListener("click", C.replaceAll);
    closeBtn.addEventListener("click", close);
    C.scan();
    if (findField.input.focus) findField.input.focus();
    return form;
  }

  function init() {
    var form = document.getElementById(FORM_ID);
    if (form) enhance(form);
    bindGlobal();
    return state.form;
  }

  function bindGlobal() {
    if (globalBound) return;
    globalBound = true;
    if (!document.addEventListener) return;
    document.addEventListener("submit", function (event) {
      var form = event && event.target;
      if (!form || form.id !== FORM_ID) return;
      if (!form.__gbSheetFindReady) enhance(form);
      onSubmit(event);
    }, true);
    document.addEventListener("keydown", function (event) {
      if ((event.ctrlKey || event.metaKey) && (event.key === "f" || event.key === "F")) {
        var open = document.getElementById(FORM_ID);
        if (!open && event.target && event.target.closest && event.target.closest(".virtual-grid")) {
          var opener = document.getElementById("findReplaceBtn");
          if (opener) {
            if (event.preventDefault) event.preventDefault();
            opener.click();
          }
        }
        return;
      }
      if (event.target && event.target.closest) {
        var host = event.target.closest("#" + FORM_ID);
        if (host) {
          if (!host.__gbSheetFindReady) enhance(host);
          onKeyDown(event);
        }
      }
    }, true);
    if (typeof window.MutationObserver === "function") {
      var observer = new window.MutationObserver(function () {
        var form = document.getElementById(FORM_ID);
        if (form && !form.__gbSheetFindReady) enhance(form);
      });
      observer.observe(document.body, { childList: true, subtree: true });
    } else {
      document.addEventListener("htmx:afterSwap", init);
    }
  }

  window.GBSheetFindReplace = {
    init: init,
    enhance: enhance,
    search: C.scan,
    next: function () { return C.go(1); },
    previous: function () { return C.go(-1); },
    replace: C.replace,
    replaceAll: C.replaceAll,
    close: close,
    matches: function () { return state.matches.slice(); },
    current: function () { return state.currentMatch; },
  };

  if (document.readyState === "complete" || document.readyState === "interactive") {
    init();
  } else if (document.addEventListener) {
    document.addEventListener("DOMContentLoaded", init);
  }
})();
