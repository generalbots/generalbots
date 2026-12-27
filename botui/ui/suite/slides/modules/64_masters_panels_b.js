"use strict";
(function (window) {
  var M = (window.GBSlidesMasters = window.GBSlidesMasters || {});
  var t = M.tr;

  function layoutOptions(state) {
    return state.layouts.map(function (l) { return { value: l.id, label: l.name }; });
  }

  M.buildLayoutPanel = function (api, state) {
    var box = M.section("slides-masters-section-layouts", "Layouts");
    // #4198 — visual layout thumbnails before the raw geometry fields. Each
    // card draws the real placeholder boxes from the layout definitions, and a
    // click selects it for the raw editor below.
    var gallery = document.createElement("div");
    gallery.className = "sm-layout-gallery";
    gallery.setAttribute("role", "listbox");
    gallery.setAttribute("aria-label", t("slides-masters-layout-gallery", "Layouts"));
    var selectedLayout = M.selectedLayoutId;
    if (!selectedLayout || !state.layouts.some(function (l) { return l.id === selectedLayout; })) {
      selectedLayout = state.layouts[0].id;
    }
    M.selectedLayoutId = selectedLayout;
    var picker = M.selectField("slides-masters-layout-list", "Layouts", layoutOptions(state), selectedLayout);
    picker.controlNode.addEventListener("change", function () {
      M.selectedLayoutId = picker.controlNode.value;
      api.rebuild();
    });
    state.layouts.forEach(function (item) {
      var card = document.createElement("button");
      card.type = "button";
      card.className = "sm-layout-card" + (item.id === picker.controlNode.value ? " is-selected" : "");
      card.setAttribute("data-layout-id", item.id);
      card.setAttribute("role", "option");
      card.setAttribute("aria-selected", item.id === picker.controlNode.value ? "true" : "false");
      var mini = document.createElement("span");
      mini.className = "sm-layout-mini";
      mini.style.background = item.background || M.idValue("color.lt1") || "var(--id-surface-solid)";
      Object.keys(item.placeholders || {}).forEach(function (role) {
        var g = item.placeholders[role];
        if (!g) return;
        var cell = document.createElement("span");
        cell.className = "sm-layout-box sm-layout-box-" + role;
        cell.style.left = (Math.max(0, Number(g.x) || 0) / 960 * 100) + "%";
        cell.style.top = (Math.max(0, Number(g.y) || 0) / 540 * 100) + "%";
        cell.style.width = (Math.max(1, Number(g.w) || 1) / 960 * 100) + "%";
        cell.style.height = (Math.max(1, Number(g.h) || 1) / 540 * 100) + "%";
        cell.title = t("slides-masters-role-" + role, role);
        mini.appendChild(cell);
      });
      card.appendChild(mini);
      var name = document.createElement("span");
      name.className = "sm-layout-card-name";
      name.textContent = item.name;
      card.appendChild(name);
      var used = Object.keys(state.slides || {}).filter(function (key) {
        return (state.slides[key] || {}).layoutId === item.id;
      }).length;
      var count = document.createElement("span");
      count.className = "sm-layout-card-usage";
      count.textContent = t("slides-masters-layout-usage", "{n} slide(s)", { n: used });
      card.appendChild(count);
      card.addEventListener("click", function () {
        M.selectedLayoutId = item.id;
        picker.controlNode.value = item.id;
        api.rebuild();
      });
      gallery.appendChild(card);
    });
    box.appendChild(gallery);
    box.appendChild(picker);
    var actions = document.createElement("div");
    actions.className = "sm-row";
    var nameField = M.textField("slides-masters-layout-name", "Layout name", "", "slides-masters-layout-name", "Layout name");
    nameField.className = "sm-inline-field";
    actions.appendChild(nameField);
    actions.appendChild(M.button("slides-masters-layout-add", "New layout", function () {
      var name = nameField.controlNode.value.trim();
      if (!name) { M.status(api, "slides-masters-status-name-required", "Please enter a name"); return; }
      var created = M.addLayout(name);
      if (created && created.id) M.selectedLayoutId = created.id;
      M.status(api, "slides-masters-status-layout-added", "Layout created");
      api.rebuild();
    }, "primary"));
    actions.appendChild(M.button("slides-masters-layout-duplicate", "Duplicate layout", function () {
      var copy = M.duplicateLayout(picker.controlNode.value);
      if (copy && copy.id) M.selectedLayoutId = copy.id;
      M.status(api, "slides-masters-status-layout-dup", "Layout duplicated");
      api.rebuild();
    }));
    actions.appendChild(M.button("slides-masters-layout-rename", "Rename layout", function () {
      var name = nameField.controlNode.value.trim();
      if (!name) { M.status(api, "slides-masters-status-name-required", "Please enter a name"); return; }
      M.renameLayout(picker.controlNode.value, name);
      M.status(api, "slides-masters-status-layout-renamed", "Layout renamed");
      api.rebuild();
    }));
    actions.appendChild(M.button("slides-masters-layout-delete", "Delete layout", function () {
      var deleting = picker.controlNode.value;
      var ok = M.deleteLayout(deleting);
      if (ok && M.selectedLayoutId === deleting) M.selectedLayoutId = null;
      M.status(api, ok ? "slides-masters-status-layout-deleted" : "slides-masters-status-layout-last",
        ok ? "Layout deleted" : "At least one layout is required");
      api.rebuild();
    }));
    box.appendChild(actions);

    var layout = null;
    state.layouts.forEach(function (l) { if (l.id === picker.controlNode.value) layout = l; });
    if (!layout) return box;
    var props = document.createElement("div");
    props.className = "sm-row";
    var bg = M.textField("slides-masters-layout-background", "Background colour", layout.background);
    var footer = M.textField("slides-masters-layout-footer", "Footer text", layout.footer);
    props.appendChild(bg); props.appendChild(footer);
    box.appendChild(props);
    var numLabel = document.createElement("label");
    numLabel.className = "sm-check";
    var num = document.createElement("input");
    num.type = "checkbox";
    num.checked = !!layout.number;
    M.labelled(numLabel, "data-i18n", "slides-masters-layout-number", "Show slide number");
    numLabel.insertBefore(num, numLabel.firstChild);
    box.appendChild(numLabel);
    box.appendChild(M.button("slides-masters-action-save", "Save", function () {
      M.setLayoutField(layout.id, "background", bg.controlNode.value);
      M.setLayoutField(layout.id, "footer", footer.controlNode.value);
      M.setLayoutField(layout.id, "number", num.checked);
      M.status(api, "slides-masters-status-layout-saved", "Layout saved");
      api.rebuild();
    }, "primary"));

    box.appendChild(M.el("h3", "sm-subtitle", "slides-masters-layout-placeholder", "Placeholder geometry"));
    var geo = document.createElement("div");
    geo.className = "sm-geo-grid";
    M.ROLES.forEach(function (role) {
      var current = layout.placeholders[role] || { x: 0, y: 0, w: 100, h: 40 };
      var line = document.createElement("div");
      line.className = "sm-geo-row";
      line.appendChild(M.el("span", "sm-geo-role", "slides-masters-role-" + role, role));
      var fields = {};
      ["x", "y", "w", "h"].forEach(function (axis) {
        var input = document.createElement("input");
        input.type = "number";
        input.className = "sm-geo-input";
        input.value = current[axis];
        M.labelled(input, "data-i18n-aria-label", "slides-masters-geo-" + axis, axis);
        line.appendChild(input);
        fields[axis] = input;
      });
      line.appendChild(M.button("slides-masters-geo-save", "Save", function () {
        var geometry = {};
        ["x", "y", "w", "h"].forEach(function (axis) { geometry[axis] = Number(fields[axis].value) || 0; });
        M.setPlaceholder(layout.id, role, geometry);
        M.status(api, "slides-masters-status-layout-geo", "Placeholder geometry saved");
      }));
      geo.appendChild(line);
    });
    box.appendChild(geo);
    return box;
  };

  M.buildBrandPanel = function (api, state) {
    var box = M.section("slides-masters-section-brand", "Brand kit");
    var brand = M.clone(state.brand);
    var fonts = M.textField("slides-masters-brand-fonts", "Approved fonts", brand.fonts.join(", "));
    var palette = M.textField("slides-masters-brand-palette", "Approved colours", brand.palette.join(", "));
    var logo = M.textField("slides-masters-brand-logo", "Logo URL", brand.logoUrl);
    box.appendChild(fonts); box.appendChild(palette); box.appendChild(logo);
    var lockLabel = document.createElement("label");
    lockLabel.className = "sm-check";
    var lock = document.createElement("input");
    lock.type = "checkbox";
    lock.checked = !!brand.locked;
    M.labelled(lockLabel, "data-i18n", "slides-masters-brand-locked", "Brand lock");
    lockLabel.insertBefore(lock, lockLabel.firstChild);
    box.appendChild(lockLabel);
    var mode = M.selectField("slides-masters-brand-mode", "Lock mode", [
      { value: "warn", label: t("slides-masters-brand-mode-warn", "Warn only") },
      { value: "block", label: t("slides-masters-brand-mode-block", "Block off-brand content") }
    ], brand.mode);
    box.appendChild(mode);
    box.appendChild(M.button("slides-masters-action-save", "Save", function () {
      brand.fonts = fonts.controlNode.value.split(",").map(function (s) { return s.trim(); }).filter(Boolean);
      brand.palette = palette.controlNode.value.split(",").map(function (s) { return s.trim(); }).filter(Boolean);
      brand.logoUrl = logo.controlNode.value.trim();
      brand.locked = lock.checked;
      brand.mode = mode.controlNode.value;
      M.saveBrand(brand);
      M.status(api, "slides-masters-status-brand-saved", "Brand kit saved");
      api.rebuild();
    }, "primary"));

    box.appendChild(M.el("h3", "sm-subtitle", "slides-masters-brand-test", "Test an insertion"));
    var test = document.createElement("div");
    test.className = "sm-row";
    var fontTest = M.textField("slides-masters-brand-test-font", "Font to insert", "");
    var colorTest = M.textField("slides-masters-brand-test-color", "Colour to insert", "");
    fontTest.className = "sm-inline-field"; colorTest.className = "sm-inline-field";
    test.appendChild(fontTest); test.appendChild(colorTest);
    test.appendChild(M.button("slides-masters-brand-test-run", "Check", function () {
      var result = M.checkInsert(M.init(), { font: fontTest.controlNode.value.trim(), color: colorTest.controlNode.value.trim() });
      if (result.allowed && !result.reasons.length) {
        M.status(api, "slides-masters-brand-ok", "Insertion allowed");
        return;
      }
      var reason = result.reasons[0];
      var kindKey = "slides-masters-brand-kind-" + reason.kind;
      var kind = t(kindKey, reason.kind);
      if (result.mode === "block") {
        M.status(api, "slides-masters-brand-blocked", "Off-brand {kind} \u201c{value}\u201d was blocked",
          { kind: kind, value: reason.value });
      } else {
        M.status(api, "slides-masters-brand-warned", "Off-brand {kind} \u201c{value}\u201d is not in the brand kit",
          { kind: kind, value: reason.value });
      }
    }));
    box.appendChild(test);
    return box;
  };

  M.buildTemplatesPanel = function (api, state) {
    var box = M.section("slides-masters-section-templates", "Template library");
    var nameField = M.textField("slides-masters-template-name", "Template name", "", "slides-masters-template-name", "Template name");
    nameField.className = "sm-inline-field";
    var row = document.createElement("div");
    row.className = "sm-row";
    row.appendChild(nameField);
    row.appendChild(M.button("slides-masters-template-save", "Save template", function () {
      var name = nameField.controlNode.value.trim();
      if (!name) { M.status(api, "slides-masters-status-name-required", "Please enter a name"); return; }
      var entry = M.saveTemplate(name);
      M.status(api, "slides-masters-status-template-saved", "Template {name} saved", { name: entry.name });
      api.rebuild();
    }, "primary"));
    box.appendChild(row);
    if (!state.templates.length) {
      box.appendChild(M.el("p", "sm-hint", "slides-masters-template-empty", "No saved templates"));
      return box;
    }
    var list = document.createElement("div");
    list.className = "sm-template-list";
    state.templates.slice().reverse().forEach(function (entry) {
      var line = document.createElement("div");
      line.className = "sm-template-row";
      var label = document.createElement("span");
      label.textContent = entry.name + " \u00b7 " + entry.savedAt;
      line.appendChild(label);
      line.appendChild(M.button("slides-masters-template-restore", "Restore", function () {
        M.restoreTemplate(entry.versionId);
        M.status(api, "slides-masters-status-template-restored", "Template {name} restored", { name: entry.name });
        api.rebuild();
      }));
      line.appendChild(M.button("slides-masters-template-delete", "Delete", function () {
        M.deleteTemplate(entry.versionId);
        M.status(api, "slides-masters-status-template-deleted", "Template {name} deleted", { name: entry.name });
        api.rebuild();
      }));
      list.appendChild(line);
    });
    box.appendChild(list);
    return box;
  };

  function jumpToSlide(state, slideKey) {
    if (slideKey === null || slideKey === undefined) return;
    var index = M.slideIndex(state, slideKey);
    if (index < 0) return;
    var key = String(index);
    var thumb = document.querySelector('.sl-thumb[data-index="' + key + '"]') ||
      document.querySelector('.sl-thumb[data-slide="' + key + '"]');
    if (thumb && typeof thumb.click === "function") thumb.click();
    var canvas = document.getElementById("slide-canvas");
    if (canvas && canvas.setAttribute) canvas.setAttribute("data-slide-id", key);
  }

  M.buildReviewPanel = function (api, state) {
    var box = M.section("slides-masters-section-review", "Quality review");
    var live = M.reviewContent ? M.reviewContent(state) : { content: {}, media: null };
    var findings = M.review(state, { content: live.content, media: live.media });
    var ignored = M.reviewIgnored();
    var ignoredCount = Object.keys(ignored).length;
    var summary = M.el("p", "sm-hint");
    summary.textContent = t("slides-masters-review-summary", "{n} issue(s) found", {
      n: findings.length
    });
    box.appendChild(summary);
    if (M.canUndo && M.canUndo()) {
      box.appendChild(M.button("slides-masters-review-undo", "Undo last change", function () {
        M.undo();
        M.status(api, "slides-masters-status-ready", "Ready");
        api.rebuild();
      }));
    }
    if (!findings.length) {
      box.appendChild(M.el("p", "sm-hint", "slides-masters-review-clear",
        "No layout, brand or slide content issues detected"));
    } else {
      var list = document.createElement("div");
      list.className = "sm-review-list";
      findings.forEach(function (item) {
        var row = document.createElement("div");
        row.className = "sm-review-row sm-review-" + item.severity;
        row.setAttribute("data-review-kind", item.kind);
        row.setAttribute("data-review-id", item.id);
        var message = document.createElement("span");
        message.className = "sm-review-msg";
        message.textContent = t(item.messageKey, item.fallback, item.params);
        row.appendChild(message);
        var actions = document.createElement("div");
        actions.className = "sm-review-actions";
        if (item.slideKey !== null && item.slideKey !== undefined) {
          actions.appendChild(M.button("slides-masters-review-jump", "Go to slide", function () {
            jumpToSlide(state, item.slideKey);
          }));
        }
        if (item.fix) {
          actions.appendChild(M.button("slides-masters-review-apply", "Apply suggestion", function () {
            if (!M.applyReviewSuggestion(item)) return;
            M.status(api, "slides-masters-review-status-applied",
              "Suggestion applied — undo is available");
            api.rebuild();
          }, "primary"));
        }
        actions.appendChild(M.button("slides-masters-review-ignore", "Ignore", function () {
          M.ignoreReviewFinding(item.id);
          M.status(api, "slides-masters-review-status-ignored",
            "Issue ignored for this deck");
          api.rebuild();
        }));
        row.appendChild(actions);
        list.appendChild(row);
      });
      box.appendChild(list);
    }
    if (ignoredCount) {
      var line = M.el("p", "sm-hint");
      line.textContent = t("slides-masters-review-ignored", "{n} ignored issue(s)", {
        n: ignoredCount
      });
      box.appendChild(line);
      box.appendChild(M.button("slides-masters-review-clear-ignored", "Show ignored issues", function () {
        M.clearIgnoredReviews();
        api.rebuild();
      }));
    }
    return box;
  };
})(typeof window !== "undefined" ? window : globalThis);
