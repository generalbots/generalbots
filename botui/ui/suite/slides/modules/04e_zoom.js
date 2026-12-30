"use strict";

// #4192 — Fit is the default view of a slide. The scene is scaled once (zoom)
// over the slide's authored page size, and resizing/docking the window or
// changing the sidebar recomputes Fit without touching element transforms.
(function (window) {
  var doc = window.document;
  if (!doc) return;

  var state = { mode: "fit", zoom: 1, bound: false, observer: null, observedHost: null, observedTargets: [], deckKey: null, refitTimer: null };

  function t(key, fallback) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
  }

  function activeCanvas() {
    var sc = window.SlideCanvas;
    if (sc && typeof sc.activeCanvas === "function") {
      var current = sc.activeCanvas();
      if (current) return current;
    }
    return doc.querySelector("#slide-canvas") || doc.querySelector(".sl-canvas");
  }

  function pageDims(canvas) {
    var w = parseFloat(canvas && canvas.dataset && canvas.dataset.pageWidth);
    var h = parseFloat(canvas && canvas.dataset && canvas.dataset.pageHeight);
    if (!(w > 0)) w = parseFloat(canvas && canvas.style && canvas.style.width) || window.SLIDE_W || 960;
    if (!(h > 0)) h = parseFloat(canvas && canvas.style && canvas.style.height) || window.SLIDE_H || 540;
    if (!(w > 0)) w = 960;
    if (!(h > 0)) h = 540;
    return { width: w, height: h };
  }

  function scrollHost(canvas) {
    if (!canvas) return null;
    var host = canvas.closest ? canvas.closest(".sl-canvas-scroll") : null;
    if (host) return host;
    host = canvas.closest ? canvas.closest(".sl-canvas-container") : null;
    return host || canvas.parentElement || null;
  }

  function rectOf(node) {
    if (!node || typeof node.getBoundingClientRect !== "function") return null;
    var rect = node.getBoundingClientRect();
    if (!rect) return null;
    var width = rect.width !== undefined ? rect.width : (rect.right - rect.left);
    var height = rect.height !== undefined ? rect.height : (rect.bottom - rect.top);
    if (!(width > 0) && !(height > 0)) return null;
    return rect;
  }

  function computedStyle(node) {
    if (!node || typeof window.getComputedStyle !== "function") return null;
    try { return window.getComputedStyle(node); } catch (_) { return null; }
  }

  function paddingOf(host) {
    var style = computedStyle(host);
    var fallback = 24;
    function px(value) {
      var parsed = parseFloat(value);
      return isFinite(parsed) ? parsed : fallback;
    }
    if (!style) return { top: fallback, right: fallback, bottom: fallback, left: fallback };
    return {
      top: px(style.paddingTop),
      right: px(style.paddingRight),
      bottom: px(style.paddingBottom),
      left: px(style.paddingLeft)
    };
  }

  // #4186 — a windowed/short Slides body can sit inside a scrollable shell
  // while its fragment carries a tall min-height. Intersect the stage rect
  // with every clipping ancestor and the visible viewport so Fit uses the
  // pixels the user can actually see instead of an off-screen box.
  function visibleBounds(host) {
    var rect = rectOf(host);
    if (!rect) return null;
    var bounds = {
      left: rect.left,
      top: rect.top,
      right: rect.right,
      bottom: rect.bottom
    };
    var vw = window.innerWidth || 0;
    var vh = window.innerHeight || 0;
    if (vw > 0) bounds.right = Math.min(bounds.right, vw);
    if (vh > 0) bounds.bottom = Math.min(bounds.bottom, vh);
    var node = host.parentElement || null;
    while (node && node !== doc.body && node !== doc.documentElement) {
      var style = computedStyle(node);
      var overflow = style
        ? [style.overflow, style.overflowX, style.overflowY].join(" ")
        : "";
      if (/(auto|scroll|hidden|clip)/.test(overflow)) {
        var clip = rectOf(node);
        if (clip) {
          bounds.left = Math.max(bounds.left, clip.left);
          bounds.top = Math.max(bounds.top, clip.top);
          bounds.right = Math.min(bounds.right, clip.right);
          bounds.bottom = Math.min(bounds.bottom, clip.bottom);
        }
      }
      node = node.parentElement || null;
    }
    if (bounds.right <= bounds.left || bounds.bottom <= bounds.top) return null;
    return bounds;
  }

  function availableSpace(canvas) {
    var host = scrollHost(canvas);
    var width = 0;
    var height = 0;
    if (host) {
      var pad = paddingOf(host);
      var bounds = visibleBounds(host);
      if (bounds) {
        width = bounds.right - bounds.left - pad.left - pad.right;
        height = bounds.bottom - bounds.top - pad.top - pad.bottom;
      }
      if (!(width > 0) || !(height > 0)) {
        var fallbackWidth = host.clientWidth || host.offsetWidth || 0;
        var fallbackHeight = host.clientHeight || host.offsetHeight || 0;
        if (!fallbackWidth || !fallbackHeight) {
          var rect = rectOf(host);
          if (rect) {
            fallbackWidth = fallbackWidth || rect.width || 0;
            fallbackHeight = fallbackHeight || rect.height || 0;
          }
        }
        if (fallbackWidth > 0) width = fallbackWidth - pad.left - pad.right;
        if (fallbackHeight > 0) height = fallbackHeight - pad.top - pad.bottom;
      }
    }
    if (!(width > 0)) width = (window.innerWidth || 1024) - 260 - 48;
    if (!(height > 0)) height = Math.max(160, (window.innerHeight || 768) - 180 - 48);
    // A tiny safety inset keeps the last pixel of the fitted corner inside the
    // stage even when borders or fractional zoom rounding are involved.
    return {
      width: Math.max(80, width - 4),
      height: Math.max(60, height - 4)
    };
  }

  function fitScale(canvas) {
    var page = pageDims(canvas);
    var space = availableSpace(canvas);
    return Math.max(0.1, Math.min(space.width / page.width, space.height / page.height, 4));
  }

  function clamp(value, min, max) {
    if (!isFinite(value)) return 1;
    return Math.max(min, Math.min(max, value));
  }

  function updateControls(scale) {
    var pct = doc.getElementById("slZoomPct");
    if (pct) pct.textContent = Math.round(scale * 100) + "%";
    var fit = doc.getElementById("slZoomFitBtn");
    if (fit) {
      fit.setAttribute("aria-pressed", state.mode === "fit" ? "true" : "false");
      fit.classList.toggle("is-active", state.mode === "fit");
    }
  }

  function apply() {
    var canvas = activeCanvas();
    if (!canvas) return state.zoom;
    var page = pageDims(canvas);
    var scale = state.mode === "fit" ? fitScale(canvas) : state.zoom;
    scale = clamp(scale, 0.1, 4);
    if (state.mode !== "fit") state.zoom = scale;
    window.SLIDE_W = page.width;
    window.SLIDE_H = page.height;
    canvas.style.width = page.width + "px";
    canvas.style.height = page.height + "px";
    canvas.style.transform = "none";
    canvas.style.transformOrigin = "top left";
    canvas.style.zoom = String(scale);
    if (window.SlideCanvas) {
      window.SlideCanvas.scale = scale;
      window.SlideCanvas.pageWidth = page.width;
      window.SlideCanvas.pageHeight = page.height;
      window.SlideCanvas.zoomMode = state.mode;
    }
    updateControls(scale);
    return scale;
  }

  function fit() {
    state.mode = "fit";
    return apply();
  }

  function setZoom(value) {
    state.mode = "manual";
    state.zoom = clamp(Number(value), 0.1, 4);
    return apply();
  }

  function actual() {
    return setZoom(1);
  }

  function zoomBy(factor) {
    var canvas = activeCanvas();
    if (!canvas) return 1;
    var current = state.mode === "fit" ? fitScale(canvas) : state.zoom;
    return setZoom(current * Number(factor || 1));
  }

  function deckKeyOf(canvas) {
    var view = canvas && canvas.closest
      ? canvas.closest(".sl-view[data-presentation-id]")
      : null;
    return view && view.getAttribute ? (view.getAttribute("data-presentation-id") || "") : "";
  }

  // #4192 — viewport and sidebar transitions can report an intermediate host
  // size before CSS layout settles. Refit on the next frame and once more
  // after the transition so Fit always ends inside the available space.
  function scheduleApply() {
    if (state.mode !== "fit") return;
    var run = function () { if (state.mode === "fit") apply(); };
    if (typeof window.requestAnimationFrame === "function") window.requestAnimationFrame(run);
    else run();
    if (state.refitTimer !== null) window.clearTimeout(state.refitTimer);
    state.refitTimer = window.setTimeout(function () {
      state.refitTimer = null;
      run();
    }, 160);
  }

  function observe() {
    if (typeof window.ResizeObserver !== "function") return;
    var canvas = activeCanvas();
    var host = scrollHost(canvas);
    if (!host) return;
    var targets = [host];
    var content = host.closest ? host.closest(".slides-content") : null;
    if (content) targets.push(content);
    var app = host.closest ? host.closest(".slides-app, [data-gb-app='slides']") : null;
    if (app) targets.push(app);
    var same = state.observer && state.observedHost === host &&
      state.observedTargets.length === targets.length &&
      state.observedTargets.every(function (node, index) { return node === targets[index]; });
    if (same) return;
    if (state.observer) {
      try { state.observer.disconnect(); } catch (_) { /* already gone */ }
      state.observer = null;
      state.observedHost = null;
      state.observedTargets = [];
    }
    try {
      state.observer = new window.ResizeObserver(function () {
        scheduleApply();
      });
      for (var i = 0; i < targets.length; i += 1) state.observer.observe(targets[i]);
      state.observedHost = host;
      state.observedTargets = targets;
    } catch (_) {
      state.observer = null;
      state.observedHost = null;
      state.observedTargets = [];
    }
  }

  function bindControls() {
    if (state.bound) return;
    state.bound = true;
    var fitBtn = doc.getElementById("slZoomFitBtn");
    var outBtn = doc.getElementById("slZoomOutBtn");
    var inBtn = doc.getElementById("slZoomInBtn");
    var pct = doc.getElementById("slZoomPct");
    if (fitBtn) fitBtn.addEventListener("click", fit);
    if (outBtn) outBtn.addEventListener("click", function () { zoomBy(1 / 1.1); });
    if (inBtn) inBtn.addEventListener("click", function () { zoomBy(1.1); });
    if (pct) {
      pct.addEventListener("click", actual);
      pct.setAttribute("title", t("slides-zoom-reset", "100%"));
      pct.setAttribute("aria-label", t("slides-zoom-level", "Zoom level"));
    }
    window.addEventListener("resize", function () {
      scheduleApply();
    });
    window.addEventListener("orientationchange", function () {
      scheduleApply();
    });
  }

  function bind(canvas) {
    bindControls();
    var current = canvas || activeCanvas();
    if (!current) return state.zoom;
    var host = scrollHost(current);
    if (host && !host.__gbZoomBound) {
      host.__gbZoomBound = true;
      host.addEventListener("wheel", function (event) {
        if (!(event.ctrlKey || event.metaKey)) return;
        event.preventDefault();
        zoomBy(event.deltaY < 0 ? 1.1 : 1 / 1.1);
      }, { passive: false });
    }
    observe();
    // A newly attached deck starts at Fit; moving between slides of the same
    // deck keeps the user's chosen 100%/+/- scale.
    var deckKey = deckKeyOf(current);
    if (state.deckKey !== deckKey) {
      state.deckKey = deckKey;
      state.mode = "fit";
    }
    return apply();
  }

  doc.addEventListener("keydown", function (event) {
    if (!(event.ctrlKey || event.metaKey) || event.altKey) return;
    var target = event.target;
    if (target && (target.isContentEditable || (target.closest &&
        target.closest("input,textarea,select,[contenteditable='true']")))) return;
    if (event.key === "0") {
      event.preventDefault();
      fit();
    } else if (event.key === "=" || event.key === "+") {
      event.preventDefault();
      zoomBy(1.1);
    } else if (event.key === "-") {
      event.preventDefault();
      zoomBy(1 / 1.1);
    }
  });

  window.GBSlidesZoom = {
    state: state,
    bind: bind,
    apply: apply,
    fit: fit,
    actual: actual,
    setZoom: setZoom,
    zoomBy: zoomBy,
    pageDims: pageDims,
    availableSpace: availableSpace,
    visibleBounds: visibleBounds,
    fitScale: fitScale,
    scale: function () { return state.mode === "fit" ? fitScale(activeCanvas()) : state.zoom; }
  };

  if (doc.readyState === "loading") {
    doc.addEventListener("DOMContentLoaded", function () { bindControls(); bind(); });
  } else {
    bindControls();
    bind();
  }
})(window);
