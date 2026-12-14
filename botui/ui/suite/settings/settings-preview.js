"use strict";
/* #3470 — Preview appearance and density in place. Appearance controls keep
   working exactly as before, but a change now marks the settings document
   dirty and exposes Apply / Revert / Cancel in a sticky footer. Apply verifies
   the persisted value; a refused write keeps the edited control on screen and
   explains the restriction inline (never "Saved"). */
(function () {
  var KEYS = {
    theme: "gb-theme",
    compact: "gb-compact-mode",
    textsize: "gb-text-size"
  };
  var TEXT_PX = { small: 14, default: 16, large: 18, xlarge: 20 };
  var snapshot = null;
  var dirty = {};
  var appliedTimer = null;

  function t(key, fallback, params) {
    var value = window.gbT ? window.gbT(key, fallback) : fallback;
    if (!params) return value;
    Object.keys(params).forEach(function (name) {
      value = value.split("{" + name + "}").join(String(params[name]));
    });
    return value;
  }

  function read(key) {
    try {
      if (key === "theme") return document.documentElement.getAttribute("data-theme") || "default";
      if (key === "compact") return document.body.classList.contains("compact-mode") ? "true" : "false";
      return localStorage.getItem(KEYS[key]) || "default";
    } catch (error) {
      return key === "compact" ? "false" : (key === "theme" ? "default" : "default");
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
      theme: read("theme"),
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
    if (read(key) === snapshot[key]) delete dirty[key];
    else dirty[key] = true;
    paint();
  }

  function markAll() {
    ["theme", "compact", "textsize"].forEach(function (key) {
      if (!snapshot) return;
      if (read(key) !== snapshot[key]) dirty[key] = true;
      else delete dirty[key];
    });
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
    var compact = document.body.classList.contains("compact-mode");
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
      var id = document.documentElement.getAttribute("data-theme") || "default";
      themeName.textContent = id.replace(/-/g, " ");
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
      pending.textContent = count
        ? t("settings-preview-pending", "{count} pending change(s)", { count: count })
        : t("settings-preview-clean", "No pending changes");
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
    var values = { theme: read("theme"), compact: read("compact"), textsize: read("textsize") };
    try {
      Object.keys(dirty).forEach(function (key) { persist(key, values[key]); });
    } catch (error) {
      status(t("settings-preview-denied",
        "This browser refused to save the change. Your edit stays on screen; allow site storage or contact your administrator, then try again."), true);
      return;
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

  function revert(message) {
    if (!snapshot) return;
    try {
      persist("theme", snapshot.theme);
      if (window.ThemeManager && typeof window.ThemeManager.loadTheme === "function") {
        window.ThemeManager.loadTheme(snapshot.theme);
      } else {
        document.documentElement.setAttribute("data-theme", snapshot.theme);
      }
      persist("compact", snapshot.compact);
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
      var theme = target.closest(".theme-option");
      if (theme) window.setTimeout(function () { mark("theme"); }, 0);
    }, false);
    window.addEventListener("gb-compact-mode-changed", function () { mark("compact"); });
    window.addEventListener("gb-theme-changed", function () { mark("theme"); });
    document.addEventListener("gb:themechange", function () { mark("theme"); });
    document.addEventListener("htmx:afterSwap", function () {
      if (!snapshot) takeSnapshot();
      paint();
    });
    document.addEventListener("htmx:load", function () {
      if (!snapshot) takeSnapshot();
      paint();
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
    markAll();
  }

  document.addEventListener("htmx:load", init);
  document.addEventListener("htmx:afterSwap", init);
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", init);
  else init();

  bindControls();
  window.GBSettingsPreview = { apply: apply, revert: revert, refresh: paint };
})();
