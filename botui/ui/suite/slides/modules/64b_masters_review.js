"use strict";
(function (window) {
  var M = (window.GBSlidesMasters = window.GBSlidesMasters || {});
  var Q = (M.quality = M.quality || {});
  var t = M.tr;
  var IGNORE_STORE = "slides:masters:ignored:v1:";

  Q.VERSION = 1;
  Q.MIN_CONTRAST = 4.5;
  Q.GRID = 8;
  Q.TOLERANCE = 2;
  Q.DECK_SIZES = {
    "16:9": { w: 960, h: 540, label: "16:9" },
    "4:3": { w: 720, h: 540, label: "4:3" }
  };

  function has(obj, key) { return !!obj && Object.prototype.hasOwnProperty.call(obj, key); }
  function finite(value) { return typeof value === "number" && isFinite(value); }
  function round(value) { return Math.round(value * 100) / 100; }

  Q.deckSize = function (aspect) {
    return Q.DECK_SIZES[aspect] || Q.DECK_SIZES["16:9"];
  };

  Q.roleLabel = function (role) {
    return M.tr("slides-masters-role-" + role, role);
  };

  Q.parseColor = function (value) {
    var text = String(value || "").trim();
    var hex = /^#([0-9a-f]{3}|[0-9a-f]{6})$/i.exec(text);
    if (hex) {
      var h = hex[1];
      if (h.length === 3) h = h[0] + h[0] + h[1] + h[1] + h[2] + h[2];
      return [parseInt(h.slice(0, 2), 16), parseInt(h.slice(2, 4), 16), parseInt(h.slice(4, 6), 16)];
    }
    var rgb = /rgba?\(\s*(\d+)[,\s]+(\d+)[,\s]+(\d+)/i.exec(text);
    return rgb ? [parseInt(rgb[1], 10), parseInt(rgb[2], 10), parseInt(rgb[3], 10)] : null;
  };

  Q.luminance = function (rgb) {
    var channels = rgb.map(function (channel) {
      var value = channel / 255;
      return value <= 0.03928 ? value / 12.92 : Math.pow((value + 0.055) / 1.055, 2.4);
    });
    return 0.2126 * channels[0] + 0.7152 * channels[1] + 0.0722 * channels[2];
  };

  Q.contrast = function (foreground, background) {
    var a = Q.parseColor(foreground), b = Q.parseColor(background);
    if (!a || !b) return null;
    var la = Q.luminance(a), lb = Q.luminance(b);
    return (Math.max(la, lb) + 0.05) / (Math.min(la, lb) + 0.05);
  };

  Q.textFit = function (text, box, options) {
    options = options || {};
    var source = String(text == null ? "" : text);
    var fontSize = Number(options.fontSize) > 0 ? Number(options.fontSize) : 18;
    var lineHeight = Number(options.lineHeight) > 0 ? Number(options.lineHeight) : 1.2;
    var ratio = Number(options.charWidthRatio) > 0 ? Number(options.charWidthRatio) : 0.55;
    var width = Math.max(1, Number(box && box.w) || 1);
    var height = Math.max(1, Number(box && box.h) || 1);
    var perLine = Math.max(1, Math.floor(width / (fontSize * ratio)));
    var lines = source.split(/\r?\n/).reduce(function (total, paragraph) {
      return total + Math.max(1, Math.ceil(paragraph.length / perLine));
    }, 0);
    var needed = lines * fontSize * lineHeight;
    return {
      lines: lines,
      neededHeight: round(needed),
      availableHeight: round(height),
      overflow: needed > height + 0.5,
      fontSize: fontSize,
      shrinksFont: false
    };
  };

  function boxOf(layout, role) {
    var g = layout && layout.placeholders && layout.placeholders[role];
    if (!g) return null;
    var box = { x: Number(g.x), y: Number(g.y), w: Number(g.w), h: Number(g.h) };
    if (!finite(box.x) || !finite(box.y) || !finite(box.w) || !finite(box.h)) return null;
    if (box.w <= 0 || box.h <= 0) return null;
    return box;
  }

  function clampBox(box, deck) {
    var grid = Q.GRID;
    var w = Math.max(grid, Math.min(box.w, deck.w - grid * 2));
    var h = Math.max(grid, Math.min(box.h, deck.h - grid * 2));
    var x = Math.min(Math.max(box.x, grid), deck.w - grid - w);
    var y = Math.min(Math.max(box.y, grid), deck.h - grid - h);
    return {
      x: round(Math.round(x / grid) * grid),
      y: round(Math.round(y / grid) * grid),
      w: round(w),
      h: round(h)
    };
  }

  function boxOutside(box, deck) {
    return box.x < 0 || box.y < 0 || box.x + box.w > deck.w + Q.TOLERANCE ||
      box.y + box.h > deck.h + Q.TOLERANCE;
  }

  function overlap(a, b) {
    var width = Math.min(a.x + a.w, b.x + b.w) - Math.max(a.x, b.x);
    var height = Math.min(a.y + a.h, b.y + b.h) - Math.max(a.y, b.y);
    return width > Q.TOLERANCE && height > Q.TOLERANCE;
  }

  function roleOrder(role) {
    var at = M.ROLES.indexOf(role);
    return at < 0 ? M.ROLES.length : at;
  }

  function layoutRoles(layout) {
    return Object.keys(layout.placeholders || {}).filter(function (role) {
      return roleOrder(role) < M.ROLES.length;
    }).sort(function (a, b) {
      return roleOrder(a) - roleOrder(b) || (a < b ? -1 : a > b ? 1 : 0);
    });
  }

  function dominantStart(roles, boxes) {
    var values = roles.map(function (role) { return { role: role, x: boxes[role].x }; });
    var best = null;
    values.forEach(function (candidate) {
      var count = values.filter(function (other) {
        return Math.abs(other.x - candidate.x) <= Q.TOLERANCE;
      }).length;
      if (!best || count > best.count || (count === best.count && candidate.x < best.x)) {
        best = { x: candidate.x, count: count };
      }
    });
    return best;
  }

  function themeView(state, themeId) {
    var theme = state.themes && state.themes[themeId || state.master.defaultThemeId];
    return theme ? M.view(theme) : null;
  }

  function finding(id, kind, severity, data) {
    var out = {
      id: id,
      kind: kind,
      severity: severity,
      layoutId: data.layoutId || null,
      slideKey: data.slideKey === undefined ? null : data.slideKey,
      role: data.role || null,
      themeId: data.themeId || null,
      messageKey: data.messageKey,
      fallback: data.fallback || data.messageKey,
      params: data.params || {},
      details: data.details || null,
      fix: data.fix || null
    };
    return out;
  }

  function collectLayoutFindings(state, deck, push, content, media, options) {
    var themes = state.themes || {};
    (state.layouts || []).forEach(function (layout) {
      var boxes = {};
      layoutRoles(layout).forEach(function (role) {
        var box = boxOf(layout, role);
        if (!box) return;
        boxes[role] = box;
        if (boxOutside(box, deck)) {
          push(finding("overflow:" + layout.id + ":" + role, "overflow", "error", {
            layoutId: layout.id,
            role: role,
            messageKey: "slides-masters-review-overflow",
            fallback: "{layout}: {role} placeholder extends outside the {aspect} slide",
            params: { layout: layout.name, role: Q.roleLabel(role), aspect: deck.label },
            fix: { kind: "geometry", layoutId: layout.id, role: role, geometry: clampBox(box, deck) }
          }));
        }
      });

      var roles = Object.keys(boxes);
      for (var i = 0; i < roles.length; i += 1) {
        for (var j = i + 1; j < roles.length; j += 1) {
          var aRole = roles[i], bRole = roles[j];
          if (!overlap(boxes[aRole], boxes[bRole])) continue;
          var a = boxes[aRole], b = boxes[bRole];
          var moved = a.y <= b.y ? { role: bRole, box: b } : { role: aRole, box: a };
          var below = (a.y <= b.y ? a : b);
          var newY = round(below.y + below.h + Q.GRID);
          var geometry = newY + moved.box.h <= deck.h
            ? { x: moved.box.x, y: newY, w: moved.box.w, h: moved.box.h } : null;
          push(finding("collision:" + layout.id + ":" + aRole + ":" + bRole, "collision", "error", {
            layoutId: layout.id,
            role: aRole,
            messageKey: "slides-masters-review-collision",
            fallback: "{layout}: {a} and {b} placeholders overlap",
            params: { layout: layout.name, a: Q.roleLabel(aRole), b: Q.roleLabel(bRole) },
            fix: geometry ? {
              kind: "geometry", layoutId: layout.id, role: moved.role, geometry: geometry
            } : null
          }));
        }
      }

      var textRoles = roles.filter(function (role) {
        return role === "title" || role === "subtitle" || role === "body";
      });
      if (textRoles.length > 1) {
        var dominant = dominantStart(textRoles, boxes);
        textRoles.forEach(function (role) {
          if (Math.abs(boxes[role].x - dominant.x) <= Q.TOLERANCE) return;
          push(finding("alignment:" + layout.id + ":" + role, "alignment", "warning", {
            layoutId: layout.id,
            role: role,
            messageKey: "slides-masters-review-alignment",
            fallback: "{layout}: {role} starts at x={x}, not {margin}",
            params: {
              layout: layout.name, role: Q.roleLabel(role),
              x: boxes[role].x, margin: dominant.x
            },
            fix: {
              kind: "geometry", layoutId: layout.id, role: role,
              geometry: { x: dominant.x, y: boxes[role].y, w: boxes[role].w, h: boxes[role].h }
            }
          }));
        });
      }

      var theme = themeView(state, null);
      var flat = theme ? theme.flat : {};
      textRoles.concat(["date", "footer", "number"]).forEach(function (role) {
        var binding = M.ROLE_BINDINGS[role];
        if (!binding || !binding.color) return;
        var foreground = layout.themeOverrides && has(layout.themeOverrides, binding.color)
          ? layout.themeOverrides[binding.color] : flat[binding.color];
        var background = layout.background || flat["color.lt1"];
        var ratio = Q.contrast(foreground, background);
        if (ratio === null || ratio >= Q.MIN_CONTRAST) return;
        push(finding("contrast:" + layout.id + ":" + role, "contrast", "warning", {
          layoutId: layout.id,
          role: role,
          messageKey: "slides-masters-review-contrast",
          fallback: "{layout}: {role} contrast {ratio}:1 is below {min}:1",
          params: {
            layout: layout.name, role: Q.roleLabel(role),
            ratio: ratio.toFixed(2), min: Q.MIN_CONTRAST
          },
          details: { ratio: round(ratio) }
        }));
      });
    });

    var brand = state.brand || {};
    var allowed = null;
    if (brand.locked && Array.isArray(brand.fonts) && brand.fonts.length) allowed = brand.fonts;
    else if (Array.isArray(options.availableFonts)) allowed = options.availableFonts;
    if (allowed && allowed.length) {
      Object.keys(themes).sort().forEach(function (themeId) {
        var view = themeView(state, themeId);
        if (!view) return;
        ["font.major", "font.minor"].forEach(function (key) {
          var font = view.flat[key];
          if (!font) return;
          var ok = allowed.some(function (name) {
            return String(name).toLowerCase() === String(font).toLowerCase();
          });
          if (ok) return;
          push(finding("font:" + themeId + ":" + key, "font", "warning", {
            themeId: themeId,
            messageKey: "slides-masters-review-font",
            fallback: "{theme}: {key} uses “{font}”, which is not in the approved brand fonts",
            params: { theme: view.name, key: M.tr(M.tokenLabelKey(key), key), font: font },
            details: { font: font, allowed: allowed.slice() }
          }));
        });
      });
    }

    // Content read from the rendered deck can cover a slide that has no local
    // master entry yet (the deck was not opened through the masters panel), so
    // the review scans the union instead of dropping those findings.
    var slideKeys = state.slides ? M.slideKeys(state).slice() : [];
    Object.keys(content).forEach(function (key) {
      if (slideKeys.indexOf(key) < 0) slideKeys.push(key);
    });
    slideKeys.sort(function (a, b) { return M.slideIndex(state, a) - M.slideIndex(state, b); }).forEach(function (slideKey) {
      var slide = state.slides[slideKey] || {};
      var values = content[slideKey] || slide.content || {};
      var number = M.slideIndex(state, slideKey) + 1;
      var layout = M.layoutFor(state, slide);
      if (!layout && values.layoutId) {
        state.layouts.forEach(function (l) { if (l.id === values.layoutId) layout = l; });
      }
      if (!layout) layout = state.layouts[0];
      Object.keys(values).sort().forEach(function (role) {
        var value = values[role];
        if (!value || typeof value !== "object") return;
        if (value.src || value.media) {
          var src = String(value.src || value.media);
          var missing = value.missing === true;
          if (Array.isArray(media)) {
            missing = media.map(String).indexOf(src) < 0;
          }
          if (missing) {
            push(finding("media:" + slideKey + ":" + role, "media", "error", {
              slideKey: slideKey,
              role: role,
              messageKey: "slides-masters-review-media",
              fallback: "Slide {n}: {role} media “{src}” is missing",
              params: { n: number, role: Q.roleLabel(role), src: src },
              details: { src: src }
            }));
          }
          return;
        }
        if (typeof value.text !== "string") return;
        var box = layout ? boxOf(layout, role) : null;
        if (!box) box = { x: 60, y: 140, w: 840, h: 340 };
        var fit = Q.textFit(value.text, box, value);
        if (!fit.overflow) return;
        push(finding("content-overflow:" + slideKey + ":" + role, "content-overflow", "error", {
          slideKey: slideKey,
          role: role,
          messageKey: "slides-masters-review-content-overflow",
          fallback: "Slide {n}: {role} text needs {needed}px in a {available}px box — split the content or enlarge the box; the font size is unchanged",
          params: {
            n: number, role: Q.roleLabel(role),
            needed: fit.neededHeight, available: fit.availableHeight
          },
          details: fit
        }));
      });
    });
  }

  Q.ignoredKey = function () {
    return IGNORE_STORE + M.deckId();
  };

  Q.ignored = function () {
    var raw = null;
    try { raw = window.localStorage.getItem(Q.ignoredKey()); } catch (e) { raw = null; }
    if (!raw) return {};
    try {
      var parsed = JSON.parse(raw);
      return parsed && typeof parsed === "object" ? parsed : {};
    } catch (e) { return {}; }
  };

  Q.ignore = function (id) {
    var map = Q.ignored();
    if (!id) return map;
    map[String(id)] = true;
    try { window.localStorage.setItem(Q.ignoredKey(), JSON.stringify(map)); } catch (e) { }
    return map;
  };

  Q.clearIgnored = function () {
    try { window.localStorage.removeItem(Q.ignoredKey()); } catch (e) { }
    return {};
  };

  Q.review = function (state, options) {
    state = state || M.init();
    options = options || {};
    var deck = Q.deckSize(options.aspect);
    var ignored = options.ignored || Q.ignored();
    var content = options.content || {};
    var media = options.media;
    var findings = [];
    function push(item) {
      if (has(ignored, item.id)) return;
      findings.push(item);
    }
    collectLayoutFindings(state, deck, push, content, media, options);
    findings.sort(function (a, b) {
      if (a.severity !== b.severity) return a.severity === "error" ? -1 : 1;
      if (a.id < b.id) return -1;
      if (a.id > b.id) return 1;
      return 0;
    });
    return findings;
  };

  Q.summary = function (findings) {
    var rows = Array.isArray(findings) ? findings : [];
    var counts = { total: rows.length, errors: 0, warnings: 0 };
    rows.forEach(function (item) {
      if (item.severity === "error") counts.errors += 1;
      else counts.warnings += 1;
    });
    return counts;
  };

  Q.applySuggestion = function (item) {
    if (!item || !item.fix || item.fix.kind !== "geometry") return false;
    var fix = item.fix;
    if (!fix.layoutId || !fix.role || !fix.geometry) return false;
    M.setPlaceholder(fix.layoutId, fix.role, fix.geometry);
    return true;
  };

  M.review = Q.review;
  M.reviewSummary = Q.summary;
  M.reviewIgnored = Q.ignored;
  M.ignoreReviewFinding = Q.ignore;
  M.clearIgnoredReviews = Q.clearIgnored;
  M.applyReviewSuggestion = Q.applySuggestion;

})(typeof window !== "undefined" ? window : globalThis);
