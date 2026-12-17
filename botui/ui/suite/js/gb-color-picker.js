"use strict";
(function () {
  if (window.GBColorPicker) return;

  var PALETTE = [
    "#000000", "#434343", "#666666", "#999999", "#b7b7b7", "#cccccc", "#efefef", "#ffffff",
    "#980000", "#ff0000", "#ff9900", "#ffff00", "#00ff00", "#00ffff", "#4a86e8", "#9900ff",
    "#e6b8af", "#f4cccc", "#fce5cd", "#fff2cc", "#d9ead3", "#d0e0e3", "#c9daf8", "#d9d2e9",
    "#dd7e6b", "#ea9999", "#f9cb9c", "#ffe599", "#b6d7a8", "#a2c4c9", "#a4c2f4", "#b4a7d6",
    "#cc4125", "#e06666", "#f6b26b", "#ffd966", "#93c47d", "#76a5af", "#6d9eeb", "#8e7cc3",
    "#a61c00", "#cc0000", "#e69138", "#f1c232", "#6aa84f", "#45818e", "#3c78d8", "#674ea7",
    "#5b0f00", "#660000", "#783f04", "#7f6000", "#274e13", "#0c343d", "#1c4587", "#20124d"
  ];
  var RECENT_KEY = "gb_recent_colors";
  var MAX_RECENT = 12;
  var popover = null;
  var active = null;

  function esc(s) {
    return String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/"/g, "&quot;");
  }

  function normHex(v) {
    if (!v) return null;
    var text = String(v).trim();
    if (/^[0-9a-fA-F]{3}$/.test(text)) text = text[0] + text[0] + text[1] + text[1] + text[2] + text[2];
    if (/^[0-9a-fA-F]{6}$/.test(text)) return "#" + text.toLowerCase();
    if (/^#[0-9a-fA-F]{6}$/.test(text)) return text.toLowerCase();
    var rgb = /^rgba?\(\s*(\d+(?:\.\d+)?)\s*[,\s]\s*(\d+(?:\.\d+)?)\s*[,\s]\s*(\d+(?:\.\d+)?)(?:\s*[,/]\s*([\d.]+%?))?\s*\)$/i.exec(text);
    if (!rgb) return null;
    if (rgb[4] !== undefined) {
      var alpha = String(rgb[4]).slice(-1) === "%"
        ? parseFloat(rgb[4]) / 100
        : parseFloat(rgb[4]);
      if (!isFinite(alpha) || alpha <= 0) return null;
    }
    var channels = [rgb[1], rgb[2], rgb[3]].map(function (channel) {
      var value = Math.max(0, Math.min(255, Math.round(parseFloat(channel) || 0)));
      return ("0" + value.toString(16)).slice(-2);
    });
    return "#" + channels.join("");
  }

  function resolveColor(v) {
    var hex = normHex(v);
    if (hex) return hex;
    var text = String(v || "").trim();
    var token = /^var\(\s*(--[A-Za-z0-9_-]+)\s*\)$/.exec(text);
    if (!token) return null;
    if (typeof window.getComputedStyle !== "function" || !document.documentElement) return null;
    try {
      var computed = window.getComputedStyle(document.documentElement);
      if (!computed || typeof computed.getPropertyValue !== "function") return null;
      return normHex(computed.getPropertyValue(token[1]));
    } catch (e) {
      if (window.gbLogError) window.gbLogError(e, "resolveColor");
      return null;
    }
  }

  function loadRecent() {
    try { return gbStoreGet(RECENT_KEY, []) || []; } catch (e) { return []; }
  }

  function saveRecent(color) {
    var hex = normHex(color);
    if (!hex) return;
    var list = loadRecent().filter(function (c) { return c !== hex; });
    list.unshift(hex);
    if (list.length > MAX_RECENT) list = list.slice(0, MAX_RECENT);
    try { localStorage.setItem(RECENT_KEY, JSON.stringify(list)); } catch (e) { window.gbLogError ? gbLogError(e, "saveRecent") : console.error("saveRecent", e); }
  }

  function injectCss() {
    if (document.getElementById("gb-color-picker-css")) return;
    var style = document.createElement("style");
    style.id = "gb-color-picker-css";
    style.textContent = [
      ".gb-cp-trigger{display:inline-flex;align-items:center;justify-content:center;gap:2px;min-width:44px;min-height:44px;height:44px;padding:0 8px;border:1px solid transparent;border-radius:6px;background:transparent;cursor:pointer;color:inherit;position:relative;}",
      ".gb-cp-trigger:hover{background:rgba(148,163,184,.14);}",
      ".gb-cp-swatch{width:14px;height:14px;border-radius:3px;border:1px solid rgba(0,0,0,.2);box-shadow:inset 0 0 0 1px rgba(255,255,255,.15);flex:0 0 auto;}",
      ".gb-cp-pop{position:fixed;z-index:var(--z-system);background:#1f2937;color:#f9fafb;border:1px solid #374151;border-radius:8px;box-shadow:0 10px 30px rgba(0,0,0,.35);padding:10px;width:404px;max-width:calc(100vw - 16px);font:12px/1.4 system-ui,sans-serif;}",
      ".gb-cp-title{font-size:11px;color:#9ca3af;margin:4px 0 6px;text-transform:uppercase;letter-spacing:.04em;}",
      ".gb-cp-grid{display:grid;grid-template-columns:repeat(auto-fill,44px);gap:4px;}",
      ".gb-cp-cell{width:44px;height:44px;border-radius:4px;border:1px solid rgba(255,255,255,.12);cursor:pointer;padding:0;}",
      ".gb-cp-cell:hover{transform:scale(1.08);border-color:#fff;}",
      ".gb-cp-row{display:flex;gap:6px;align-items:center;margin-top:8px;}",
      ".gb-cp-hex{flex:1;min-width:0;height:44px;border:1px solid #4b5563;border-radius:6px;background:#111827;color:#f9fafb;padding:0 8px;font:12px ui-monospace,monospace;}",
      ".gb-cp-hex:focus{outline:2px solid #60a5fa;border-color:#60a5fa;}",
      ".gb-cp-native{position:relative;overflow:hidden;display:inline-flex;align-items:center;height:44px;padding:0 10px;border:1px solid #4b5563;border-radius:6px;background:#111827;color:#e5e7eb;cursor:pointer;white-space:nowrap;}",
      ".gb-cp-native:focus-within{outline:2px solid #60a5fa;outline-offset:2px;border-color:#60a5fa;}",
      ".gb-cp-native input{position:absolute;inset:0;opacity:0;cursor:pointer;}",
      ".gb-cp-recent{min-height:22px;}",
      ".gb-cp-empty{color:#6b7280;font-size:11px;padding:2px 0;}"
    ].join("");
    document.head.appendChild(style);
  }

  function ensurePopover() {
    if (popover) return popover;
    injectCss();
    popover = document.createElement("div");
    popover.className = "gb-cp-pop";
    popover.style.display = "none";
    popover.setAttribute("role", "dialog");
    popover.setAttribute("aria-label", (typeof window.gbT === "function" ? window.gbT("color-picker-choose", "Choose colour") : "Choose colour"));
    document.body.appendChild(popover);
    popover.addEventListener("keydown", function (e) {
      if (e.key === "Escape" && active) {
        e.preventDefault();
        e.stopPropagation();
        close();
      }
    });
    document.addEventListener("pointerdown", function (e) {
      if (!active) return;
      if (popover.contains(e.target)) return;
      if (active.trigger && active.trigger.contains(e.target)) return;
      close();
    });
    document.addEventListener("keydown", function (e) {
      if (e.key === "Escape" && active) close();
    });
    window.addEventListener("scroll", function () { if (active) position(); }, true);
    window.addEventListener("resize", function () { if (active) position(); });
    return popover;
  }

  function position() {
    if (!active || !popover) return;
    var r = active.trigger.getBoundingClientRect();
    var top = r.bottom + 6;
    var left = r.left;
    var pw = popover.offsetWidth || 404, ph = popover.offsetHeight || 320;
    if (left + pw > window.innerWidth - 8) left = Math.max(8, window.innerWidth - pw - 8);
    if (top + ph > window.innerHeight - 8) top = Math.max(8, r.top - ph - 6);
    popover.style.top = top + "px";
    popover.style.left = left + "px";
  }

  function render() {
    var p = ensurePopover();
    var current = (active && active.original) || "#000000";
    var recent = loadRecent();
    var recentHtml = recent.length
      ? '<div class="gb-cp-grid gb-cp-recent">' + recent.map(function (c) {
          return '<button type="button" class="gb-cp-cell" data-color="' + esc(c) + '" title="' + esc(c) + '" style="background:' + esc(c) + '"></button>';
        }).join("") + "</div>"
      : '<div class="gb-cp-empty">No recent colours</div>';
    p.innerHTML =
      '<div class="gb-cp-title">' + (typeof window.gbT === "function" ? window.gbT("color-picker-palette", "Palette") : "Palette") + '</div>' +
      '<div class="gb-cp-grid">' + PALETTE.map(function (c) {
        return '<button type="button" class="gb-cp-cell" data-color="' + c + '" title="' + c + '" style="background:' + c + '"></button>';
      }).join("") + "</div>" +
      '<div class="gb-cp-title" style="margin-top:8px">Recent</div>' +
      recentHtml +
      '<div class="gb-cp-row">' +
        '<input class="gb-cp-hex" type="text" value="' + esc(current) + '" aria-label="Hex colour" spellcheck="false" maxlength="7">' +
        '<label class="gb-cp-native">More…<input type="color" value="' + esc(current) + '" aria-label="More colours"></label>' +
      "</div>";

    p.querySelectorAll("[data-color]").forEach(function (btn) {
      btn.addEventListener("pointerdown", function (e) { e.preventDefault(); });
      btn.addEventListener("click", function () {
        commit(btn.getAttribute("data-color"));
      });
    });
    var hex = p.querySelector(".gb-cp-hex");
    function commitHex() {
      if (!active) return;
      var v = normHex(hex.value);
      if (v) { commit(v); }
      else { hex.value = active.original || "#000000"; }
    }
    hex.addEventListener("keydown", function (e) {
      if (e.key === "Enter") { e.preventDefault(); commitHex(); }
    });
    // Moving focus away (Tab, clicking a control) is never a colour choice.
    // Typed hex commits explicitly with Enter; blur only moves focus.
    var native = p.querySelector(".gb-cp-native input[type='color']");
    if (native) {
      native.addEventListener("input", function () {
        hex.value = native.value;
        preview(native.value);
      });
      native.addEventListener("change", function () {
        commit(native.value);
      });
    }
  }

  function applyColor(hex) {
    if (!active) return;
    active.valueEl.value = hex;
    if (active.swatch) active.swatch.style.background = hex;
  }

  function restorePreview() {
    if (!active) return;
    var original = active.original || "#000000";
    var previous = active.lastPreview || normHex(active.valueEl.value) || original;
    if (active.previewed) {
      applyColor(original);
      active.valueEl.dispatchEvent(new CustomEvent("gb-color-cancel", {
        detail: { value: original, previous: previous }
      }));
    }
    active.previewed = false;
    active.lastPreview = null;
  }

  function canCommitActive() {
    if (!active || !active.opts || typeof active.opts.canCommit !== "function") return true;
    try { return active.opts.canCommit(active.valueEl) !== false; } catch (e) {
      window.gbLogError ? gbLogError(e, "colorPicker.canCommit") : console.error("colorPicker.canCommit", e);
      return false;
    }
  }

  function preview(color) {
    var hex = normHex(color);
    if (!hex || !active) return;
    if (!canCommitActive()) return;
    active.previewed = true;
    active.lastPreview = hex;
    applyColor(hex);
    active.valueEl.dispatchEvent(new CustomEvent("gb-color-preview", {
      detail: { value: hex, original: active.original }
    }));
  }

  function commit(color) {
    var hex = normHex(color);
    if (!hex || !active) return;
    if (!canCommitActive()) { finish(); return; }
    var previous = active.original || "#000000";
    saveRecent(hex);
    applyColor(hex);
    active.valueEl.dispatchEvent(new CustomEvent("gb-color-commit", {
      detail: { value: hex, previous: previous }
    }));
    active.valueEl.dispatchEvent(new Event("change", { bubbles: true }));
    active.previewed = false;
    active.lastPreview = null;
    finish();
  }

  function readCurrent(inst) {
    var hex = null;
    if (inst && inst.opts && typeof inst.opts.getValue === "function") {
      try { hex = normHex(inst.opts.getValue(inst.valueEl)); } catch (e) {
        window.gbLogError ? gbLogError(e, "colorPicker.getValue") : console.error("colorPicker.getValue", e);
      }
    }
    if (!hex && inst && inst.valueEl) hex = resolveColor(inst.valueEl.value);
    if (!hex && inst && inst.opts) hex = resolveColor(inst.opts.defaultValue);
    return hex || "#000000";
  }

  function open(inst) {
    active = inst;
    var current = readCurrent(inst);
    inst.original = current;
    inst.previewed = false;
    inst.lastPreview = null;
    applyColor(current);
    render();
    popover.style.display = "block";
    position();
    var hex = popover.querySelector(".gb-cp-hex");
    if (hex) { try { hex.focus(); hex.select(); } catch (e) { window.gbLogError ? gbLogError(e, "open") : console.error("open", e); } }
  }

  function finish() {
    if (popover) popover.style.display = "none";
    active = null;
  }

  function close() {
    restorePreview();
    finish();
  }

  function enhance(valueEl, opts) {
    if (!valueEl || valueEl._gbColorEnhanced) return valueEl._gbColorPicker || null;
    opts = opts || {};
    var trigger = opts.trigger;
    var created = false;
    if (!trigger) {
      trigger = document.createElement("button");
      trigger.type = "button";
      created = true;
    }
    if (!trigger.classList.contains("gb-cp-trigger")) trigger.classList.add("gb-cp-trigger");
    if (!trigger.getAttribute("type")) trigger.setAttribute("type", "button");
    if (created) {
      trigger.title = opts.title || valueEl.title || "Choose colour";
      trigger.setAttribute("aria-label", trigger.title);
      trigger.innerHTML = (opts.iconHtml || "") + '<span class="gb-cp-swatch"></span>';
      valueEl.parentNode.insertBefore(trigger, valueEl);
    }
    var swatch = trigger.querySelector(".gb-cp-swatch");
    if (!swatch) {
      swatch = document.createElement("span");
      swatch.className = "gb-cp-swatch";
      trigger.appendChild(swatch);
    }
    valueEl._gbColorEnhanced = true;
    var inst = { valueEl: valueEl, trigger: trigger, swatch: swatch, opts: opts };
    valueEl._gbColorPicker = inst;
    var initial = resolveColor(valueEl.value) || resolveColor(opts.defaultValue) || "#000000";
    valueEl.value = initial;
    swatch.style.background = initial;
    if (valueEl.type === "color") {
      valueEl.style.position = "absolute";
      valueEl.style.opacity = "0";
      valueEl.style.pointerEvents = "none";
      valueEl.style.width = "0";
      valueEl.style.height = "0";
      valueEl.tabIndex = -1;
    }
    trigger.addEventListener("pointerdown", function (e) { e.preventDefault(); });
    trigger.addEventListener("click", function (e) {
      e.preventDefault();
      e.stopPropagation();
      if (active === inst) { close(); } else { open(inst); }
    });
    valueEl.addEventListener("change", function () {
      var h = normHex(valueEl.value);
      if (h) swatch.style.background = h;
    });
    valueEl.addEventListener("gb-color-commit", function () {
      var h = normHex(valueEl.value);
      if (h) swatch.style.background = h;
    });
    valueEl.addEventListener("gb-color-preview", function () {
      var h = normHex(valueEl.value);
      if (h) swatch.style.background = h;
    });
    return inst;
  }

  window.GBColorPicker = {
    enhance: enhance,
    close: close,
    normHex: normHex,
    palette: PALETTE.slice()
  };
})();
