"use strict";
(function (window) {
  var M = (window.GBSlidesMasters = window.GBSlidesMasters || {});
  var t = M.tr;

  M.tokenLabelKey = function (key) {
    if (key === "font.major") return "slides-masters-font-major";
    if (key === "font.minor") return "slides-masters-font-minor";
    if (key === "effect.style") return "slides-masters-effect-style";
    if (key === "layout") return "slides-masters-change-layout";
    return "slides-masters-color-" + key.slice("color.".length);
  };
  M.sourceLabel = function (source) {
    if (source === "master") return t("slides-masters-source-master", "Master");
    if (source === "layout") return t("slides-masters-source-layout", "Layout");
    if (source === "slide") return t("slides-masters-source-slide", "Slide (override)");
    return t("slides-masters-source-none", "Not set");
  };
  function currentIndex() {
    var cv = (window.SlideCanvas && window.SlideCanvas.canvas) || document.getElementById("slide-canvas");
    if (!cv) return 0;
    var raw = cv.dataset ? cv.dataset.slideId : cv.getAttribute("data-slide-id");
    var n = parseInt(raw, 10);
    return isFinite(n) && n >= 0 ? n : 0;
  }
  function themeOptions(state) {
    return Object.keys(state.themes).map(function (id) {
      return { value: id, label: state.themes[id].name };
    });
  }
  function layoutOptions(state) {
    return state.layouts.map(function (l) { return { value: l.id, label: l.name }; });
  }

  M.buildThemePanel = function (api, state) {
    var box = M.section("slides-masters-section-theme", "Theme tokens");
    var themeIds = Object.keys(state.themes);
    var selectedTheme = M.selectedThemeId;
    if (!selectedTheme || !state.themes[selectedTheme]) {
      selectedTheme = state.themes[state.master.defaultThemeId] ? state.master.defaultThemeId : themeIds[0];
    }
    M.selectedThemeId = selectedTheme;
    var picker = M.selectField("slides-masters-theme-select", "Theme", themeOptions(state), selectedTheme);
    picker.controlNode.className = "sm-theme-select";
    picker.controlNode.addEventListener("change", function () {
      M.selectedThemeId = picker.controlNode.value;
      api.rebuild();
    });
    box.appendChild(picker);
    var actions = document.createElement("div");
    actions.className = "sm-row";
    var nameField = M.textField("slides-masters-theme-name", "Theme name", "", "slides-masters-theme-name", "Theme name");
    nameField.className = "sm-inline-field";
    actions.appendChild(nameField);
    actions.appendChild(M.button("slides-masters-theme-add", "New theme", function () {
      var name = nameField.controlNode.value.trim();
      if (!name) { M.status(api, "slides-masters-status-name-required", "Please enter a name"); return; }
      var id = M.uid("theme");
      M.mutate(function (s) {
        s.themes[id] = { id: id, name: name, followIdentity: true, flat: M.defaultFlat() };
      });
      M.selectedThemeId = id;
      M.status(api, "slides-masters-status-theme-new", "Theme created");
      api.rebuild();
    }, "primary"));
    actions.appendChild(M.button("slides-masters-theme-dup", "Duplicate theme", function () {
      var id = picker.controlNode.value;
      var src = state.themes[id];
      if (!src) return;
      var copyId = M.uid("theme");
      M.mutate(function (s) {
        s.themes[copyId] = {
          id: copyId, name: src.name + " copy", followIdentity: src.followIdentity !== false,
          flat: M.clone(src.flat)
        };
      });
      M.selectedThemeId = copyId;
      M.status(api, "slides-masters-status-theme-dup", "Theme duplicated");
      api.rebuild();
    }));
    box.appendChild(actions);

    var active = M.view(state.themes[picker.controlNode.value] || state.themes[state.master.defaultThemeId] || state.themes[themeIds[0]]);
    if (!active) return box;
    // #4198 — live theme sample before the raw token fields: the author sees
    // heading/body typography, surface and accent colours the way the deck uses
    // them instead of having to decode hex tokens first.
    var sample = document.createElement("div");
    sample.className = "sm-theme-sample";
    sample.setAttribute("role", "group");
    sample.setAttribute("data-theme-id", active.id);
    sample.setAttribute("aria-label", t("slides-masters-theme-preview", "Live theme preview"));
    var ink = active.flat["color.dk1"] || M.idValue("color.dk1") || "var(--id-ink)";
    var paper = active.flat["color.lt1"] || M.idValue("color.lt1") || "var(--id-surface-solid)";
    var accent = active.flat["color.accent1"] || M.idValue("color.accent1") || "var(--id-accent-text)";
    var secondary = active.flat["color.accent2"] || M.idValue("color.accent2") || accent;
    sample.style.background = paper;
    sample.style.color = ink;
    var sampleHead = document.createElement("strong");
    sampleHead.className = "sm-theme-sample-title";
    sampleHead.style.fontFamily = active.flat["font.major"] || "inherit";
    sampleHead.textContent = t("slides-masters-theme-sample-title", "Slide title");
    sample.appendChild(sampleHead);
    var sampleBody = document.createElement("span");
    sampleBody.className = "sm-theme-sample-body";
    sampleBody.style.fontFamily = active.flat["font.minor"] || "inherit";
    sampleBody.textContent = t("slides-masters-theme-sample-body", "Body text sample");
    sample.appendChild(sampleBody);
    var swatches = document.createElement("span");
    swatches.className = "sm-theme-swatches";
    [["color.dk1", ink], ["color.lt1", paper], ["color.accent1", accent], ["color.accent2", secondary]]
      .forEach(function (pair) {
        var chip = document.createElement("span");
        chip.className = "sm-theme-swatch";
        chip.title = pair[0];
        chip.style.backgroundColor = pair[1];
        swatches.appendChild(chip);
      });
    sample.appendChild(swatches);
    var inheriting = Object.keys(state.slides || {}).filter(function (key) {
      var slide = state.slides[key] || {};
      return (slide.themeId || state.master.defaultThemeId) === active.id;
    }).length;
    var usage = document.createElement("p");
    usage.className = "sm-hint sm-theme-usage";
    usage.textContent = t("slides-masters-theme-usage", "Inherited by {n} slide(s) with explicit theme assignment.",
      { n: inheriting });
    box.appendChild(sample);
    box.appendChild(usage);

    var grid = document.createElement("div");
    grid.className = "sm-token-grid";
    M.TOKEN_KEYS.forEach(function (key) {
      var label = M.el("label", "sm-token", M.tokenLabelKey(key), key);
      var input = document.createElement("input");
      input.type = key === "effect.style" ? "text" : "text";
      input.className = "sm-token-input";
      input.value = active.flat[key] === undefined ? "" : String(active.flat[key]);
      var draftValue = M.pendingThemeValue && M.pendingThemeValue(active.id, key);
      if (draftValue !== undefined) input.value = draftValue;
      input.disabled = !M.themeSourceReady || !M.themeSourceReady() || key.indexOf("color.") !== 0;
      input.setAttribute("data-i18n-aria-label", M.tokenLabelKey(key));
      input.setAttribute("aria-label", t(M.tokenLabelKey(key), key));
      input.addEventListener("change", async function () {
        input.disabled = true;
        try {
          var proposal = await M.previewThemeToken(active.id, key, input.value);
          var scope = proposal.preview;
          if (!window.confirm(t("slides-masters-confirm-theme-scope",
            "Apply this theme change to {n} slide(s), across {masters} master(s)?",
            { n: scope.affected_slide_ids.length, masters: scope.shared_master_ids.length }))) return;
          await M.persistThemeToken(proposal);
          M.status(api, "slides-masters-theme-persisted", "Theme saved.");
          api.rebuild();
        } catch (error) {
          M.status(api, "slides-masters-theme-pending", "Theme was not saved. Your draft is retained; reload the theme and retry.");
        } finally {
          input.disabled = !M.themeSourceReady();
        }
      });
      label.appendChild(input);
      if (key.indexOf("color.") === 0) {
        var swatch = document.createElement("span");
        swatch.className = "sm-swatch";
        swatch.style.backgroundColor = active.flat[key];
        label.appendChild(swatch);
      }
      grid.appendChild(label);
    });
    box.appendChild(grid);
    return box;
  };

  M.buildInheritPanel = function (api, state) {
    var box = M.section("slides-masters-section-inherit", "Inheritance inspector");
    box.appendChild(M.el("p", "sm-hint", "slides-masters-inherit-hint", "Select a slide to inspect inherited values"));
    var keys = M.slideKeys(state);
    var options = (keys.length ? keys : ["0"]).map(function (k) {
      return { value: k, label: t("slides-delivery-slide", "Slide {n}", { n: M.slideIndex(state, k) + 1 }) };
    });
    var currentKey = M.slideKeyAt(state, currentIndex());
    var selectedKey = M.selectedInspectSlide != null ? M.selectedInspectSlide : currentKey;
    if (keys.length && keys.indexOf(selectedKey) < 0) selectedKey = currentKey;
    if (!options.some(function (option) { return option.value === selectedKey; })) selectedKey = options[0].value;
    M.selectedInspectSlide = selectedKey;
    var picker = M.selectField("slides-masters-apply-scope", "Apply to", options, selectedKey);
    picker.controlNode.addEventListener("change", function () {
      M.selectedInspectSlide = picker.controlNode.value;
      api.rebuild();
    });
    box.appendChild(picker);
    var table = document.createElement("div");
    table.className = "sm-inherit-grid";
    M.TOKEN_KEYS.forEach(function (key) {
      var res = M.resolve(state, picker.controlNode.value, key);

      var row = document.createElement("div");
      row.className = "sm-inherit-row";
      row.appendChild(M.el("span", "sm-inherit-prop", M.tokenLabelKey(key), key));
      var val = document.createElement("span");
      val.className = "sm-inherit-value";
      val.textContent = res.value === null ? t("slides-masters-change-none", "—") : String(res.value);
      row.appendChild(val);
      row.appendChild(M.el("span", "sm-inherit-from", "slides-masters-inherit-from", "Inherited from:"));
      var from = document.createElement("span");
      from.className = "sm-inherit-source";
      from.textContent = M.sourceLabel(res.source);
      row.appendChild(from);
      var input = document.createElement("input");
      input.type = "text";
      input.className = "sm-inherit-input";
      input.value = res.value === null ? "" : String(res.value);
      M.labelled(input, "data-i18n-aria-label", M.tokenLabelKey(key), key);
      row.appendChild(input);
      row.appendChild(M.button("slides-masters-inherit-set", "Set override", function () {
        M.setOverride(picker.controlNode.value, key, input.value);
        M.status(api, "slides-masters-status-override-set", "Override saved on slide {n}",
          { n: M.slideIndex(state, picker.controlNode.value) + 1 });
        api.rebuild();
      }));
      if (res.explicit) {
        row.appendChild(M.button("slides-masters-inherit-clear", "Clear override", async function () {
          try {
            var slideId = picker.controlNode.value;
            var theme = M.themeFor(state, state.slides[slideId]);
            var proposal = await M.previewThemeToken(theme.id, key, theme.flat[key], slideId);
            if (!window.confirm(t("slides-masters-confirm-theme-scope",
              "Apply this theme change to {n} slide(s), across {masters} master(s)?",
              { n: proposal.preview.affected_slide_ids.length, masters: proposal.preview.shared_master_ids.length }))) return;
            await M.persistThemeToken(proposal);
            M.status(api, "slides-masters-theme-persisted", "Theme saved.");
            api.rebuild();
          } catch (_) {
            M.status(api, "slides-masters-theme-pending", "Theme was not saved. Your draft is retained; reload the theme and retry.");
          }
        }));
      }
      table.appendChild(row);
    });
    box.appendChild(table);
    return box;
  };

  M.buildApplyPanel = function (api, state) {
    var box = M.section("slides-masters-section-apply", "Apply to slides");
    var scope = M.selectField("slides-masters-apply-scope", "Apply to", [
      { value: "selection", label: t("slides-masters-apply-selection", "Selected slide") },
      { value: "all", label: t("slides-masters-apply-all", "All slides") }
    ], "selection");
    box.appendChild(scope);
    var themePick = M.selectField("slides-masters-theme-select", "Theme", themeOptions(state), state.master.defaultThemeId);
    var layoutPick = M.selectField("slides-masters-layout-list", "Layouts", layoutOptions(state), state.layouts[0].id);
    themePick.controlNode.className = "sm-theme-select";
    layoutPick.controlNode.className = "sm-layout-select";
    box.appendChild(themePick);
    box.appendChild(layoutPick);

    function targets() {
      var all = M.slideKeys(state);
      if (scope.controlNode.value === "all") return all;
      var idx = M.slideKeyAt(state, currentIndex());
      return all.indexOf(idx) >= 0 ? [idx] : (all.length ? [all[0]] : []);
    }
    function refreshDiff() {
      diff.innerHTML = "";
      var rows = M.diffApply(M.init(), {
        slideKeys: targets(), themeId: themePick.controlNode.value, layoutId: layoutPick.controlNode.value
      });
      if (!rows.length) {
        diff.appendChild(M.el("p", "sm-hint", "slides-masters-apply-nochange", "No slides would change"));
        return;
      }
      rows.forEach(function (row) {
        var line = M.el("div", "sm-diff-row", "slides-masters-apply-row",
          "Slide {n}: {count} change(s)");
        line.textContent = t("slides-masters-apply-row", "Slide {n}: {count} change(s)",
          { n: M.slideIndex(state, row.slideKey) + 1, count: row.changes.length });
        row.changes.forEach(function (c) {
          var detail = document.createElement("span");
          detail.className = "sm-diff-detail";
          detail.textContent = "  " + t(M.tokenLabelKey(c.key), c.key) + ": " +
            String(c.before) + " \u2192 " + String(c.after) + " (" + M.sourceLabel(c.source) + ")";
          line.appendChild(detail);
        });
        diff.appendChild(line);
      });
    }
    var diff = document.createElement("div");
    diff.className = "sm-diff";
    box.appendChild(M.el("h3", "sm-subtitle", "slides-masters-apply-preview", "Changes preview"));
    box.appendChild(diff);
    scope.controlNode.addEventListener("change", refreshDiff);
    themePick.controlNode.addEventListener("change", refreshDiff);
    layoutPick.controlNode.addEventListener("change", refreshDiff);
    refreshDiff();

    var buttons = document.createElement("div");
    buttons.className = "sm-row";
    buttons.appendChild(M.button("slides-masters-apply-theme", "Apply theme", function () {
      var rows = M.applyTheme({ slideKeys: targets(), themeId: themePick.controlNode.value });
      M.status(api, "slides-masters-status-applied", "Applied to {n} slide(s)", { n: rows.length });
      api.rebuild();
    }, "primary"));
    buttons.appendChild(M.button("slides-masters-apply-layout", "Apply layout", function () {
      var rows = M.applyLayout({ slideKeys: targets(), layoutId: layoutPick.controlNode.value });
      M.status(api, "slides-masters-status-applied", "Applied to {n} slide(s)", { n: rows.length });
      api.rebuild();
    }));
    box.appendChild(buttons);
    return box;
  };
})(typeof window !== "undefined" ? window : globalThis);
