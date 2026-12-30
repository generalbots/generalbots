"use strict";

// #4192 — Fit is the default view of a slide. The scene is scaled once (zoom)
// over the slide's authored page size, and resizing/docking the window or
// changing the sidebar recomputes Fit without touching element transforms.
(function (window) {
  var doc = window.document;
  if (!doc) return;

  var state = { mode: "fit", zoom: 1, bound: false, observer: null, observedHost: null, deckKey: null, refitTimer: null };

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

  function availableSpace(canvas) {
    var host = scrollHost(canvas);
    var width = 0;
    var height = 0;
    if (host) {
      width = host.clientWidth || host.offsetWidth || 0;
      height = host.clientHeight || host.offsetHeight || 0;
      if ((!width || !height) && typeof host.getBoundingClientRect === "function") {
        var rect = host.getBoundingClientRect();
        width = width || rect.width || 0;
        height = height || rect.height || 0;
      }
    }
    if (!width) width = (window.innerWidth || 1024) - 260;
    if (!height) height = Math.max(240, (window.innerHeight || 768) - 180);
    // Chrome, padding and scrollbars: keep a margin so the last corner never
    // clips at Fit.
    var pad = 48;
    return {
      width: Math.max(120, width - pad),
      height: Math.max(90, height - pad)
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
    if (state.observer && state.observedHost === host) return;
    if (state.observer) {
      try { state.observer.disconnect(); } catch (_) { /* already gone */ }
      state.observer = null;
      state.observedHost = null;
    }
    try {
      state.observer = new window.ResizeObserver(function () {
        scheduleApply();
      });
      state.observer.observe(host);
      state.observedHost = host;
    } catch (_) {
      state.observer = null;
      state.observedHost = null;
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
