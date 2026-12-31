"use strict";
(function (window) {
  var D = window.GBSlidesDelivery;
  var active = null;
  var sceneCache = {};
  var preloads = {};

  function attr(node, name) {
    return node && typeof node.getAttribute === "function" ? node.getAttribute(name) : null;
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
  function cleanRoot(node) {
    if (!node || typeof node.cloneNode !== "function") return null;
    var clone = node.cloneNode(true);
    var bad = /(^|\s)(sl-handles-container|sl-handle|sl-rotator|sl-notes|sl-speaker-notes|sl-ruler|sl-save-badge|sl-collab|sl-cursor|sl-selection|sl-selection-layer|sl-presence|sl-thumb-num|sl-thumb-actions|sl-thumb-controls|sd-local-note|sd-recording-indicator|sd-caption-overlay|sd-presenter-dock|gb-office-save|is-selected|selected)($|\s)/;
    var dropTags = { BUTTON: 1, INPUT: 1, SELECT: 1, TEXTAREA: 1, SCRIPT: 1, STYLE: 1 };
    var selector = "button,input,select,textarea,script,style,.sl-handles-container,.sl-handle,.sl-rotator," +
      ".sl-notes,.sl-speaker-notes,.sl-ruler,.sl-save-badge,.sl-collab,.sl-cursor,.sl-selection," +
      ".sl-selection-layer,.sl-presence,.sl-thumb-num,.sl-thumb-actions,.sl-thumb-controls," +
      ".sd-local-note,.sd-recording-indicator,.sd-caption-overlay,.sd-presenter-dock," +
      ".gb-office-save,[data-notes],[data-editor-only],[data-editor-control],[data-collab-notice],[contenteditable='true']";
    function scrub(el) {
      if (!el || el.nodeType !== 1) return;
      var tag = String(el.tagName || "").toUpperCase();
      var cls = String(el.className || "");
      if (dropTags[tag] || bad.test(cls) ||
          (el.hasAttribute && (el.hasAttribute("data-notes") || el.hasAttribute("data-editor-only") ||
            el.hasAttribute("data-collab-notice")))) {
        if (el.parentNode && el.parentNode.removeChild) el.parentNode.removeChild(el);
        return;
      }
      ["id", "contenteditable", "tabindex", "draggable", "spellcheck"].forEach(function (name) {
        if (el.removeAttribute) el.removeAttribute(name);
      });
      if (el.style) { el.style.outline = "none"; el.style.cursor = ""; }
      if (typeof el.className === "string") {
        el.className = el.className.replace(/\b(?:is-selected|sl-selected|active)\b/g, "").trim();
      }
      var children = el.childNodes ? Array.prototype.slice.call(el.childNodes) : (el.children || []).slice();
      children.forEach(scrub);
    }
    if (typeof clone.querySelectorAll === "function") {
      Array.prototype.slice.call(clone.querySelectorAll(selector)).forEach(function (el) {
        if (el.parentNode && el.parentNode.removeChild) el.parentNode.removeChild(el);
      });
    }
    scrub(clone);
    return clone;
  }
  function sceneBucket() {
    var id = D.deckVersion();
    if (!sceneCache[id]) sceneCache[id] = {};
    return sceneCache[id];
  }
  D.cacheScene = function (target, node, dims) {
    var info = D.resolveSlide(target);
    if (!info || !node) return false;
    var cleaned = cleanRoot(node);
    if (!cleaned) return false;
    var page = dims || pageFrom(node) || { width: info.pageWidth, height: info.pageHeight };
    if (!(page.width > 0)) page.width = info.pageWidth;
    if (!(page.height > 0)) page.height = info.pageHeight;
    sceneBucket()[info.key] = { node: cleaned, width: page.width, height: page.height };
    return true;
  };
  function liveSource(info) {
    if (!info) return null;
    var canvas = document.getElementById("slide-canvas");
    if (canvas && info.index === D.currentSlide()) {
      var canvasKey = attr(canvas, "data-slide-key");
      if (!canvasKey || !info.key || String(canvasKey) === String(info.key)) return canvas;
    }
    if (info.thumb && info.thumb.querySelector) {
      var preview = info.thumb.querySelector(".sl-thumb-preview");
      var scene = preview && preview.querySelector ? preview.querySelector(".sl-scene") : null;
      if (scene) return scene;
      if (preview) return preview;
      return info.thumb.querySelector(".sl-scene") || info.thumb;
    }
    return info.thumb || null;
  }
  D.sceneFor = function (target) {
    var info = D.resolveSlide(target);
    if (!info) return null;
    var cached = sceneBucket()[info.key];
    if (cached && cached.node) {
      return { node: cached.node, width: cached.width, height: cached.height, info: info };
    }
    var node = liveSource(info);
    if (!node) return null;
    var cleaned = cleanRoot(node);
    if (!cleaned) return null;
    var page = pageFrom(info.thumb || node);
    if (!(page.width > 0)) page.width = info.pageWidth;
    if (!(page.height > 0)) page.height = info.pageHeight;
    return { node: cleaned, width: page.width, height: page.height, info: info };
  };
  D.preloadScene = function (target, callback) {
    var info = D.resolveSlide(target);
    var done = typeof callback === "function" ? callback : function () {};
    if (!info) { done(false); return false; }
    var source = liveSource(info);
    if (sceneBucket()[info.key] || source) {
      var cached = D.cacheScene(info, source, pageFrom(info.thumb || source));
      done(cached);
      return cached;
    }
    if (typeof window.fetch !== "function" || !info.deck || info.deck === "current" || info.deck === "new") {
      done(false);
      return false;
    }
    var url = "/suite/slides/fragments/slide-thumbnails?id=" + encodeURIComponent(info.deck) +
      "&index=" + encodeURIComponent(info.index);
    if (preloads[url]) return false;
    var deck = info.deck;
    var rev = D.revision();
    preloads[url] = true;
    var request;
    try {
      request = window.fetch(url, { credentials: "same-origin" });
    } catch (error) {
      delete preloads[url];
      done(false);
      return false;
    }
    Promise.resolve(request).then(function (response) {
      if (!response || response.ok !== true) throw new Error("preload failed");
      return response.text();
    }).then(function (html) {
      if (D.deck() !== deck || D.revision() !== rev) throw new Error("stale preload");
      var temp = document.createElement("div");
      temp.innerHTML = String(html || "");
      var scene = temp.querySelector && temp.querySelector(".sl-scene");
      if (!scene) throw new Error("scene missing");
      var page = pageFrom(scene, temp.querySelector && temp.querySelector(".sl-thumb"));
      var stored = D.cacheScene(info, scene,
        page.width > 0 ? page : { width: info.pageWidth, height: info.pageHeight });
      if (!stored) throw new Error("scene could not be cached");
      done(true);
    }).catch(function () { done(false); }).then(function () { delete preloads[url]; });
    return true;
  };
  function hostContentSize(host) {
    var box = host && typeof host.getBoundingClientRect === "function"
      ? host.getBoundingClientRect() : null;
    var bw = (box && box.width) || (host && host.clientWidth) || 0;
    var bh = (box && box.height) || (host && host.clientHeight) || 0;
    var style = null;
    try {
      if (typeof window.getComputedStyle === "function") style = window.getComputedStyle(host);
    } catch (error) { style = null; }
    if (style) {
      var pl = parseFloat(style.paddingLeft) || 0;
      var pr = parseFloat(style.paddingRight) || 0;
      var pt = parseFloat(style.paddingTop) || 0;
      var pb = parseFloat(style.paddingBottom) || 0;
      bw = Math.max(0, bw - pl - pr);
      bh = Math.max(0, bh - pt - pb);
    }
    return { width: bw, height: bh };
  }

  var fitHosts = [];
  var fitWindowBound = false;
  function refitHost(host) {
    var state = host && host.__gbFit;
    if (!state || !state.info) return;
    if (host.isConnected === false) {
      if (state.observer) {
        try { state.observer.disconnect(); } catch (_) { /* already gone */ }
        state.observer = null;
      }
      return;
    }
    var box = hostContentSize(host);
    if (Math.abs(box.width - state.width) < 0.5 &&
        Math.abs(box.height - state.height) < 0.5) return;
    state.width = box.width;
    state.height = box.height;
    paintScene(host, state.info, state.options);
  }
  function watchHostFit(host, info, options) {
    var state = host.__gbFit || (host.__gbFit = {});
    state.info = info;
    state.options = options;
    var box = hostContentSize(host);
    state.width = box.width;
    state.height = box.height;
    if (!state.observed) {
      state.observed = true;
      fitHosts.push(host);
      if (typeof window.ResizeObserver === "function") {
        try {
          state.observer = new window.ResizeObserver(function () { refitHost(host); });
          state.observer.observe(host);
        } catch (_) { state.observer = null; }
      }
    }
    if (!fitWindowBound && typeof window.addEventListener === "function") {
      fitWindowBound = true;
      window.addEventListener("resize", function () {
        fitHosts = fitHosts.filter(function (node) {
          return node && node.isConnected !== false;
        });
        for (var i = 0; i < fitHosts.length; i += 1) refitHost(fitHosts[i]);
      });
    }
  }
  function paintScene(host, info, options) {
    options = options || {};
    var source = D.sceneFor(info);
    if (!source) return false;
    var doc = document;
    var pageW = Number(options.width) || source.width || info.pageWidth;
    var pageH = Number(options.height) || source.height || info.pageHeight;
    var cleaned = cleanRoot(source.node);
    if (!cleaned) return false;
    var viewport = doc.createElement("div");
    viewport.className = "sd-scene-viewport";
    viewport.setAttribute("data-slide-key", info.key);
    viewport.setAttribute("data-slide-index", String(info.index));
    viewport.setAttribute("data-page-width", String(pageW));
    viewport.setAttribute("data-page-height", String(pageH));
    viewport.style.position = "relative";
    viewport.style.maxWidth = "100%";
    viewport.style.maxHeight = "100%";
    viewport.style.aspectRatio = pageW + " / " + pageH;
    viewport.style.overflow = "hidden";
    viewport.style.pointerEvents = "none";
    var stage = doc.createElement("div");
    stage.className = "sd-scene-stage";
    stage.setAttribute("aria-hidden", "true");
    stage.style.position = "absolute";
    stage.style.left = "0";
    stage.style.top = "0";
    stage.style.width = pageW + "px";
    stage.style.height = pageH + "px";
    stage.style.transformOrigin = "top left";
    stage.style.pointerEvents = "none";
    var hostBox = hostContentSize(host);
    var bw = hostBox.width;
    var bh = hostBox.height;
    var scale = bw > 0 && bh > 0 ? Math.min(bw / pageW, bh / pageH) : 1;
    if (!isFinite(scale) || scale <= 0) scale = 1;
    viewport.style.width = (pageW * scale) + "px";
    viewport.style.height = (pageH * scale) + "px";
    stage.style.transform = "scale(" + scale + ")";
    cleaned.className = "sl-scene sd-shared-scene";
    cleaned.setAttribute("aria-hidden", "true");
    cleaned.style.position = "absolute";
    cleaned.style.left = "0";
    cleaned.style.top = "0";
    cleaned.style.width = pageW + "px";
    cleaned.style.height = pageH + "px";
    cleaned.style.transform = "none";
    cleaned.style.transformOrigin = "top left";
    cleaned.style.pointerEvents = "none";
    cleaned.style.userSelect = "none";
    if (D.reducedMotion()) {
      cleaned.style.transition = "none";
      cleaned.style.animation = "none";
      viewport.className += " sd-reduced-motion";
    }
    stage.appendChild(cleaned);
    viewport.appendChild(stage);
    host.textContent = "";
    host.appendChild(viewport);
    if (D.captions && D.captions.renderMedia && host.classList && host.classList.contains("sd-audience-output")) {
      D.captions.renderMedia(cleaned, info);
    }
    if (host.setAttribute) {
      host.setAttribute("data-slide-key", info.key);
      host.setAttribute("data-slide-index", String(info.index));
      host.setAttribute("data-page-width", String(pageW));
      host.setAttribute("data-page-height", String(pageH));
      host.setAttribute("data-scene-revision", info.revision);
    }
    return true;
  }
  D.renderScene = function (host, target, options) {
    if (!host) return false;
    options = options || {};
    var info = options.info || D.resolveSlide(target);
    if (!info) return false;
    if (!paintScene(host, info, options)) return false;
    watchHostFit(host, info, options);
    return true;
  };

  function list() { return D.load().shows; }
  function find(id) {
    var all = list();
    for (var i = 0; i < all.length; i += 1) {
      if (all[i].id === id) return all[i];
    }
    return null;
  }
  function isActive() { return !!active; }

  function parseOrder(text, slideCount) {
    var parts = String(text === undefined || text === null ? "" : text)
      .split(/[\s,;]+/).filter(function (part) { return part.length > 0; });
    var order = [];
    var count = Math.max(0, Number(slideCount) || 0);
    for (var i = 0; i < parts.length; i += 1) {
      if (!/^\d+$/.test(parts[i])) return { order: [], invalid: true };
      var number = parseInt(parts[i], 10);
      if (!isFinite(number) || number < 1 || number > count) return { order: [], invalid: true };
      var index = number - 1;
      if (order.indexOf(index) !== -1) return { order: [], invalid: true };
      order.push(index);
    }
    return { order: order, invalid: order.length === 0 };
  }

  function resolvedOrder(show) {
    if (!show || !show.orderKeys || typeof D.slideIndex !== "function") return show ? show.order.slice() : [];
    var mapped = [];
    for (var i = 0; i < show.orderKeys.length; i += 1) {
      var index = D.slideIndex(show.orderKeys[i]);
      if (index < 0) return show.order.slice();
      mapped.push(index);
    }
    return mapped.length ? mapped : show.order.slice();
  }
  function create(name, order) {
    var orderKeys = order.map(function (index) {
      return typeof D.slideKey === "function" ? D.slideKey(index) : "";
    });
    var show = { id: D.uid("show"), name: name, order: order.slice(), orderKeys: orderKeys };
    D.patch(function (data) { data.shows.push(show); });
    return show;
  }
  function remove(id) {
    D.patch(function (data) {
      data.shows = data.shows.filter(function (show) { return show.id !== id; });
    });
    if (active && active.id === id) active = null;
  }

  function start(id) {
    var show = find(id);
    if (!show || !show.order.length) return null;
    var order = resolvedOrder(show);
    active = {
      id: show.id,
      name: show.name,
      order: order,
      orderKeys: (show.orderKeys || []).slice(),
      returnTo: D.currentSlide(),
      returnToKey: typeof D.slideKey === "function" ? D.slideKey(D.currentSlide()) : ""
    };
    D.jump(active.order[0]);
    D.status("slides-delivery-shows-started", "Playing custom show { $name }", { name: show.name });
    if (D.console) D.console.render();
    return active;
  }
  function finish() {
    if (!active) return;
    var returnTo = active.returnTo;
    if (active.returnToKey && typeof D.slideIndex === "function") {
      var mapped = D.slideIndex(active.returnToKey);
      if (mapped >= 0) returnTo = mapped;
    }
    active = null;
    D.jump(returnTo);
    D.status("slides-delivery-shows-finished", "Custom show finished — back to the deck");
    if (D.console) D.console.render();
  }

  function position(current) {
    if (!active) return -1;
    return active.order.indexOf(Number(current) || 0);
  }
  function nextIndex(current) {
    if (!active) return D.slideCount() - 1;
    var at = position(current);
    if (at < 0) return active.order[0];
    return at < active.order.length - 1 ? active.order[at + 1] : active.returnTo;
  }
  function prevIndex(current) {
    if (!active) return 0;
    var at = position(current);
    if (at <= 0) return active.order[0];
    return active.order[at - 1];
  }
  function advance() {
    if (!active) return;
    var at = position(D.currentSlide());
    if (at < 0) { D.jump(active.order[0]); return; }
    if (at >= active.order.length - 1) { finish(); return; }
    D.jump(active.order[at + 1]);
    D.status("slides-delivery-shows-progress", "Slide { $i } of { $n } in this show",
      { i: at + 2, n: active.order.length });
  }

  function open() {
    var dialog = D.openDialog({
      titleKey: "slides-delivery-shows-title",
      titleFallback: "Custom shows",
      onBuild: function (api) {
        api.body.appendChild(D.localNote());
        api.body.appendChild(D.el("p", "sd-hint", "slides-delivery-shows-hint",
          "Enter slide numbers in the order they should play, separated by commas."));
        var nameField = D.field("slides-delivery-name", "Name", "");
        api.body.appendChild(nameField);
        var orderField = D.field("slides-delivery-shows-order", "Play order", "",
          "slides-delivery-shows-order-placeholder", "e.g. 3, 1, 5");
        api.body.appendChild(orderField);
        var preview = D.el("div", "sd-show-preview");
        preview.id = "sd-show-preview";
        api.body.appendChild(preview);
        orderField.controlNode.addEventListener("input", function () {
          var result = parseOrder(orderField.controlNode.value, D.slideCount());
          preview.textContent = result.invalid
            ? D.tr("slides-delivery-shows-invalid", "Use slide numbers between 1 and { $n }, without repeats.",
              { n: D.slideCount() })
            : result.order.map(function (index) { return index + 1; }).join(" → ");
        });
        api.addButton("slides-delivery-shows-create", "Create show", function () {
          var name = String(nameField.controlNode.value || "").trim();
          var result = parseOrder(orderField.controlNode.value, D.slideCount());
          if (!name || result.invalid) {
            api.setStatus(result.invalid ? "slides-delivery-shows-invalid" : "slides-delivery-empty-name",
              result.invalid ? "Use slide numbers between 1 and { $n }, without repeats."
                : "Enter a name.", { n: D.slideCount() });
            return;
          }
          create(name, result.order);
          api.setStatus("slides-delivery-saved", "Saved locally");
          renderRows();
        }, "primary");

        var rows = D.el("div", "sd-show-list");
        api.body.appendChild(rows);
        function renderRows() {
          rows.textContent = "";
          var shows = list();
          if (!shows.length) {
            rows.appendChild(D.el("p", "sd-hint", "slides-delivery-shows-empty", "No custom shows yet."));
            return;
          }
          shows.forEach(function (show) {
            var row = D.el("div", "sd-show-row");
            var name = D.el("span", "sd-show-name");
            name.textContent = show.name;
            row.appendChild(name);
            var orderText = D.el("span", "sd-show-order");
            orderText.textContent = show.order.map(function (index) { return index + 1; }).join(" → ");
            row.appendChild(orderText);
            row.appendChild(D.button("slides-delivery-play", "Play", function () {
              start(show.id);
              api.setStatus("slides-delivery-shows-started", "Playing custom show { $name }",
                { name: show.name });
            }, "primary"));
            row.appendChild(D.button("slides-delivery-delete", "Delete", function () {
              remove(show.id);
              api.setStatus("slides-delivery-shows-deleted", "Custom show deleted");
              renderRows();
            }));
            rows.appendChild(row);
          });
        }
        renderRows();
        api.addButton("slides-delivery-close", "Close", function () { api.close(); });
      }
    });
    return dialog;
  }

  D.customShows = {
    list: list,
    find: find,
    isActive: isActive,
    active: function () { return active; },
    parseOrder: parseOrder,
    create: create,
    remove: remove,
    start: start,
    advance: advance,
    finish: finish,
    nextIndex: nextIndex,
    prevIndex: prevIndex,
    open: open
  };
})(window);
