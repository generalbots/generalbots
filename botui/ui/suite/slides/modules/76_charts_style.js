"use strict";
(function (window) {
  var C = (window.GBSlidesCharts = window.GBSlidesCharts || {});
  var S = (C.style = C.style || {});
  var T = window.GBIdentityTokens || {};
  S.PATTERNS = ["solid", "diagonal", "dots", "grid", "cross", "horizontal"];

  function identity() { return typeof T.series === "function" ? T : null; }

  S.background = function () {
    return T.color ? (T.color("surface") || T.color("paper") || "") : "";
  };
  S.axisColor = function () { return T.color ? (T.color("muted") || "") : ""; };
  S.gridColor = function () { return T.color ? (T.color("line") || "") : ""; };
  S.titleColor = function () { return T.color ? (T.color("ink") || "") : ""; };
  S.labelColor = function () { return T.color ? (T.color("text") || "") : ""; };
  S.negativeColor = function () { return T.color ? (T.color("danger") || "") : ""; };
  S.axisSize = function () { return T.px ? T.px(T.VARS.textXs, 11) : 11; };
  S.titleSize = function () { return T.px ? T.px(T.VARS.textSm, 15) : 15; };
  S.labelSize = function () { return T.px ? T.px(T.VARS.textXs, 10) : 10; };

  function tokens(theme) {
    if (!theme || !theme.flat) return {};
    return theme.flat;
  }
  S.tokens = tokens;

  S.DEFAULT_PALETTE = ["#FFA65B", "#9CBDFE", "#64D7A6", "#64D3C6", "#C0B0FE", "#FFA095"];

  S.fallbackPalette = function () {
    var source = identity();
    var colors = source ? source.series() : [];
    return colors && colors.length ? colors : S.DEFAULT_PALETTE;
  };

  S.palette = function (theme, seen) {
    var flat = tokens(theme);
    var colors = [1, 2, 3, 4, 5, 6].map(function (n) {
      return flat["color.accent" + n];
    }).filter(function (color) { return typeof color === "string" && color.length > 0; });
    if (!flat["color.accent1"] && typeof window.GBSlidesMasters !== "undefined" &&
      window.GBSlidesMasters.state && window.GBSlidesMasters.state.themes) {
      var master = window.GBSlidesMasters.state.themes[window.GBSlidesMasters.state.master.defaultThemeId];
      if (master && (seen || []).indexOf(master) < 0) colors = S.palette(master, (seen || []).concat([theme, master]));
    }
    return colors.length ? colors : S.fallbackPalette();
  };

  // #4186 — keep an authored font family but add local metric fallbacks so
  // Arial/Calibri charts do not drift to an unrelated UI font when absent.
  S.FONT_FALLBACKS = {
    arial: 'Arial, "Liberation Sans", "Helvetica Neue", Helvetica, sans-serif',
    helvetica: 'Helvetica, Arial, "Liberation Sans", sans-serif',
    calibri: 'Calibri, Carlito, "Segoe UI", Arial, "Liberation Sans", sans-serif',
    cambria: 'Cambria, Caladea, Georgia, "Liberation Serif", serif',
    "times new roman": '"Times New Roman", "Liberation Serif", Times, serif',
    "courier new": '"Courier New", "Liberation Mono", Courier, monospace',
    consolas: 'Consolas, "Liberation Mono", Menlo, monospace'
  };
  S.fontStack = function (value) {
    var raw = String(value == null ? "" : value).trim();
    if (!raw) return "";
    var first = raw.split(",")[0].trim().replace(/^["']|["']$/g, "").toLowerCase();
    if (S.FONT_FALLBACKS[first]) return S.FONT_FALLBACKS[first];
    return raw;
  };
  S.font = function (theme, role) {
    var flat = tokens(theme);
    var stored = flat["font." + (role === "title" ? "major" : "minor")];
    if (stored) return S.fontStack(stored);
    return S.fontStack(T.font ? T.font(role === "title" ? "major" : "minor") : "");
  };

  S.seriesColor = function (chart, index, theme) {
    var series = chart.series[index];
    if (series && series.color) return series.color;
    var colors = S.palette(theme);
    return colors[index % colors.length];
  };

  S.seriesPattern = function (chart, index) {
    return chart.a11y.colorBlindSafe ? S.PATTERNS[index % S.PATTERNS.length] : "solid";
  };

  S.fillDescriptor = function (chart, index, theme) {
    var color = S.seriesColor(chart, index, theme);
    var pattern = S.seriesPattern(chart, index);
    if (pattern === "solid") return { fill: color, pattern: pattern };
    return { fill: color, pattern: pattern, patternId: "gbch-pat-" + pattern };
  };

  function parseColor(value) {
    var text = String(value || "").trim();
    var hex = /^#([0-9a-f]{3}|[0-9a-f]{6})$/i.exec(text);
    if (hex) {
      var h = hex[1];
      if (h.length === 3) h = h[0] + h[0] + h[1] + h[1] + h[2] + h[2];
      return [parseInt(h.slice(0, 2), 16), parseInt(h.slice(2, 4), 16), parseInt(h.slice(4, 6), 16)];
    }
    var rgb = /rgba?\(\s*(\d+)[,\s]+(\d+)[,\s]+(\d+)/i.exec(text);
    return rgb ? [parseInt(rgb[1], 10), parseInt(rgb[2], 10), parseInt(rgb[3], 10)] : null;
  }
  S.parseColor = parseColor;

  function luminance(rgb) {
    var channels = rgb.map(function (channel) {
      var value = channel / 255;
      return value <= 0.03928 ? value / 12.92 : Math.pow((value + 0.055) / 1.055, 2.4);
    });
    return 0.2126 * channels[0] + 0.7152 * channels[1] + 0.0722 * channels[2];
  }
  S.luminance = luminance;

  S.contrast = function (foreground, background) {
    var a = luminance(parseColor(foreground) || [0, 0, 0]);
    var b = luminance(parseColor(background) || [255, 255, 255]);
    return (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);
  };

  S.contrastWarnings = function (chart, theme, background) {
    if (!chart || !chart.a11y.contrastCheck) return [];
    var bg = background || S.background();
    return chart.series.map(function (series, index) {
      var color = S.seriesColor(chart, index, theme);
      var ratio = S.contrast(color, bg);
      return { seriesIndex: index, name: series.name, color: color, ratio: ratio, low: ratio < 3 };
    }).filter(function (item) { return item.low; });
  };

  S.formatNumber = function (value, format) {
    var n = C.num(value, 0);
    if (format === "0%") return Math.round(n * 100) + "%";
    if (format === "currency") return "$" + n.toFixed(2);
    if (format === "0.0") return n.toFixed(1);
    var rounded = Math.round(n);
    var text = String(Math.abs(rounded));
    var parts = [];
    while (text.length > 3) {
      parts.unshift(text.slice(-3));
      text = text.slice(0, -3);
    }
    parts.unshift(text);
    return (rounded < 0 ? "-" : "") + parts.join(",");
  };

  S.patternDefs = function (chart, theme) {
    if (!chart.a11y.colorBlindSafe) return [];
    return S.PATTERNS.map(function (name) {
      return { tag: "pattern", attrs: {
        id: "gbch-pat-" + name, width: 8, height: 8,
        patternUnits: "userSpaceOnUse"
      }, children: [{ tag: "rect", attrs: { width: 8, height: 8, fill: "none" }, children: [] },
        patternMark(name, S.seriesColor(chart, S.PATTERNS.indexOf(name), theme))] };
    });
  };

  function patternMark(name, color) {
    var stroke = { stroke: color, "stroke-width": 2 };
    if (name === "diagonal") return { tag: "path", attrs: Object.assign({ d: "M0 8 L8 0" }, stroke), children: [] };
    if (name === "horizontal") return { tag: "path", attrs: Object.assign({ d: "M0 4 H8" }, stroke), children: [] };
    if (name === "cross") return { tag: "path", attrs: Object.assign({ d: "M0 4 H8 M4 0 V8" }, stroke), children: [] };
    if (name === "grid") return { tag: "rect", attrs: Object.assign({ x: 1, y: 1, width: 6, height: 6, fill: "none" }, stroke), children: [] };
    return { tag: "circle", attrs: { cx: 4, cy: 4, r: 1.6, fill: color }, children: [] };
  }
})(typeof window !== "undefined" ? window : globalThis);
