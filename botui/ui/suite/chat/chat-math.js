"use strict";

(function () {
  var SLOT_PREFIX = "GBMATHSLOT";
  var SLOT_SUFFIX = "END";

  (function loadKatex() {
    if (!document || typeof document.createElement !== "function") return;
    if (typeof window.katex !== "undefined") return;
    if (!document.querySelector("link[data-gb-katex]")) {
      var link = document.createElement("link");
      link.rel = "stylesheet";
      link.href = "/suite/js/vendor/katex/katex.min.css";
      link.setAttribute("data-gb-katex", "1");
      (document.head || document.documentElement).appendChild(link);
    }
    if (!document.querySelector("script[data-gb-katex]")) {
      var script = document.createElement("script");
      script.src = "/suite/js/vendor/katex/katex.min.js";
      script.async = false;
      script.setAttribute("data-gb-katex", "1");
      (document.head || document.documentElement).appendChild(script);
    }
  })();

  function katexAvailable() {
    return typeof window.katex !== "undefined" &&
      typeof window.katex.renderToString === "function";
  }

  function hasMath(text) {
    var value = String(text || "");
    return value.indexOf("$") !== -1 ||
      value.indexOf("\\(") !== -1 ||
      value.indexOf("\\[") !== -1;
  }

  function slotTag(index) {
    return SLOT_PREFIX + index + SLOT_SUFFIX;
  }

  function pushSlot(slots, tex, display) {
    slots.push({ tex: tex, display: display });
    return slotTag(slots.length - 1);
  }

  function extractSegment(segment, slots) {
    var out = segment;
    out = out.replace(/\$\$([\s\S]+?)\$\$/g, function (match, tex) {
      return pushSlot(slots, tex, true);
    });
    out = out.replace(/\\\[([\s\S]+?)\\\]/g, function (match, tex) {
      return pushSlot(slots, tex, true);
    });
    out = out.replace(/\\\(([\s\S]+?)\\\)/g, function (match, tex) {
      return pushSlot(slots, tex, false);
    });
    out = out.replace(
      /(^|[^a-zA-Z0-9$])\$(?!\d)([^$\n]+?)\$(?=[^a-zA-Z0-9$]|$)/gm,
      function (match, before, tex) {
        if (!tex || !tex.trim()) return match;
        return before + pushSlot(slots, tex, false);
      }
    );
    return out;
  }

  function extract(text) {
    var source = String(text == null ? "" : text);
    var slots = [];
    if (!katexAvailable() || !hasMath(source)) return { text: source, slots: slots };
    var parts = source.split(/(```[\s\S]*?```)/);
    for (var index = 0; index < parts.length; index++) {
      if (index % 2 === 1) continue;
      parts[index] = extractSegment(parts[index], slots);
    }
    return { text: parts.join(""), slots: slots };
  }

  function renderOne(tex, display) {
    try {
      return window.katex.renderToString(String(tex).trim(), {
        displayMode: !!display,
        throwOnError: false,
        strict: false,
        trust: false,
        output: "htmlAndMathml"
      });
    } catch (error) {
      var escaped = String(tex)
        .replace(/&/g, "&amp;")
        .replace(/</g, "&lt;")
        .replace(/>/g, "&gt;");
      return '<code class="gb-math-error">' + escaped + "</code>";
    }
  }

  function restore(html, slots) {
    if (!html || !slots || !slots.length) return html;
    var out = String(html);
    for (var index = 0; index < slots.length; index++) {
      var tag = slotTag(index);
      if (out.indexOf(tag) === -1) continue;
      var slot = slots[index];
      var className = slot.display ? "gb-math-display" : "gb-math-inline";
      var rendered = '<span class="' + className + '">' +
        renderOne(slot.tex, slot.display) + "</span>";
      out = out.split(tag).join(rendered);
    }
    return out;
  }

  window.GBChatMath = {
    enabled: katexAvailable,
    hasMath: hasMath,
    extract: extract,
    restore: restore
  };
})();
