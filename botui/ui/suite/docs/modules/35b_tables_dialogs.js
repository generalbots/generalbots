"use strict";
(function (window) {
  var NS = (window.DocsTables = window.DocsTables || {});
  var UI = (window.DocsTablesUI = window.DocsTablesUI || {});

  UI.openDialog = function (config) {
    var host = document.getElementById("docs-modal-container") || document.body;
    var restore = document.activeElement;
    var backdrop = UI.el("div", "gb-dtbl-backdrop");
    var dialog = UI.el("div", "gb-dtbl-dialog");
    dialog.setAttribute("role", "dialog");
    dialog.setAttribute("aria-modal", "true");
    var titleId = NS.uid();
    dialog.setAttribute("aria-labelledby", titleId);
    var heading = UI.el("h3");
    heading.id = titleId;
    heading.setAttribute("data-i18n", config.titleKey);
    heading.textContent = NS.tr(config.titleKey, config.titleFallback);
    dialog.appendChild(heading);
    var body = UI.el("div", "gb-dtbl-body");
    if (typeof config.render === "function") config.render(body);
    dialog.appendChild(body);
    var actions = UI.el("div", "gb-dtbl-actions");
    var cancel = UI.el("button", "gb-dtbl-btn");
    cancel.setAttribute("type", "button");
    cancel.setAttribute("data-i18n", "docs-tables-cancel");
    cancel.textContent = NS.tr("docs-tables-cancel", "Cancel");
    actions.appendChild(cancel);
    var apply = null;
    if (config.applyKey !== null) {
      apply = UI.el("button", "gb-dtbl-primary");
      apply.setAttribute("type", "button");
      apply.setAttribute("data-i18n", config.applyKey || "docs-tables-apply");
      apply.textContent = NS.tr(config.applyKey || "docs-tables-apply", config.applyFallback || "Apply");
      actions.appendChild(apply);
    }
    dialog.appendChild(actions);
    backdrop.appendChild(dialog);

    function close() {
      document.removeEventListener("keydown", onKey, true);
      if (backdrop.parentNode) backdrop.parentNode.removeChild(backdrop);
      if (typeof UI.restoreSelection === "function") UI.restoreSelection();
      if (typeof config.onClose === "function") config.onClose();
      if (restore && restore.focus) restore.focus();
      if (typeof UI.refresh === "function") UI.refresh();
    }
    function focusables() {
      return Array.prototype.filter.call(
        dialog.querySelectorAll("button,input,textarea,select,[tabindex]:not([tabindex='-1'])"),
        function (node) {
          return !node.disabled && !node.hidden && node.getAttribute("aria-disabled") !== "true";
        }
      );
    }
    function onKey(event) {
      if (event.key === "Escape") {
        event.preventDefault();
        if (event.stopPropagation) event.stopPropagation();
        close();
        return;
      }
      if (event.key !== "Tab") return;
      var list = focusables();
      if (!list.length) return;
      var index = list.indexOf(document.activeElement);
      var next;
      if (event.shiftKey) next = index <= 0 ? list.length - 1 : index - 1;
      else next = index < 0 || index >= list.length - 1 ? 0 : index + 1;
      event.preventDefault();
      if (event.stopPropagation) event.stopPropagation();
      if (list[next] && list[next].focus) list[next].focus();
    }
    cancel.addEventListener("click", close);
    if (apply) apply.addEventListener("click", function () {
      if (typeof config.onApply === "function") config.onApply(body, close);
    });
    dialog.addEventListener("keydown", function (event) {
      if (event.key !== "Enter" || event.shiftKey || !apply) return;
      var target = event.target;
      var tag = String(target && target.tagName || "").toLowerCase();
      if (tag !== "input" && tag !== "select") return;
      event.preventDefault();
      if (event.stopPropagation) event.stopPropagation();
      if (typeof apply.click === "function") apply.click();
      else if (typeof config.onApply === "function") config.onApply(body, close);
    });
    backdrop.addEventListener("click", function (event) { if (event.target === backdrop) close(); });
    document.addEventListener("keydown", onKey, true);
    host.appendChild(backdrop);
    if (typeof UI.refresh === "function") UI.refresh();
    var first = focusables()[0];
    if (first) first.focus();
    if (typeof config.onReady === "function") config.onReady(close, dialog);
    return close;
  };

  UI.field = function (kind, key, fallback, id) {
    var wrap = UI.el("label");
    var caption = UI.el("span");
    caption.setAttribute("data-i18n", key);
    caption.textContent = NS.tr(key, fallback);
    wrap.appendChild(caption);
    var input = UI.el(kind === "textarea" ? "textarea" : "input");
    input.id = id;
    if (kind !== "textarea") input.setAttribute("type", kind === "number" ? "number" : "text");
    input.setAttribute("data-i18n-placeholder", key);
    input.setAttribute("placeholder", NS.tr(key, fallback));
    wrap.appendChild(input);
    return { wrap: wrap, input: input };
  };

  UI.openWidthDialog = function () {
    UI.openDialog({
      titleKey: "docs-tables-col-width", titleFallback: "Set column width",
      render: function (body) {
        var field = UI.field("number", "docs-tables-width-label", "Width in pixels", "gb-dtbl-width");
        field.input.min = "20";
        field.input.max = "1200";
        body.appendChild(field.wrap);
      },
      onApply: function (body, close) {
        var value = parseInt(body.querySelector("#gb-dtbl-width").value, 10);
        close();
        if (NS.ops && NS.ops.setColumnWidth) NS.ops.setColumnWidth(value > 0 ? value : 120);
      },
    });
  };

  UI.openTextToTable = function () {
    UI.openDialog({
      titleKey: "docs-tables-text-to-table", titleFallback: "Convert text to table",
      render: function (body) {
        var hint = UI.el("p");
        hint.setAttribute("data-i18n", "docs-tables-text-hint");
        hint.textContent = NS.tr("docs-tables-text-hint", "One row per line; separate columns with tabs or commas");
        body.appendChild(hint);
        var text = UI.field("textarea", "docs-tables-text-label", "Table text", "gb-dtbl-text");
        body.appendChild(text.wrap);
        var sep = UI.field("text", "docs-tables-separator", "Column separator", "gb-dtbl-sep");
        sep.input.value = ",";
        body.appendChild(sep.wrap);
      },
      onApply: function (body, close) {
        var text = body.querySelector("#gb-dtbl-text").value;
        var sep = body.querySelector("#gb-dtbl-sep").value;
        close();
        if (NS.ops && NS.ops.textToTable) NS.ops.textToTable(text, sep);
      },
    });
  };

  UI.openStylePicker = function () {
    var styles = [
      ["plain", "docs-tables-style-plain", "Plain"],
      ["grid", "docs-tables-style-grid", "Grid"],
      ["banded", "docs-tables-style-banded", "Banded rows"],
      ["accent", "docs-tables-style-accent", "Accent"],
      ["minimal", "docs-tables-style-minimal", "Minimal"],
    ];
    var table = NS.activeTable ? NS.activeTable() : null;
    var current = table && NS.resolveDesign ? NS.resolveDesign(table).style : "";
    var snapshot = table ? {
      table: table,
      className: table.getAttribute("class") || "",
      style: table.getAttribute("data-docs-tbl-style"),
      borders: table.getAttribute("data-docs-tbl-borders"),
      banded: table.getAttribute("data-docs-tbl-banded"),
    } : null;
    var committed = false;
    function restore() {
      if (!snapshot || committed) return;
      var target = snapshot.table;
      if (!target || !target.setAttribute) return;
      if (snapshot.className) target.setAttribute("class", snapshot.className);
      else target.removeAttribute("class");
      if (snapshot.style === null) target.removeAttribute("data-docs-tbl-style");
      else target.setAttribute("data-docs-tbl-style", snapshot.style);
      if (snapshot.borders === null) target.removeAttribute("data-docs-tbl-borders");
      else target.setAttribute("data-docs-tbl-borders", snapshot.borders);
      if (snapshot.banded === null) target.removeAttribute("data-docs-tbl-banded");
      else target.setAttribute("data-docs-tbl-banded", snapshot.banded);
    }
    function preview(name) {
      if (!snapshot || committed || !NS.setDesignState) return;
      var target = snapshot.table;
      if (!target || !target.getAttribute) return;
      restore();
      if (name === current) return;
      NS.setDesignState(target, { style: name });
    }
    function thumbnail() {
      var thumb = UI.el("span", "gb-dtbl-style-thumb");
      thumb.setAttribute("aria-hidden", "true");
      for (var r = 0; r < 3; r++) {
        var row = UI.el("span", "gb-dtbl-style-thumb-row" + (r === 0 ? " is-head" : ""));
        for (var c = 0; c < 3; c++) row.appendChild(UI.el("span", "gb-dtbl-style-thumb-cell"));
        thumb.appendChild(row);
      }
      return thumb;
    }
    var closeDialog = UI.openDialog({
      titleKey: "docs-tables-styles", titleFallback: "Table styles", applyKey: null,
      onClose: restore,
      render: function (body) {
        var grid = UI.el("div", "gb-dtbl-style-list");
        styles.forEach(function (spec) {
          var key = spec[0];
          var isCurrent = key === current;
          var styleButton = UI.el("button", "gb-dtbl-style-option" + (isCurrent ? " is-current" : ""));
          styleButton.setAttribute("type", "button");
          styleButton.setAttribute("data-docs-table-style", key);
          styleButton.setAttribute("data-i18n", spec[1]);
          styleButton.setAttribute("aria-pressed", isCurrent ? "true" : "false");
          if (isCurrent) styleButton.setAttribute("aria-current", "true");
          var thumb = thumbnail();
          thumb.setAttribute("data-style", key);
          styleButton.appendChild(thumb);
          var caption = UI.el("span", "gb-dtbl-style-name");
          caption.setAttribute("data-i18n", spec[1]);
          caption.textContent = NS.tr(spec[1], spec[2]);
          styleButton.appendChild(caption);
          if (isCurrent) {
            var marker = UI.el("span", "gb-dtbl-style-current");
            marker.setAttribute("aria-hidden", "true");
            marker.textContent = "\u2713";
            styleButton.appendChild(marker);
          }
          styleButton.addEventListener("mouseenter", function () { preview(key); });
          styleButton.addEventListener("mouseleave", function () { if (!committed) restore(); });
          styleButton.addEventListener("focus", function () { preview(key); });
          styleButton.addEventListener("blur", function () { if (!committed) restore(); });
          styleButton.addEventListener("click", function () {
            restore();
            committed = true;
            closeDialog();
            if (NS.ops && NS.ops.applyStyle) NS.ops.applyStyle(key);
          });
          grid.appendChild(styleButton);
        });
        body.appendChild(grid);
      },
      onReady: function (close, dialog) {
        var selected = dialog.querySelector('.gb-dtbl-style-option[aria-pressed="true"]') ||
          dialog.querySelector(".gb-dtbl-style-option");
        if (selected && selected.focus) selected.focus();
      },
    });
    return closeDialog;
  };


  UI.openAutofitDialog = function () {
    var table = NS.activeTable && NS.activeTable();
    var current = "";
    if (table && table.getAttribute) {
      current = table.getAttribute("data-docs-tbl-fit") || "";
      if (!current) {
        var tableClasses = String(table.getAttribute("class") || "").split(/\s+/);
        ["contents", "page", "fixed", "distribute"].forEach(function (name) {
          if (!current && tableClasses.indexOf("docs-tbl-fit-" + name) >= 0) current = name;
        });
      }
    }
    var options = [
      ["contents", "docs-tables-fit-contents", "Fit to contents"],
      ["page", "docs-tables-fit-page", "Fit to page"],
      ["fixed", "docs-tables-fit-fixed", "Fixed width"],
      ["distribute", "docs-tables-fit-distribute", "Distribute columns"],
    ];
    var closeDialog = UI.openDialog({
      titleKey: "docs-tables-fit-title",
      titleFallback: "Table width and column fit",
      applyKey: null,
      render: function (body) {
        var list = UI.el("div", "gb-dtbl-style-list");
        var widthField = UI.field("number", "docs-tables-width-label", "Width in pixels", "gb-dtbl-fit-width");
        widthField.input.min = "20";
        widthField.input.max = "4000";
        options.forEach(function (spec) {
          var button = UI.el("button", "gb-dtbl-style-option");
          button.setAttribute("type", "button");
          button.setAttribute("data-docs-tbl-fit", spec[0]);
          button.setAttribute("data-i18n", spec[1]);
          button.setAttribute("aria-pressed", current === spec[0] ? "true" : "false");
          if (current === spec[0]) button.setAttribute("aria-current", "true");
          button.textContent = NS.tr(spec[1], spec[2]);
          button.addEventListener("click", function () {
            var px = parseInt(widthField.input.value, 10);
            closeDialog();
            if (NS.ops && NS.ops.autofit) {
              if (spec[0] === "fixed" && px > 0) NS.ops.autofit("fixed", px);
              else NS.ops.autofit(spec[0]);
            }
          });
          list.appendChild(button);
        });
        body.appendChild(list);
        body.appendChild(widthField.wrap);
      },
      onReady: function (close, dialog) {
        var selected = dialog.querySelector('.gb-dtbl-style-option[aria-pressed="true"]') ||
          dialog.querySelector(".gb-dtbl-style-option");
        if (selected && selected.focus) selected.focus();
      },
    });
    return closeDialog;
  };
})(window);
