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

  var CUSTOM_STYLE_KEY = "gb-docs-table-custom-styles";

  UI.customStyles = function () {
    try {
      var raw = window.localStorage ? window.localStorage.getItem(CUSTOM_STYLE_KEY) : null;
      var list = raw ? JSON.parse(raw) : [];
      return Array.isArray(list) ? list.filter(function (item) { return item && item.name; }).slice(0, 12) : [];
    } catch (error) { return []; }
  };
  UI.saveCustomStyles = function (list) {
    try {
      if (window.localStorage) window.localStorage.setItem(CUSTOM_STYLE_KEY, JSON.stringify((list || []).slice(0, 12)));
    } catch (error) { /* storage unavailable */ }
  };
  UI.applyCustomStyleVars = function (table, style) {
    if (!table || !style || !table.setAttribute) return;
    var raw = String(table.getAttribute("style") || "");
    var keep = raw.split(";").map(function (d) { return d.trim(); }).filter(function (d) { return d && !/^--gb-dtbl-custom-/.test(d); });
    if (style.headerBg) keep.push("--gb-dtbl-custom-head-bg:" + style.headerBg);
    if (style.headerColor) keep.push("--gb-dtbl-custom-head-color:" + style.headerColor);
    if (style.bodyBg) keep.push("--gb-dtbl-custom-body-bg:" + style.bodyBg);
    if (style.borderColor) keep.push("--gb-dtbl-custom-border:" + style.borderColor);
    if (style.borderWidth) keep.push("--gb-dtbl-custom-border-width:" + Math.max(1, Math.min(12, parseInt(style.borderWidth, 10) || 1)) + "px");
    if (keep.length) table.setAttribute("style", keep.join(";")); else table.removeAttribute("style");
  };
  UI.openCustomStyleDialog = function () {
    var closeDialog = UI.openDialog({
      titleKey: "docs-tables-custom-style", titleFallback: "Custom table style",
      applyKey: "docs-tables-save-style", applyFallback: "Save style",
      render: function (body) {
        var name = UI.field("text", "docs-tables-style-name", "Style name", "gb-dtbl-custom-name");
        name.input.value = "Custom " + (UI.customStyles().length + 1);
        var headBg = UI.field("color", "docs-tables-header-fill", "Header fill", "gb-dtbl-custom-head-bg");
        headBg.input.value = "#24292f";
        var headInk = UI.field("color", "docs-tables-header-text", "Header text", "gb-dtbl-custom-head-color");
        headInk.input.value = "#ffffff";
        var bodyBg = UI.field("color", "docs-tables-body-fill", "Cell fill", "gb-dtbl-custom-body-bg");
        bodyBg.input.value = "#ffffff";
        var border = UI.field("color", "docs-tables-line-color", "Line color", "gb-dtbl-custom-border");
        border.input.value = "#94a3b8";
        var width = UI.field("number", "docs-tables-line-width", "Line width", "gb-dtbl-custom-border-width");
        width.input.min = "1"; width.input.max = "12"; width.input.value = "1";
        [name, headBg, headInk, bodyBg, border, width].forEach(function (field) { body.appendChild(field.wrap); });
      },
      onApply: function (body, close) {
        var name = String(body.querySelector("#gb-dtbl-custom-name").value || "").trim();
        if (!name) name = "Custom " + (UI.customStyles().length + 1);
        var style = {
          name: name.slice(0, 48),
          headerBg: body.querySelector("#gb-dtbl-custom-head-bg").value,
          headerColor: body.querySelector("#gb-dtbl-custom-head-color").value,
          bodyBg: body.querySelector("#gb-dtbl-custom-body-bg").value,
          borderColor: body.querySelector("#gb-dtbl-custom-border").value,
          borderWidth: body.querySelector("#gb-dtbl-custom-border-width").value
        };
        var list = UI.customStyles().filter(function (item) { return item.name !== style.name; });
        list.unshift(style);
        UI.saveCustomStyles(list);
        close();
        var table = NS.activeTable && NS.activeTable();
        if (table && NS.ops && NS.ops.applyStyle) {
          NS.ops.applyStyle("custom");
          var current = NS.activeTable && NS.activeTable();
          if (current) {
            UI.applyCustomStyleVars(current, style);
            if (typeof NS.commitTable === "function") {
              NS.commitTable(current, function (clone) { UI.applyCustomStyleVars(clone, style); });
            } else if (window.DocsTablesUI && DocsTablesUI.refresh) DocsTablesUI.refresh(current);
          }
        }
      }
    });
    return closeDialog;
  };

  UI.openFillDialog = function () {
    var closeDialog = UI.openDialog({
      titleKey: "docs-tables-cell-fill", titleFallback: "Cell fill",
      render: function (body) {
        var color = UI.field("color", "docs-tables-fill-color", "Fill color", "gb-dtbl-fill-color");
        color.input.value = "#fde68a";
        body.appendChild(color.wrap);
        var clear = UI.el("button", "gb-dtbl-style-option");
        clear.setAttribute("type", "button");
        clear.setAttribute("data-docs-table-fill", "clear");
        clear.textContent = NS.tr("docs-tables-fill-clear", "Clear fill");
        clear.addEventListener("click", function () { closeDialog(); if (NS.ops && NS.ops.setCellFill) NS.ops.setCellFill(""); });
        body.appendChild(clear);
      },
      onApply: function (body, close) {
        var color = body.querySelector("#gb-dtbl-fill-color").value;
        close();
        if (NS.ops && NS.ops.setCellFill) NS.ops.setCellFill(color);
      }
    });
    return closeDialog;
  };

  UI.openBorderDialog = function () {
    var closeDialog = UI.openDialog({
      titleKey: "docs-tables-border-options", titleFallback: "Borders and lines",
      applyKey: "docs-tables-apply", applyFallback: "Apply",
      render: function (body) {
        var color = UI.field("color", "docs-tables-line-color", "Line color", "gb-dtbl-border-color");
        color.input.value = "#64748b";
        var width = UI.field("number", "docs-tables-line-width", "Line width", "gb-dtbl-border-width");
        width.input.min = "1"; width.input.max = "12"; width.input.value = "1";
        var styleWrap = UI.el("label");
        styleWrap.appendChild(UI.el("span"));
        var styleSelect = document.createElement("select");
        styleSelect.id = "gb-dtbl-border-style";
        [["solid", "Solid"], ["dashed", "Dashed"], ["dotted", "Dotted"], ["double", "Double"]].forEach(function (spec) {
          var option = document.createElement("option");
          option.value = spec[0];
          option.textContent = spec[1];
          styleSelect.appendChild(option);
        });
        styleWrap.appendChild(styleSelect);
        body.appendChild(color.wrap);
        body.appendChild(width.wrap);
        body.appendChild(styleWrap);
        var legend = UI.el("div", "gb-dtbl-edge-options");
        [["outer", "Outer edges"], ["inner", "Inner edges"], ["top", "Top"], ["right", "Right"], ["bottom", "Bottom"], ["left", "Left"]].forEach(function (spec) {
          var label = UI.el("label");
          var input = document.createElement("input");
          input.type = "checkbox";
          input.setAttribute("data-docs-table-edge", spec[0]);
          input.checked = spec[0] === "outer" || spec[0] === "inner";
          label.appendChild(input);
          label.appendChild(document.createTextNode(" " + NS.tr("docs-tables-edge-" + spec[0], spec[1])));
          legend.appendChild(label);
        });
        body.appendChild(legend);
        var hint = UI.el("p", "gb-dtbl-hint");
        hint.textContent = NS.tr("docs-tables-mixed-hint", "A multi-cell selection updates every selected cell; mixed borders stay marked until applied.");
        body.appendChild(hint);
      },
      onApply: function (body, close) {
        var edges = Array.prototype.map.call(body.querySelectorAll("[data-docs-table-edge]:checked"), function (node) { return node.getAttribute("data-docs-table-edge"); });
        var options = {
          color: body.querySelector("#gb-dtbl-border-color").value,
          width: body.querySelector("#gb-dtbl-border-width").value,
          style: body.querySelector("#gb-dtbl-border-style").value,
          edges: edges
        };
        close();
        if (NS.ops && NS.ops.setBorders) NS.ops.setBorders(options);
      }
    });
    return closeDialog;
  };

  UI.openRegionsDialog = function () {
    var table = NS.activeTable && NS.activeTable();
    var design = table && NS.resolveDesign ? NS.resolveDesign(table) : {};
    var closeDialog = UI.openDialog({
      titleKey: "docs-tables-regions", titleFallback: "Table regions",
      render: function (body) {
        var legend = UI.el("div", "gb-dtbl-edge-options");
        var regionKeys = {
          totalRow: "total-row",
          firstCol: "first-col",
          lastCol: "last-col",
          bandCols: "band-cols",
          bandRows: "band-rows"
        };
        [
          ["totalRow", "data-docs-tbl-total-row", "Total row"],
          ["firstCol", "data-docs-tbl-first-col", "First column"],
          ["lastCol", "data-docs-tbl-last-col", "Last column"],
          ["bandCols", "data-docs-tbl-col-banded", "Column bands"],
          ["bandRows", "data-docs-tbl-banded", "Row bands"]
        ].forEach(function (spec) {
          var label = UI.el("label");
          var input = document.createElement("input");
          input.type = "checkbox";
          input.setAttribute("data-docs-table-region", spec[0]);
          var active = spec[0] === "bandRows" ? !!design.banded : !!(table && table.getAttribute && table.getAttribute(spec[1]) === "1");
          input.checked = active;
          label.appendChild(input);
          label.appendChild(document.createTextNode(" " + NS.tr("docs-tables-region-" + regionKeys[spec[0]], spec[2])));
          legend.appendChild(label);
        });
        body.appendChild(legend);
      },
      onApply: function (body, close) {
        var options = {};
        Array.prototype.forEach.call(body.querySelectorAll("[data-docs-table-region]"), function (node) {
          options[node.getAttribute("data-docs-table-region")] = node.checked;
        });
        close();
        if (NS.ops && NS.ops.setRegions) NS.ops.setRegions(options);
      }
    });
    return closeDialog;
  };

  UI.openStylePicker = function () {
    var styles = [
      ["plain", "docs-tables-style-plain", "Plain"],
      ["grid", "docs-tables-style-grid", "Grid"],
      ["banded", "docs-tables-style-banded", "Banded rows"],
      ["accent", "docs-tables-style-accent", "Accent"],
      ["minimal", "docs-tables-style-minimal", "Minimal"],
      ["light", "docs-tables-style-light", "Light"],
      ["medium", "docs-tables-style-medium", "Medium"],
      ["dark", "docs-tables-style-dark", "Dark"],
    ];
    var customStyles = UI.customStyles();
    if (customStyles.length) styles.push(["custom", "docs-tables-style-custom", customStyles[0].name || "Custom"]);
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
            if (key === "custom") {
              var chosen = UI.customStyles().filter(function (item) { return item.name === (customStyles[0] && customStyles[0].name); })[0] || customStyles[0];
              var active = NS.activeTable && NS.activeTable();
              if (active && chosen) {
                UI.applyCustomStyleVars(active, chosen);
                if (typeof NS.commitTable === "function") {
                  NS.commitTable(active, function (clone) { UI.applyCustomStyleVars(clone, chosen); });
                }
              }
            }
          });
          grid.appendChild(styleButton);
        });
        body.appendChild(grid);
        var recent = typeof UI.recentStyles === "function" ? UI.recentStyles() : [];
        if (recent.length) {
          var recentWrap = UI.el("div", "gb-dtbl-recent-styles");
          var recentLabel = UI.el("span", "gb-dtbl-section-label");
          recentLabel.textContent = NS.tr("docs-tables-recent-styles", "Recent");
          recentWrap.appendChild(recentLabel);
          recent.forEach(function (name) {
            var spec = null;
            for (var i = 0; i < styles.length; i++) if (styles[i][0] === name) { spec = styles[i]; break; }
            if (!spec) return;
            var chip = UI.el("button", "gb-dtbl-recent-style");
            chip.type = "button";
            chip.setAttribute("data-docs-table-style", spec[0]);
            chip.textContent = NS.tr(spec[1], spec[2]);
            chip.addEventListener("click", function () {
              restore();
              committed = true;
              closeDialog();
              if (NS.ops && NS.ops.applyStyle) NS.ops.applyStyle(spec[0]);
            });
            recentWrap.appendChild(chip);
          });
          body.appendChild(recentWrap);
        }
        var actions = UI.el("div", "gb-dtbl-style-actions");
        var clear = UI.el("button", "gb-dtbl-style-option gb-dtbl-clear-formatting");
        clear.type = "button";
        clear.setAttribute("data-docs-table-clear", "1");
        clear.textContent = NS.tr("docs-tables-clear-formatting", "Clear formatting");
        clear.addEventListener("click", function () {
          restore();
          committed = true;
          closeDialog();
          if (NS.ops && NS.ops.clearFormatting) NS.ops.clearFormatting();
        });
        actions.appendChild(clear);
        var makeCustom = UI.el("button", "gb-dtbl-style-option gb-dtbl-new-custom");
        makeCustom.type = "button";
        makeCustom.setAttribute("data-docs-table-custom-open", "1");
        makeCustom.textContent = NS.tr("docs-tables-custom-style", "Custom table style");
        makeCustom.addEventListener("click", function () {
          committed = true;
          closeDialog();
          UI.openCustomStyleDialog();
        });
        actions.appendChild(makeCustom);
        body.appendChild(actions);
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
