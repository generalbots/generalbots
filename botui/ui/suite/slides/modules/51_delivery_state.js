"use strict";
(function (window) {
  var D = (window.GBSlidesDelivery = window.GBSlidesDelivery || {});
  var slideWaiters = [];

  D.tr = function (key, fallback, params) {
    var text = typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
    if (text === undefined || text === null) text = fallback === undefined || fallback === null ? key : fallback;
    if (params && typeof text === "string") {
      Object.keys(params).forEach(function (name) {
        var value = String(params[name]);
        text = String(text).split("{" + name + "}").join(value)
          .split("{ $" + name + " }").join(value)
          .split("{$" + name + "}").join(value);
      });
    }
    return text;
  };
  D.escapeHtml = function (value) {
    return String(value === null || value === undefined ? "" : value)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  };
  D.uid = function (prefix) {
    return (prefix || "delivery") + "_" + Date.now().toString(36) + "_" +
      Math.random().toString(36).slice(2, 7);
  };

  D.deck = function () {
    return (typeof window.getSlidesPresentationId === "function" &&
      window.getSlidesPresentationId()) || window.__SLIDES_PRESENTATION_ID || "current";
  };
  D.storeKey = function () { return "slides-delivery:" + D.deck(); };
  D.revision = function () {
    var raw = window.__SLIDES_REVISION__;
    if (raw === undefined || raw === null || raw === "") raw = window.__SLIDES_DECK_REVISION__;
    if (raw === undefined || raw === null || raw === "") raw = "draft";
    return String(raw);
  };
  D.deckVersion = function () { return D.deck() + ":" + D.revision(); };
  D.authHeaders = function (json) {
    var headers = {};
    if (json) headers["Content-Type"] = "application/json";
    try {
      if (window.GBShared && window.GBShared.auth && typeof window.GBShared.auth.headers === "function") {
        headers = window.GBShared.auth.headers(headers) || headers;
      } else if (window.GBSidebarConvos && typeof window.GBSidebarConvos.authHeaders === "function") {
        headers = Object.assign(headers, window.GBSidebarConvos.authHeaders());
      }
    } catch (error) { /* fall back to same-origin cookies */ }
    // #4202 — cookie-only sessions still need the double-submit CSRF token for
    // Notes writes, matching the other Slides write paths. Never overwrite a
    // token an auth helper already supplied.
    if (!headers["X-CSRF-Token"] && !headers["x-csrf-token"]) {
      try {
        var cookie = String((window.document && window.document.cookie) ||
          (typeof document !== "undefined" && document.cookie) || "");
        var match = cookie.match(/(?:^|;\s*)csrf_token=([^;]+)/);
        if (match) headers["X-CSRF-Token"] = decodeURIComponent(match[1]);
      } catch (error) { /* no cookie access */ }
    }
    return headers;
  };
  D.reducedMotion = function () {
    try {
      var A = window.SlidesAnimation;
      if (A && typeof A.reduced === "function" && A.reduced()) return true;
      if (typeof window.matchMedia === "function") {
        var mq = window.matchMedia("(prefers-reduced-motion: reduce)");
        if (mq && mq.matches) return true;
      }
    } catch (error) { /* no motion query */ }
    return false;
  };

  function blank() {
    return {
      shows: [],
      sections: [],
      notes: {},
      captions: { on: false, style: { color: "", background: "", size: 20 } },
      rehearsal: { targets: {}, actual: {}, targetKeys: {}, actualKeys: {}, appliedAt: 0 },
      handouts: { perPage: 4 },
      recording: { active: false, startedAt: 0, duration: 0 }
    };
  }
  D.blank = blank;

  D.load = function () {
    var fresh = blank();
    try {
      var raw = window.localStorage.getItem(D.storeKey());
      var stored = raw ? JSON.parse(raw) : null;
      if (!stored || typeof stored !== "object") return fresh;
      // Preserve fields this build does not understand (for example original
      // timing data written by a newer/imported deck) instead of dropping them
      // on the next local save.
      Object.keys(stored).forEach(function (key) {
        if (key === "__proto__" || key === "constructor" || key === "prototype") return;
        if (!(key in fresh)) fresh[key] = stored[key];
      });
      ["shows", "sections"].forEach(function (field) {
        if (Array.isArray(stored[field])) fresh[field] = stored[field];
      });
      if (stored.notes && typeof stored.notes === "object") fresh.notes = stored.notes;
      if (stored.captions && typeof stored.captions === "object") {
        fresh.captions.on = !!stored.captions.on;
        if (stored.captions.style && typeof stored.captions.style === "object") {
          fresh.captions.style = Object.assign(fresh.captions.style, stored.captions.style);
        }
      }
      if (stored.rehearsal && typeof stored.rehearsal === "object") {
        ["targets", "actual", "targetKeys", "actualKeys"].forEach(function (field) {
          if (stored.rehearsal[field] && typeof stored.rehearsal[field] === "object") {
            fresh.rehearsal[field] = stored.rehearsal[field];
          }
        });
        if (Object.prototype.hasOwnProperty.call(stored.rehearsal, "appliedAt")) {
          fresh.rehearsal.appliedAt = Number(stored.rehearsal.appliedAt) || 0;
        }
      }
      if (stored.handouts && typeof stored.handouts === "object") {
        fresh.handouts.perPage = Number(stored.handouts.perPage) || 4;
      }
      if (stored.recording && typeof stored.recording === "object") {
        fresh.recording.active = !!stored.recording.active;
        fresh.recording.startedAt = Number(stored.recording.startedAt) || 0;
        if (Object.prototype.hasOwnProperty.call(stored.recording, "duration")) {
          fresh.recording.duration = Number(stored.recording.duration) || 0;
        }
      }
      return fresh;
    } catch (error) {
      return fresh;
    }
  };
  D.save = function (data) {
    try {
      window.localStorage.setItem(D.storeKey(), JSON.stringify(data || blank()));
      return true;
    } catch (error) {
      return false;
    }
  };
  D.patch = function (mutator) {
    var data = D.load();
    var result = mutator(data);
    D.save(data);
    return result;
  };

  D.status = function (key, fallback, params) {
    var text = D.tr(key, fallback, params);
    var host = document.getElementById("slides-tools-status");
    if (host) host.textContent = text;
    return text;
  };

  function attr(node, name) {
    return node && typeof node.getAttribute === "function" ? node.getAttribute(name) : null;
  }
  function railHost() { return document.getElementById("sidebar-thumbs") || null; }
  function railNodes() {
    if (window.GBSlidesThumbWindow && typeof window.GBSlidesThumbWindow.railNodes === "function") {
      var rail = window.GBSlidesThumbWindow.railNodes();
      if (rail && rail.length) return Array.prototype.slice.call(rail);
    }
    var host = railHost();
    if (host && host.querySelectorAll) {
      var list = host.querySelectorAll(".sl-thumb");
      if (list && list.length) return Array.prototype.slice.call(list);
    }
    return Array.prototype.slice.call(document.querySelectorAll(".sl-thumb"));
  }
  function railTotal() {
    var host = railHost();
    if (!host) return 0;
    var W = window.GBSlidesThumbWindow;
    if (W && typeof W.stateOf === "function") {
      var state = W.stateOf(host);
      if (state && state.records && state.records.length) return state.records.length;
    }
    var raw = attr(host, "data-window-total") || attr(host, "data-thumb-total");
    if (!raw && host.querySelector) {
      var rail = host.querySelector(".sl-thumb-rail[data-thumb-total]");
      raw = attr(rail, "data-thumb-total");
    }
    if (!raw) {
      var nodes = railNodes();
      var first = nodes[0];
      raw = attr(first, "data-thumb-total");
      if (!raw && first && first.querySelector) {
        var railNode = first.parentNode && first.parentNode.getAttribute
          ? first.parentNode : null;
        raw = attr(railNode, "data-thumb-total");
      }
    }
    var total = parseInt(raw, 10);
    return isFinite(total) && total > 0 ? total : 0;
  }
  function nodeAttached(node) {
    if (!node) return false;
    if (typeof node.isConnected === "boolean") return node.isConnected;
    var host = railHost();
    if (host && typeof host.contains === "function") {
      try { return host.contains(node); } catch (error) { /* detached probe */ }
    }
    var cursor = node;
    while (cursor) {
      if (cursor === document.body || cursor === document.documentElement) return true;
      cursor = cursor.parentNode;
    }
    return false;
  }
  function mountRailThumb(index) {
    var host = railHost();
    var W = window.GBSlidesThumbWindow;
    if (!host || !W || typeof W.stateOf !== "function" ||
        typeof W.scrollToIndex !== "function") return null;
    var state = W.stateOf(host);
    if (!state || !state.active) return null;
    try {
      W.scrollToIndex(host, index);
    } catch (error) { return null; }
    return thumbFor(index);
  }
  function thumbFor(index) {
    var host = railHost();
    var W = window.GBSlidesThumbWindow;
    if (W && typeof W.stateOf === "function") {
      var state = W.stateOf(host);
      if (state && state.records && state.records[index] && state.records[index].node) {
        return state.records[index].node;
      }
    }
    var list = railNodes();
    for (var i = 0; i < list.length; i += 1) {
      var node = list[i];
      var rawIndex = attr(node, "data-index");
      var rawSlide = attr(node, "data-slide");
      var parsed = rawIndex !== null && rawIndex !== "" ? parseInt(rawIndex, 10) : parseInt(rawSlide, 10);
      if (isFinite(parsed) && parsed === index) return node;
    }
    return null;
  }
  function pageFrom(node, fallbackNode) {
    var source = node || fallbackNode;
    var w = parseFloat(attr(source, "data-page-width"));
    var h = parseFloat(attr(source, "data-page-height"));
    if ((!(w > 0) || !(h > 0)) && source && source.dataset) {
      w = parseFloat(source.dataset.pageWidth) || w;
      h = parseFloat(source.dataset.pageHeight) || h;
    }
    return { width: w > 0 ? w : 0, height: h > 0 ? h : 0 };
  }
  function dimsFor(index, thumb) {
    var node = thumb || (index === D.currentSlide() ? document.getElementById("slide-canvas") : null);
    var page = pageFrom(node);
    if (!(page.width > 0) || !(page.height > 0)) {
      var any = railNodes()[0];
      page = pageFrom(any);
    }
    if (!(page.width > 0) || !(page.height > 0)) page = pageFrom(document.getElementById("slide-canvas"));
    if (!(page.width > 0)) page.width = Number(window.SLIDE_W) || 960;
    if (!(page.height > 0)) page.height = Number(window.SLIDE_H) || 540;
    return page;
  }

  D.slideCount = function () {
    var total = railTotal();
    var nodes = railNodes();
    if (!total) total = nodes.length;
    return Math.max(1, total || 1);
  };
  D.slideKey = function (target) {
    if (target && typeof target === "object") {
      if (target.key) return String(target.key);
      target = target.index;
    }
    var index = typeof target === "number" ? Math.floor(target) : parseInt(target, 10);
    if (!isFinite(index)) return "";
    var thumb = thumbFor(index);
    var key = attr(thumb, "data-thumb-key") || attr(thumb, "data-slide-key");
    if (key) return String(key);
    var canvas = document.getElementById("slide-canvas");
    if (parseInt(attr(canvas, "data-slide-id"), 10) === index) {
      var canvasKey = attr(canvas, "data-slide-key");
      if (canvasKey) return String(canvasKey);
    }
    return "s:" + index;
  };
  D.slideIndex = function (target) {
    if (target === null || target === undefined || target === "") return -1;
    if (typeof target === "object") return D.slideIndex(target.key || target.index);
    if (typeof target === "number") {
      var n = Math.floor(target);
      return isFinite(n) && n >= 0 && n < D.slideCount() ? n : -1;
    }
    var key = String(target);
    var list = railNodes();
    for (var i = 0; i < list.length; i += 1) {
      var node = list[i];
      var stable = attr(node, "data-thumb-key") || attr(node, "data-slide-key");
      if (stable && String(stable) === key) {
        var raw = attr(node, "data-index") || attr(node, "data-slide");
        var parsed = parseInt(raw, 10);
        return isFinite(parsed) ? parsed : i;
      }
    }
    var canvas = document.getElementById("slide-canvas");
    if (canvas && attr(canvas, "data-slide-key") === key) return D.currentSlide();
    var fallback = /^s:(\d+)$/.exec(key);
    if (fallback) return D.slideIndex(parseInt(fallback[1], 10));
    if (/^\d+$/.test(key)) return D.slideIndex(parseInt(key, 10));
    return -1;
  };
  D.slideInfo = function (target) {
    var index = typeof target === "number" ? D.slideIndex(target) : D.slideIndex(target);
    if (index < 0 || index >= D.slideCount()) return null;
    var thumb = thumbFor(index);
    var page = dimsFor(index, thumb);
    return {
      index: index,
      key: D.slideKey(index),
      deck: D.deck(),
      revision: D.revision(),
      count: D.slideCount(),
      thumb: thumb,
      pageWidth: page.width,
      pageHeight: page.height
    };
  };
  D.resolveSlide = function (target) {
    if (target === null || target === undefined || target === "") return null;
    if (typeof target === "object" && target.index === undefined && target.key === undefined) return null;
    return D.slideInfo(target);
  };
  D.currentSlide = function () {
    var canvas = document.getElementById("slide-canvas");
    var raw = canvas && (canvas.getAttribute("data-slide-id") || canvas.dataset.slideId);
    var index = parseInt(raw, 10);
    return isFinite(index) ? index : 0;
  };
  D.currentSlideKey = function () {
    var canvas = document.getElementById("slide-canvas");
    var explicit = attr(canvas, "data-slide-key");
    return explicit ? String(explicit) : D.slideKey(D.currentSlide());
  };
  D.currentInfo = function () { return D.slideInfo(D.currentSlide()); };
  D.jump = function (target) {
    var info = D.resolveSlide(target);
    var count = D.slideCount();
    var index = info ? info.index : (typeof target === "number" ? target : NaN);
    if (!isFinite(index)) return false;
    var resolved = Math.max(0, Math.min(count - 1, index));
    var thumbs = railNodes();
    var thumb = thumbFor(resolved) || thumbs[resolved];
    // A virtualized rail keeps every record in memory but only mounts the
    // visible slice. Clicking a detached thumb is a no-op because the
    // delegated listener lives on the host, so scroll the target into the
    // mounted window before clicking it.
    if (!thumb || !nodeAttached(thumb)) thumb = mountRailThumb(resolved) || thumb;
    if (thumb && nodeAttached(thumb) && typeof thumb.click === "function") {
      if (typeof thumb.scrollIntoView === "function") {
        try { thumb.scrollIntoView({ block: "nearest" }); } catch (error) { /* detached */ }
      }
      thumb.click();
      return true;
    }
    if (thumb && typeof window.gbSlidesNavigateThumb === "function") {
      window.gbSlidesNavigateThumb(thumb);
      return true;
    }
    if (window.GBSlidesOutline && typeof window.GBSlidesOutline.jump === "function") {
      window.GBSlidesOutline.jump(resolved);
      return true;
    }
    if (typeof window.refreshSlideView === "function") {
      window.refreshSlideView(resolved);
      return true;
    }
    return false;
  };

  function keyForTarget(target) {
    var info = D.resolveSlide(target);
    if (info) return info.key;
    if (target && typeof target === "object") {
      if (target.key) return String(target.key);
      if (target.index !== undefined && target.index !== null && target.index !== "") {
        var fromIndex = D.slideKey(target.index);
        if (fromIndex) return fromIndex;
      }
    }
    return String(target === undefined || target === null ? "" : target);
  }
  D.noteKey = function (target) {
    return keyForTarget(target);
  };
  D.noteFor = function (target) {
    var data = D.load();
    var info = D.resolveSlide(target);
    var key = keyForTarget(target);
    if (typeof data.notes[key] === "string") return data.notes[key];
    if (info && typeof data.notes[String(info.index)] === "string") return data.notes[String(info.index)];
    if (target && typeof target === "object" && target.index !== undefined &&
        typeof data.notes[String(target.index)] === "string") return data.notes[String(target.index)];
    if (typeof data.notes[String(target)] === "string") return data.notes[String(target)];
    return null;
  };
  D.saveNote = function (target, text) {
    var info = D.resolveSlide(target);
    var key = keyForTarget(target);
    D.patch(function (data) {
      data.notes[key] = String(text === undefined || text === null ? "" : text);
      if (info && String(info.index) !== key) delete data.notes[String(info.index)];
      else if (target && typeof target === "object" && target.index !== undefined &&
          String(target.index) !== key) delete data.notes[String(target.index)];
    });
    return key;
  };
  // Wait until the editor's live canvas is showing the requested stable slide
  // for the same deck revision. A mismatching or stale response resolves null
  // so callers keep the last good slide instead of committing a wrong index.
  D.notifySlideChanged = function () {
    for (var i = slideWaiters.length - 1; i >= 0; i -= 1) {
      slideWaiters[i].check();
    }
  };
  D.waitForSlide = function (target, options) {
    options = options || {};
    var expected = D.resolveSlide(target);
    var startDeck = D.deck();
    var startRevision = options.revision === undefined ? D.revision() : String(options.revision);
    var strictRevision = options.strictRevision === true;
    var timeout = options.timeout === undefined ? 1500 : Number(options.timeout);
    function cancelled() {
      if (options.isCancelled && options.isCancelled()) return true;
      if (options.token !== undefined && options.currentToken &&
          String(options.currentToken()) !== String(options.token)) return true;
      return false;
    }
    function match() {
      if (cancelled()) return { done: true, value: null };
      if (D.deck() !== startDeck) return { done: true, value: null };
      if (strictRevision && D.revision() !== startRevision) return { done: true, value: null };
      var canvas = document.getElementById("slide-canvas");
      if (!canvas || !canvas.getAttribute) return { done: false };
      var raw = canvas.getAttribute("data-slide-id");
      if (raw === null || raw === undefined || String(raw).trim() === "") return { done: false };
      var current = parseInt(raw, 10);
      if (!isFinite(current) || current < 0) return { done: false };
      if (expected) {
        if (current !== expected.index) return { done: false };
        var currentKey = canvas.getAttribute("data-slide-key") || D.slideKey(current);
        if (expected.key && currentKey && String(currentKey) !== String(expected.key) &&
            D.slideKey(current) !== expected.key) return { done: false };
        return { done: true, value: D.slideInfo(current) };
      }
      var wantedKey = typeof target === "string" ? target : (target && target.key);
      if (wantedKey && String(D.slideKey(current)) !== String(wantedKey) &&
          attr(canvas, "data-slide-key") !== wantedKey) return { done: false };
      return { done: true, value: D.slideInfo(current) };
    }
    var first = match();
    if (first.done) return Promise.resolve(first.value);
    return new Promise(function (resolve) {
      var finished = false;
      var timer = null;
      var observer = null;
      var waiter = {};
      function finish(value) {
        if (finished) return;
        finished = true;
        var at = slideWaiters.indexOf(waiter);
        if (at >= 0) slideWaiters.splice(at, 1);
        if (timer !== null && typeof window.clearTimeout === "function") window.clearTimeout(timer);
        if (observer && typeof observer.disconnect === "function") observer.disconnect();
        resolve(value);
      }
      waiter.check = function () {
        var result = match();
        if (result.done) { finish(result.value); return true; }
        return false;
      };
      slideWaiters.push(waiter);
      if (typeof window.MutationObserver === "function" && document.documentElement) {
        try {
          observer = new window.MutationObserver(function () { D.notifySlideChanged(); });
          observer.observe(document.documentElement, {
            attributes: true,
            attributeFilter: ["data-slide-id", "data-slide-key"],
            childList: true,
            subtree: true
          });
        } catch (error) { observer = null; }
      }
      if (timeout > 0 && typeof window.setTimeout === "function") {
        timer = window.setTimeout(function () {
          if (!waiter.check()) finish(null);
        }, timeout);
      }
    });
  };
})(window);
