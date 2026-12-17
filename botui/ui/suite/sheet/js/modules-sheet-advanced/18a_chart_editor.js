"use strict";
window.SheetChartEditor = (function () {
  function t(key, fallback, params) {
    var text = fallback;
    if (typeof window.gbT === "function") text = window.gbT(key, fallback, params);
    else if (window.SheetI18n && typeof window.SheetI18n.t === "function") text = window.SheetI18n.t(key, fallback, params);
    if (params && typeof params === "object" && text === fallback) {
      Object.keys(params).forEach(function (name) {
        text = String(text).split("{" + name + "}").join(String(params[name]));
      });
    }
    return text;
  }

  function field(labelText, control) {
    const row = document.createElement("label");
    row.style.cssText = "display:block;margin-bottom:8px;";
    const span = document.createElement("span");
    span.textContent = labelText;
    span.style.cssText = "display:block;font-size: var(--id-text-xs);color:var(--sheet-fg,var(--id-ink));margin-bottom:3px;";
    control.style.cssText =
      "width:100%;box-sizing:border-box;padding:5px 7px;border-radius: var(--id-radius-sm);" +
      "border:1px solid var(--sheet-border,var(--id-line));background:var(--sheet-bg,var(--id-paper));" +
      "color:var(--sheet-fg,var(--id-ink));font:var(--id-text-sm)/1.3 var(--id-font-sans,system-ui,sans-serif);";
    row.appendChild(span);
    row.appendChild(control);
    return row;
  }

  function open(chart, anchorEl, onApply) {
    const existing = document.getElementById("ss-chart-editor");
    if (existing) existing.remove();
    const original = {
      chart_type: chart.chart_type || "bar",
      title: chart.title || "",
      data_range: chart.data_range || "",
      label_range: chart.label_range || "",
    };

    const box = document.createElement("div");
    box.id = "ss-chart-editor";
    box.setAttribute("role", "dialog");
    box.setAttribute("aria-label", t("sheet-charting-edit-title", "Edit chart"));
    box.style.cssText =
      "position:fixed;z-index:var(--z-overlay);min-width:250px;padding:14px;border-radius: var(--id-radius-sm);" +
      "background:var(--sheet-bg-elevated,var(--id-ink));color:var(--sheet-fg,var(--id-gray-100));" +
      "border:1px solid var(--sheet-border,var(--id-ink));box-shadow:0 10px 30px color-mix(in srgb, var(--id-ink) 45%, transparent);" +
      "font:13px system-ui,sans-serif;";

    const titleInput = document.createElement("input");
    titleInput.type = "text";
    titleInput.value = chart.title || "";
    titleInput.id = "ssChartTitle";

    const typeSelect = document.createElement("select");
    typeSelect.id = "ssChartType";
    const typeOptions = [["bar", "Bar"], ["column", "Column"], ["line", "Line"], ["area", "Area"], ["pie", "Pie"], ["scatter", "Scatter"]];
    const currentType = chart.chart_type || "bar";
    if (!typeOptions.some(function (pair) { return pair[0] === currentType; })) {
      typeOptions.push([currentType, currentType]);
    }
    typeOptions.forEach(function (pair) {
      const option = document.createElement("option");
      option.value = pair[0];
      const typeKey = "sheet-charting-type-" + pair[0];
      option.textContent = t(typeKey, pair[1]);
      option.setAttribute("data-i18n", typeKey);
      if (currentType === pair[0]) option.selected = true;
      typeSelect.appendChild(option);
    });

    const rangeInput = document.createElement("input");
    rangeInput.type = "text";
    rangeInput.value = chart.data_range || "";
    rangeInput.id = "ssChartRange";
    rangeInput.placeholder = "A1:B11";

    const labelInput = document.createElement("input");
    labelInput.type = "text";
    labelInput.value = chart.label_range || "";
    labelInput.id = "ssChartLabelRange";
    labelInput.placeholder = "A2:A11";

    const actions = document.createElement("div");
    actions.style.cssText = "display:flex;gap:8px;justify-content:flex-end;margin-top:10px;";
    const cancel = document.createElement("button");
    cancel.type = "button";
    cancel.textContent = t("sheet-charting-cancel", "Cancel");
    cancel.setAttribute("data-i18n", "sheet-charting-cancel");
    cancel.style.cssText =
      "padding:5px 12px;border-radius: var(--id-radius-sm);border:1px solid var(--sheet-border,var(--id-ink));" +
      "background:transparent;color:var(--sheet-fg,var(--id-gray-100));cursor:pointer;";
    const save = document.createElement("button");
    save.type = "button";
    save.textContent = t("sheet-charting-apply", "Apply");
    save.setAttribute("data-i18n", "sheet-charting-apply");
    save.id = "ssChartApply";
    save.style.cssText =
      "padding:5px 12px;border-radius: var(--id-radius-sm);border:1px solid var(--id-success);background:var(--id-success);" +
      "color:var(--id-surface-solid);cursor:pointer;";

    actions.appendChild(cancel);
    actions.appendChild(save);
    box.appendChild(field(t("sheet-charting-editor-title", "Title"), titleInput));
    box.appendChild(field(t("sheet-charting-editor-type", "Type"), typeSelect));
    box.appendChild(field(t("sheet-charting-editor-data-range", "Data range"), rangeInput));
    box.appendChild(field(t("sheet-charting-editor-category-range", "Category range"), labelInput));
    box.appendChild(actions);
    document.body.appendChild(box);

    const rect = anchorEl && anchorEl.getBoundingClientRect
      ? anchorEl.getBoundingClientRect()
      : { left: 40, top: 40, bottom: 40 };
    const top = Math.min(window.innerHeight - box.offsetHeight - 10, rect.bottom + 6);
    const left = Math.min(window.innerWidth - box.offsetWidth - 10, Math.max(10, rect.left));
    box.style.top = Math.max(10, top) + "px";
    box.style.left = Math.max(10, left) + "px";

    const close = function () {
      box.remove();
      document.removeEventListener("pointerdown", dismiss);
      document.removeEventListener("keydown", onKey);
    };
    const dismiss = function (event) {
      if (!box.contains(event.target)) close();
    };
    const onKey = function (event) {
      if (event.key === "Escape") close();
    };
    cancel.addEventListener("click", close);
    save.addEventListener("click", function () {
      close();
      if (typeof onApply === "function") {
        const changes = {};
        const nextTitle = titleInput.value;
        const nextType = typeSelect.value;
        const nextRange = rangeInput.value.trim();
        const nextLabel = labelInput.value.trim();
        if (nextTitle !== original.title) changes.title = nextTitle;
        if (nextType !== original.chart_type) changes.chart_type = nextType;
        if (nextRange && nextRange !== original.data_range) changes.data_range = nextRange;
        if (nextLabel !== original.label_range) changes.label_range = nextLabel;
        if (Object.keys(changes).length) onApply(changes);
      }
    });
    setTimeout(function () {
      document.addEventListener("pointerdown", dismiss);
      document.addEventListener("keydown", onKey);
    }, 0);
    titleInput.focus();
  }


  return { open: open };
})();
