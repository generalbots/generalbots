"use strict";
/* Slides identity bridge (#3169) — the ONLY place in Slides that reads a
 * colour, a font stack or a type step. Every renderer, canvas path, chart and
 * export builder asks this module for a value instead of carrying a literal.
 *
 * The values are the computed `--id-*` custom properties of the active theme,
 * read once from `:root` with getComputedStyle and cached until the identity
 * changes (accent, colour scheme or text size, all of which rewrite the
 * `style` attribute of <html>). Canvas, SVG and export paths cannot consume
 * `var(--id-*)` directly, so they call color()/font()/px() and get the resolved
 * value — there is no second palette table and no copied hex constant here.
 *
 * DOM-free callers (offline harnesses) get empty strings, which every consumer
 * treats as "unknown" and falls back to a neutral, never to a literal colour. */
(function (window) {
  var T = (window.GBIdentityTokens = window.GBIdentityTokens || {});

  /* Token key -> custom property. Keep this list to tokens DESIGN-SYSTEM.md
   * documents; a new consumer must reuse one of these names. */
  T.VARS = {
    accent: "--id-accent",
    accentHover: "--id-accent-hover",
    accentText: "--id-accent-text",
    accentSoft: "--id-accent-soft",
    accentRgb: "--id-accent-rgb",
    onAccent: "--id-on-accent",
    paper: "--id-paper",
    surface: "--id-surface-solid",
    surfaceAlt: "--id-surface-alt",
    overlay: "--id-overlay",
    ink: "--id-ink",
    text: "--id-text",
    muted: "--id-muted",
    line: "--id-line",
    lineSoft: "--id-line-soft",
    fill: "--id-fill",
    gray100: "--id-gray-100",
    gray200: "--id-gray-200",
    gray300: "--id-gray-300",
    gray400: "--id-gray-400",
    gray500: "--id-gray-500",
    danger: "--id-danger",
    dangerLine: "--id-danger-line",
    success: "--id-success",
    warn: "--id-warn",
    fontHeading: "--id-font-heading",
    fontSans: "--id-font-sans",
    fontMono: "--id-font-mono",
    textXs: "--id-text-xs",
    textSm: "--id-text-sm",
    textBase: "--id-text-base",
    textLg: "--id-text-lg"
  };

  var cache = { key: null, values: null };

  function doc() { return window.document || null; }
  function root() {
    var d = doc();
    return d && d.documentElement ? d.documentElement : null;
  }
  function canRead() {
    return typeof window.getComputedStyle === "function" && !!root();
  }
  function readRaw(name) {
    if (!canRead()) return "";
    var style = null;
    try { style = window.getComputedStyle(root()); } catch (e) { return ""; }
    if (!style || typeof style.getPropertyValue !== "function") return "";
    var value = style.getPropertyValue(name);
    return String(value == null ? "" : value).trim();
  }
  T.readRaw = readRaw;

  /* The signature moves whenever accent.js, textsize.js or theme.js write on
   * <html>. One attribute read replaces a getComputedStyle storm per element. */
  function signature() {
    var el = root();
    if (!el || typeof el.getAttribute !== "function") return "";
    return [el.getAttribute("style") || "", el.getAttribute("data-theme") || "",
      el.getAttribute("data-color-scheme") || ""].join("|");
  }

  function values() {
    var key = signature();
    if (cache.values && key === cache.key) return cache.values;
    var out = {};
    Object.keys(T.VARS).forEach(function (name) { out[name] = readRaw(T.VARS[name]); });
    cache = { key: key, values: out };
    return out;
  }
  T.values = values;

  T.color = function (name) {
    var all = values();
    return all[name] || "";
  };

  /* A stored value may be a literal colour (picked by the person or received
   * from the server) or a token reference written by the object model. Token
   * references resolve at render time, so a deck saved under one accent follows
   * the active theme instead of freezing yesterday's hex (#3169). */
  T.TOKEN_REF = "token:";
  T.resolve = function (value) {
    var text = String(value == null ? "" : value);
    if (text.indexOf(T.TOKEN_REF) !== 0) return text;
    return T.color(text.slice(T.TOKEN_REF.length));
  };

  /* Heading / body stack from the identity, never a generic serif or Arial. */
  T.font = function (role) {
    var all = values();
    var stack = role === "title" || role === "major" ? all.fontHeading : all.fontSans;
    if (!stack) return "";
    /* A stack authored as `'Fira Sans', …` is valid in a CSS declaration and in
     * an SVG font-family attribute; drop surrounding quotes only when absent. */
    return stack.replace(/\s*,\s*/g, ", ");
  };

  /* ---- colour math ----------------------------------------------------- */

  function clampByte(n) {
    return Math.max(0, Math.min(255, Math.round(n)));
  }
  function pad(n) { return (n < 16 ? "0" : "") + n.toString(16); }

  function parse(value) {
    var text = String(value == null ? "" : value).trim().toLowerCase();
    if (!text) return null;
    var short = /^#([0-9a-f]{3,4})$/.exec(text);
    if (short) {
      var h = short[1];
      return [parseInt(h[0] + h[0], 16), parseInt(h[1] + h[1], 16), parseInt(h[2] + h[2], 16)];
    }
    var long = /^#([0-9a-f]{6})([0-9a-f]{2})?$/.exec(text);
    if (long) {
      var v = long[1];
      return [parseInt(v.slice(0, 2), 16), parseInt(v.slice(2, 4), 16), parseInt(v.slice(4, 6), 16)];
    }
    var rgb = /^rgba?\(([^)]*)\)/.exec(text);
    if (rgb) return parseParts(rgb[1].split(/[,\s/]+/).filter(hasValue).slice(0, 3));
    var hsl = /^hsla?\(([^)]*)\)/.exec(text);
    if (hsl) {
      var parts = hsl[1].split(/[,\s/]+/).filter(hasValue).slice(0, 3);
      if (parts.length < 3) return null;
      return hslToRgb(parseFloat(parts[0]), parseFloat(parts[1]), parseFloat(parts[2]));
    }
    return null;
  }
  T.parse = parse;

  function hasValue(part) { return String(part).trim().length > 0; }

  function parseParts(parts) {
    if (parts.length < 3) return null;
    var out = parts.map(function (part) {
      var text = String(part).trim();
      if (text.indexOf("%") >= 0) return clampByte(parseFloat(text) * 2.55);
      return clampByte(parseFloat(text));
    });
    return out.some(isNaN) ? null : out;
  }

  function hslToRgb(hue, sat, light) {
    if (!isFinite(hue) || !isFinite(sat) || !isFinite(light)) return null;
    var h = ((hue % 360) + 360) % 360 / 360;
    var s = Math.max(0, Math.min(1, sat / 100));
    var l = Math.max(0, Math.min(1, light / 100));
    if (s === 0) return [clampByte(l * 255), clampByte(l * 255), clampByte(l * 255)];
    var q = l < 0.5 ? l * (1 + s) : l + s - l * s;
    var p = 2 * l - q;
    return [channel(p, q, h + 1 / 3), channel(p, q, h), channel(p, q, h - 1 / 3)];
  }
  function channel(p, q, t) {
    var x = t;
    if (x < 0) x += 1;
    if (x > 1) x -= 1;
    if (x < 1 / 6) return clampByte((p + (q - p) * 6 * x) * 255);
    if (x < 1 / 2) return clampByte(q * 255);
    if (x < 2 / 3) return clampByte((p + (q - p) * (2 / 3 - x) * 6) * 255);
    return clampByte(p * 255);
  }

  T.hex = function (rgb) {
    if (!rgb || rgb.length < 3) return "";
    return "#" + pad(clampByte(rgb[0])) + pad(clampByte(rgb[1])) + pad(clampByte(rgb[2]));
  };

  T.mix = function (from, to, weight) {
    var a = typeof from === "string" ? parse(from) : from;
    var b = typeof to === "string" ? parse(to) : to;
    if (!a || !b) return "";
    var w = Math.max(0, Math.min(1, Number(weight) || 0));
    return T.hex([a[0] + (b[0] - a[0]) * w, a[1] + (b[1] - a[1]) * w, a[2] + (b[2] - a[2]) * w]);
  };

  function luminance(rgb) {
    var channels = rgb.map(function (byte) {
      var v = byte / 255;
      return v <= 0.03928 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4);
    });
    return 0.2126 * channels[0] + 0.7152 * channels[1] + 0.0722 * channels[2];
  }
  T.luminance = luminance;

  T.contrast = function (a, b) {
    var first = typeof a === "string" ? parse(a) : a;
    var second = typeof b === "string" ? parse(b) : b;
    if (!first || !second) return 1;
    var la = luminance(first);
    var lb = luminance(second);
    return (Math.max(la, lb) + 0.05) / (Math.min(la, lb) + 0.05);
  };

  /* Push a colour toward the ink until it separates from the surface. Series
   * colours must stay legible on paper, so a low-contrast tint is not allowed
   * to ship: it is mixed further instead of being accepted as "decorative". */
  function separate(color, ink, surface, minimum) {
    var current = color;
    for (var i = 0; i < 8 && T.contrast(current, surface) < minimum; i += 1) {
      current = T.mix(current, ink, 0.2);
    }
    return current;
  }

  /* Six chart-series colours derived from the accent plus the identity ink and
   * muted greys. A monochrome ladder keeps the accent family honest (only the
   * accent varies per theme) while the contrast pass keeps every series visible
   * on the surface in both colour schemes. */
  T.series = function () {
    var all = values();
    var accent = parse(all.accent);
    if (!accent) return [];
    var ink = parse(all.ink) || [0, 0, 0];
    var surface = parse(all.surface) || parse(all.paper) || [255, 255, 255];
    var muted = parse(all.muted) || ink;
    var steps = [0, 0.18, 0.34, 0.5, 0.66];
    var out = steps.map(function (weight) {
      var color = weight === 0 ? T.hex(accent) : T.mix(accent, ink, weight);
      return separate(color, ink, surface, 2.4);
    });
    out.push(separate(T.hex(muted), ink, surface, 2.4));
    return out;
  };

  /* Type step in px for SVG/canvas attributes. Tokens are authored in rem (or
   * rewritten to px by textsize.js); both resolve against the root font size,
   * so the deck follows the person's text-size preference. */
  T.px = function (name, fallback) {
    var raw = readRaw(name);
    var match = /^(-?[\d.]+)(px|rem|em|pt)?$/.exec(raw);
    if (!match) return Number(fallback) || 0;
    var amount = parseFloat(match[1]);
    if (!isFinite(amount)) return Number(fallback) || 0;
    var unit = match[2] || "px";
    if (unit === "pt") return Math.round(amount * 96 / 72);
    if (unit === "rem" || unit === "em") {
      var base = 16;
      if (canRead()) {
        var size = parseFloat(window.getComputedStyle(root()).fontSize);
        if (isFinite(size) && size > 0) base = size;
      }
      return Math.round(amount * base);
    }
    return Math.round(amount);
  };

  /* Masters tokens: the 13 PowerPoint-style slots resolved from the identity
   * (ink/surface/secondary/accent ladder + the heading/body stacks). */
  T.flat = function () {
    var all = values();
    var ladder = T.series();
    var flat = {
      "color.dk1": all.ink || "",
      "color.lt1": all.surface || "",
      "color.dk2": all.muted || "",
      "color.lt2": all.gray300 || all.line || "",
      "font.major": T.font("major"),
      "font.minor": T.font("minor"),
      "effect.style": "flat"
    };
    for (var index = 0; index < 6; index += 1) {
      flat["color.accent" + (index + 1)] = ladder[index] || "";
    }
    return flat;
  };

  /* The payload the deck/poster generator sends so the server builds its theme
   * from the same identity instead of a preset table (#3169). */
  T.snapshot = function () {
    var all = values();
    return {
      accent: all.accent, accent_text: all.accentText, paper: all.paper,
      surface: all.surface, ink: all.ink, text: all.text, muted: all.muted,
      line: all.line, heading: T.font("major"), body: T.font("minor"),
      text_xs: T.px(T.VARS.textXs, 12), text_sm: T.px(T.VARS.textSm, 14),
      text_base: T.px(T.VARS.textBase, 16), text_lg: T.px(T.VARS.textLg, 18),
      series: T.series()
    };
  };

  /* Live re-theme: charts and previews re-read the tokens when the identity
   * changes in Settings › Appearance, without a page reload. */
  T.watch = function (handler) {
    if (typeof handler !== "function" || typeof window.MutationObserver !== "function") return;
    var el = root();
    if (!el) return;
    var previous = signature();
    var observer = new window.MutationObserver(function () {
      var next = signature();
      if (next === previous) return;
      previous = next;
      cache = { key: next, values: null };
      handler();
    });
    observer.observe(el, { attributes: true, attributeFilter: ["style", "data-theme", "data-color-scheme"] });
  };
})(typeof window !== "undefined" ? window : globalThis);
