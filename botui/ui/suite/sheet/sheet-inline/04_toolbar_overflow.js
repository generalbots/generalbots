"use strict";
/*
 * #3659 — Sheet adapter for the shared toolbar overflow module.
 *
 * Sheet keeps its richer typography editor (#3823): the phone format row is
 * display:none, so Font family / Font size open a visible editor inside More
 * behind the `typePanel` flag instead of focusing a 0x0 original control.
 */
(function (window, document) {
  function t(key, fallback) {
    if (typeof window.gbT === "function") return window.gbT(key, fallback || "");
    return fallback || "";
  }

  function textOf(value) {
    return String(value == null ? "" : value).replace(/\s+/g, " ").trim();
  }

  function hasClass(el, name) {
    return !!(el && el.classList && el.classList.contains && el.classList.contains(name));
  }

  function labelFor(el) {
    if (window.GBToolbarCommands && typeof window.GBToolbarCommands.labelFor === "function") {
      return window.GBToolbarCommands.labelFor(el);
    }
    return textOf(el.getAttribute("aria-label")) || textOf(el.getAttribute("title")) || textOf(el.textContent);
  }

  function emitChange(el) {
    var event;
    if (typeof window.Event === "function") {
      event = new window.Event("change", { bubbles: true });
    } else {
      event = {
        type: "change",
        bubbles: true,
        target: el,
        preventDefault: function () {},
        stopPropagation: function () {}
      };
    }
    el.dispatchEvent(event);
  }

  function closeTypePanel(menu, focusButton) {
    if (!menu) return;
    var panel = menu.querySelector(".sheet-type-panel");
    if (panel && panel.parentNode) panel.parentNode.removeChild(panel);
    menu.__tbPanelOpen = false;
    if (focusButton && menu.__tbBtn) {
      try {
        menu.__tbBtn.focus();
      } catch (error) {
        if (typeof window.gbLogError === "function") window.gbLogError(error, "sheet.closeTypePanel");
      }
    }
  }

  function openTypePanel(menu, source) {
    closeTypePanel(menu);
    var tag = String((source.tagName || "")).toLowerCase();
    var label = labelFor(source);
    var panel = document.createElement("div");
    panel.className = "sheet-type-panel";
    panel.setAttribute("role", "group");
    panel.setAttribute("aria-label", label);

    var heading = document.createElement("div");
    heading.className = "sheet-type-label";
    heading.textContent = label;
    panel.appendChild(heading);

    var editor;
    var status = document.createElement("div");
    status.className = "sheet-type-status";
    status.setAttribute("role", "status");
    status.setAttribute("aria-live", "polite");

    if (tag === "select") {
      editor = document.createElement("select");
      editor.className = "sheet-type-editor";
      editor.setAttribute("aria-label", label);
      var options = source.options || source.querySelectorAll("option");
      Array.prototype.forEach.call(options, function (option) {
        var clone = document.createElement("option");
        clone.setAttribute("value", option.value || "");
        clone.textContent = option.textContent;
        if ((option.value || "") === (source.value || "")) clone.setAttribute("selected", "selected");
        editor.appendChild(clone);
      });
      editor.value = source.value || "";
      editor.addEventListener("change", function () {
        source.value = editor.value;
        emitChange(source);
        status.textContent = t("sheet-format-applied", "Applied");
        status.setAttribute("data-state", "ok");
      });
      panel.appendChild(editor);
    } else {
      editor = document.createElement("input");
      editor.className = "sheet-type-editor";
      editor.type = "text";
      editor.setAttribute("inputmode", "decimal");
      editor.setAttribute("aria-label", label);
      editor.value = source.value || "";
      panel.appendChild(editor);

      var apply = document.createElement("button");
      apply.type = "button";
      apply.className = "sheet-type-apply";
      apply.textContent = t("action-apply", "Apply");
      apply.addEventListener("click", function () {
        var text = String(editor.value == null ? "" : editor.value).trim().toLowerCase();
        var match = text.match(/(\d+(?:\.\d+)?)/);
        var size = match ? Math.round(parseFloat(match[1]) * 100) / 100 : null;
        if (size == null || !isFinite(size) || size < 1 || size > 200) {
          editor.setAttribute("aria-invalid", "true");
          status.textContent = t("sheet-font-size-error", "Enter a size from 1 to 200.");
          status.setAttribute("data-state", "error");
          return;
        }
        editor.removeAttribute("aria-invalid");
        editor.value = String(size);
        source.value = String(size);
        emitChange(source);
        status.textContent = t("sheet-format-applied", "Applied");
        status.setAttribute("data-state", "ok");
      });
      panel.appendChild(apply);
    }

    var cancel = document.createElement("button");
    cancel.type = "button";
    cancel.className = "sheet-type-cancel";
    cancel.textContent = t("action-cancel", "Cancel");
    cancel.addEventListener("click", function () {
      closeTypePanel(menu, true);
    });
    panel.appendChild(cancel);
    panel.appendChild(status);

    panel.addEventListener("click", function (ev) {
      ev.stopPropagation();
    });
    panel.addEventListener("keydown", function (ev) {
      if (ev.key === "Escape") {
        ev.preventDefault();
        ev.stopPropagation();
        closeTypePanel(menu, true);
      }
    });

    menu.insertBefore(panel, menu.firstChild);
    menu.__tbPanelOpen = true;
    try {
      editor.focus();
      if (tag === "select" && typeof editor.showPicker === "function") editor.showPicker();
      else if (tag !== "select" && typeof editor.select === "function") editor.select();
    } catch (error) {
      if (typeof window.gbLogError === "function") window.gbLogError(error, "sheet.openTypePanel");
    }
  }

  function extraRoots(container) {
    if (!hasClass(container, "sheet-toolbar-row-main")) return [];
    if (!(window.matchMedia && window.matchMedia("(max-width: 760px)").matches)) return [];
    var formatRow = document.querySelector("#sheet-app .sheet-toolbar-row-format");
    return formatRow ? [formatRow] : [];
  }

  function options() {
    return {
      app: "sheet",
      roots: ".sheet-toolbar-row, .sheet-toolbar-row .toolbar-center",
      commandSelector: "button, select, input, label.sheet-color, [role='button']",
      moreKey: "sheet-overflow-more",
      moreFallback: "More commands",
      emptyKey: "sheet-overflow-empty",
      emptyFallback: "No hidden commands",
      ensurePosition: true,
      typePanel: true,
      typeControl: function (el) {
        return !!el && (el.id === "fontFamilySelect" || el.id === "fontSizeInput");
      },
      openTypePanel: openTypePanel,
      closeTypePanel: closeTypePanel,
      extraRoots: extraRoots
    };
  }

  function init() {
    if (!window.GBToolbarOverflow) return false;
    window.GBToolbarOverflow.init(options());
    return true;
  }

  window.sheetInitToolbarOverflow = init;
  window.sheetDestroyToolbarOverflow = function () {
    if (!window.GBToolbarOverflow) return;
    window.GBToolbarOverflow.destroyAll();
  };
  window.__sheetToolbarOverflowInit = init;

  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", init);
  else init();
  window.setTimeout(init, 300);
})(window, document);
