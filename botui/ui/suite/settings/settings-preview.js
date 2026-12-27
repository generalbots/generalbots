"use strict";
/* Preview appearance and density in the current desktop before saving. */
(function () {
  if (window.GBSettingsPreview) return;

  var KEYS = {
    compact: "gb-compact-mode",
    textsize: "gb-text-size"
  };
  var TEXT_PX = { small: 14, default: 16, large: 18, xlarge: 20 };
  var snapshot = null;
  var dirty = {};
  var appliedTimer = null;
  var applying = false;

  function t(key, fallback, params) {
    if (window.gbT) return window.gbT(key, fallback, params);
    return params ? fallback.replace("{count}", String(params.count)) : fallback;
  }

  function read(key) {
    try {
      if (key === "theme") {
        var active = window.GBThemeState.state();
        return JSON.stringify([active.scheme, active.accent, active.custom]);
      }
      if (key === "compact") return document.body.classList.contains("compact-mode") ? "true" : "false";
      return localStorage.getItem(KEYS[key]) || "default";
    } catch (error) {
      return key === "compact" ? "false" : "default";
    }
  }

  function compactCheckbox() {
    return document.querySelector('input[name="compact_mode"]');
  }

  function textsizeRow() {
    return document.getElementById("settings-textsize-row");
  }

  function takeSnapshot() {
    snapshot = {
      compact: read("compact"),
      textsize: read("textsize")
    };
    dirty = {};
    paint();
  }

  function hasDirty() {
    return Object.keys(dirty).length > 0;
  }

  function mark(key) {
    if (!snapshot) takeSnapshot();
    var baseline = snapshot[key];
    if (key === "theme") {
      var saved = window.GBThemeState.saved();
      baseline = JSON.stringify([saved.scheme, saved.accent, saved.custom || null]);
    }
    if (read(key) === baseline) delete dirty[key];
    else dirty[key] = true;
    paint();
  }

  function preview() {
    var card = document.getElementById("settings-preview-card");
    if (!card) return;
    var style = window.getComputedStyle(document.documentElement);
    var accent = style.getPropertyValue("--id-accent").trim() || "currentColor";
    var surface = style.getPropertyValue("--id-surface-solid").trim();
    var ink = style.getPropertyValue("--id-ink").trim();
    var line = style.getPropertyValue("--id-line").trim();
    var compact = document.body.classList.contains("compact-mode") ||
      document.documentElement.classList.contains("compact-mode");
    var minHeight = compact ? "18px" : "26px";
    card.setAttribute("data-density", compact ? "compact" : "comfortable");
    card.querySelectorAll("[data-preview-line]").forEach(function (lineEl) {
      lineEl.style.minHeight = minHeight;
    });
    var swatch = card.querySelector("[data-preview-accent]");
    if (swatch) swatch.style.background = accent;
    var shell = card.querySelector(".settings-preview-window");
    if (shell) {
      if (surface) shell.style.background = surface;
      if (ink) shell.style.color = ink;
      if (line) shell.style.borderColor = line;
    }
    var density = card.querySelector("[data-preview-density]");
    if (density) {
      density.textContent = compact
        ? t("settings-preview-compact", "Compact")
        : t("settings-preview-comfortable", "Comfortable");
    }
    var themeName = card.querySelector("[data-preview-theme]");
    if (themeName) {
      var active = window.GBThemeState.state();
      var manager = window.ThemeManager;
      var accent = manager.getAvailableThemes().find(function (theme) { return theme.id === active.accent; });
      themeName.removeAttribute("data-i18n");
      themeName.textContent = accent ? manager.label(accent) : t("label-custom", "Custom");
    }
  }

  function footer() {
    return document.getElementById("settings-preview-footer");
  }

  function status(message, isError) {
    var node = document.getElementById("settings-preview-status");
    if (!node) return;
    node.textContent = message || "";
    node.dataset.state = isError ? "error" : "info";
  }

  function paint() {
    preview();
    var bar = footer();
    if (!bar) return;
    var count = Object.keys(dirty).length;
    var pending = document.getElementById("settings-preview-pending");
    if (pending) {
      var key = "settings-preview-clean";
      var fallback = "No pending changes";
      if (count === 1) {
        key = "settings-preview-pending-one";
        fallback = "{count} pending change";
      } else if (count > 1) {
        key = "settings-preview-pending";
        fallback = "{count} pending changes";
      }
      // Preserve the live count if a full-page translation runs while dirty.
      var params = count ? { count: count } : null;
      pending.setAttribute("data-i18n", key);
      if (params) pending.setAttribute("data-i18n-params", JSON.stringify(params));
      else pending.removeAttribute("data-i18n-params");
      var label = t(key, fallback, params);
      if (pending.textContent !== label) pending.textContent = label;
    }
    var apply = document.getElementById("settings-preview-apply");
    var revert = document.getElementById("settings-preview-revert");
    var cancel = document.getElementById("settings-preview-cancel");
    if (apply) apply.disabled = !count;
    if (revert) revert.disabled = !count;
    if (cancel) cancel.disabled = !count;
    var changed = document.getElementById("settings-preview-changed");
    if (changed) {
      changed.textContent = count
        ? Object.keys(dirty).map(function (key) {
          return t("settings-preview-key-" + key, key);
        }).join(" · ")
        : "";
    }
  }

  function persist(key, value) {
    localStorage.setItem(KEYS[key], String(value));
    var saved = localStorage.getItem(KEYS[key]);
    if (saved !== String(value)) throw new Error("settings write refused");
  }

  function apply() {
    if (!hasDirty()) return;
    var values = { compact: read("compact"), textsize: read("textsize") };
    applying = true;
    try {
      Object.keys(dirty).forEach(function (key) {
        if (key !== "theme") persist(key, values[key]);
      });
      if (dirty.theme && !window.GBThemeState.commit()) {
        status(t("settings-preview-theme-not-ready",
          "The theme preview is still loading. Wait for it to finish and apply again."), true);
        return;
      }
    } catch (error) {
      status(t("settings-preview-denied",
        "This browser refused to save the change. Your edit stays on screen; allow site storage or contact your administrator, then try again."), true);
      return;
    } finally {
      applying = false;
    }
    snapshot = values;
    dirty = {};
    paint();
    status(t("settings-preview-saved", "Saved"), false);
    if (appliedTimer) window.clearTimeout(appliedTimer);
    appliedTimer = window.setTimeout(function () { status("", false); }, 2400);
  }

  function restoreTextSize(name) {
    var px = TEXT_PX[name] || TEXT_PX.default;
    var root = document.documentElement.style;
    root.setProperty("--id-scale", String(px / 14));
    root.setProperty("--id-text-base", px + "px");
    root.setProperty("--id-text-md", px + 1 + "px");
    root.setProperty("--id-text-lg", px + 2 + "px");
    root.setProperty("--id-text-xl", px + 3 + "px");
    root.setProperty("--id-text-sm", Math.max(11, px - 2) + "px");
    root.setProperty("--id-text-xs", Math.max(10, px - 4) + "px");
    if (window.loadTextSizePanel) window.loadTextSizePanel();
  }

  async function revert(message) {
    if (!snapshot) return;
    try {
      if (dirty.theme && !await window.GBThemeState.cancel()) return;
      persist("compact", snapshot.compact);
      document.documentElement.classList.toggle("compact-mode", snapshot.compact === "true");
      document.body.classList.toggle("compact-mode", snapshot.compact === "true");
      var checkbox = compactCheckbox();
      if (checkbox) checkbox.checked = snapshot.compact === "true";
      persist("textsize", snapshot.textsize);
      restoreTextSize(snapshot.textsize);
    } catch (error) {
      status(t("settings-preview-denied",
        "This browser refused to save the change. Your edit stays on screen; allow site storage or contact your administrator, then try again."), true);
      return;
    }
    dirty = {};
    paint();
    status(message, false);
    window.setTimeout(function () { status("", false); }, 2200);
  }

  function bindControls() {
    document.addEventListener("change", function (event) {
      var target = event.target;
      if (target && target.name === "compact_mode") mark("compact");
    }, true);
    document.addEventListener("click", function (event) {
      var target = event.target;
      if (!target || !target.closest) return;
      if (target.closest("#settings-textsize-row .ts-btn")) {
        window.setTimeout(function () { mark("textsize"); }, 0);
      }
    }, false);
    window.addEventListener("gb-compact-mode-changed", function () { mark("compact"); });
    window.addEventListener("gb:themechange", function () { mark("theme"); });
    window.addEventListener("gb:appearance-saved", function () {
      if (!applying) mark("theme");
    });
  }

  function bindFooter() {
    var applyBtn = document.getElementById("settings-preview-apply");
    var revertBtn = document.getElementById("settings-preview-revert");
    var cancelBtn = document.getElementById("settings-preview-cancel");
    if (applyBtn && applyBtn.dataset.previewBound !== "1") {
      applyBtn.dataset.previewBound = "1";
      applyBtn.addEventListener("click", apply);
    }
    if (revertBtn && revertBtn.dataset.previewBound !== "1") {
      revertBtn.dataset.previewBound = "1";
      revertBtn.addEventListener("click", function () {
        revert(t("settings-preview-reverted", "Original appearance restored"));
      });
    }
    if (cancelBtn && cancelBtn.dataset.previewBound !== "1") {
      cancelBtn.dataset.previewBound = "1";
      cancelBtn.addEventListener("click", function () {
        revert(t("settings-preview-cancelled", "Preview cancelled — nothing was saved"));
      });
    }
  }

  function init() {
    bindFooter();
    if (!snapshot) takeSnapshot();
    else paint();
    if (window.GBThemeState) mark("theme");
  }

  document.addEventListener("htmx:load", init);
  document.addEventListener("htmx:afterSwap", init);
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", init);
  else init();

  bindControls();
  async function previewTheme(choice) {
    var result = await window.GBThemeState.preview(choice);
    if (result === false) status(t("theme-load-failed-title", "Theme not changed"), true);
    if (result === true) status("", false);
  }
  window.GBSettingsPreview = { apply: apply, revert: revert, refresh: paint, previewTheme: previewTheme };
})();
