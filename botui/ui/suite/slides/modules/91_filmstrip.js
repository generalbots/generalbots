"use strict";
// #3505 — filmstrip reorder: multi-select, insertion marker, auto-scroll and
// Move before/after. A thumbnail keeps its own slide identity while it moves;
// the order is only committed after the server acknowledges it.
(function (window) {
  var BAR_ID = "sl-filmstrip-bar";
  var MARKER_CLASS = "sl-drop-marker";
  var selected = [];
  var anchor = null;
  var drag = null;
  var previousOrder = null;
  var savePromise = null;
  var bound = false;

  function t(key, fallback, params) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
  }

  function host() {
    return document.getElementById("sidebar-thumbs");
  }

  function thumbs() {
    var list = host();
    if (!list) return [];
    if (window.GBSlidesThumbWindow && typeof window.GBSlidesThumbWindow.nodes === "function") {
      return window.GBSlidesThumbWindow.nodes(list, ".sl-thumb");
    }
    return Array.prototype.slice.call(list.querySelectorAll(".sl-thumb"));
  }

  function keyOf(thumb) {
    return thumb ? String(thumb.getAttribute("data-slide") || thumb.getAttribute("data-index") || "") : "";
  }

  function indexOf(thumb) {
    return parseInt(thumb && thumb.getAttribute("data-index"), 10);
  }

  function order() {
    return thumbs().map(indexOf).filter(function (n) { return !isNaN(n); });
  }
  function identityOrder() {
    return thumbs().map(keyOf);
  }
  function authHeaders() {
    if (window.GBShared && window.GBShared.auth) {
      return window.GBShared.auth.headers({ "Content-Type": "application/json" });
    }
    return { "Content-Type": "application/json" };
  }
  function deck() {
    return (typeof window.getSlidesPresentationId === "function" && window.getSlidesPresentationId()) ||
      window.__SLIDES_PRESENTATION_ID || "current";
  }
  function status(text, tone) {
    var node = document.getElementById("sl-filmstrip-status");
    if (!node) return;
    node.textContent = text || "";
    node.setAttribute("data-tone", tone || "info");
  }
  function clearSelection() {
    selected = [];
    anchor = null;
    thumbs().forEach(function (thumb) {
      thumb.classList.remove("is-selected");
      thumb.setAttribute("aria-selected", "false");
    });
    renderBar();
  }
  function mark(thumb, on) {
    thumb.classList.toggle("is-selected", !!on);
    thumb.setAttribute("aria-selected", on ? "true" : "false");
  }
  function select(thumb, additive, range) {
    if (!thumb) return;
    var list = thumbs();
    if (range && anchor && anchor !== thumb) {
      var from = list.indexOf(anchor);
      var to = list.indexOf(thumb);
      if (from >= 0 && to >= 0) {
        selected = [];
        for (var i = Math.min(from, to); i <= Math.max(from, to); i += 1) selected.push(list[i]);
        list.forEach(function (node) { mark(node, selected.indexOf(node) >= 0); });
        renderBar();
        return;
      }
    }
    if (additive) {
      var at = selected.indexOf(thumb);
      if (at >= 0) selected.splice(at, 1);
      else selected.push(thumb);
    } else {
      selected = [thumb];
    }
    anchor = thumb;
    list.forEach(function (node) { mark(node, selected.indexOf(node) >= 0); });
    renderBar();
  }
  function ensureBar() {
    var list = host();
    if (!list || !list.parentElement) return null;
    var bar = document.getElementById(BAR_ID);
    if (bar) return bar;
    bar = document.createElement("div");
    bar.id = BAR_ID;
    bar.className = "sl-filmstrip-bar";
    bar.setAttribute("role", "toolbar");
    bar.setAttribute("aria-label", t("slides-filmstrip-actions", "Slide selection actions"));
    bar.hidden = true;
    bar.innerHTML =
      '<span class="sl-filmstrip-count" role="status" aria-live="polite"></span>' +
      '<button type="button" class="btn-secondary" data-film="before"></button>' +
      '<button type="button" class="btn-secondary" data-film="after"></button>' +
      '<button type="button" class="btn-primary" data-film="save"></button>' +
      '<button type="button" class="btn-secondary" data-film="undo"></button>' +
      '<button type="button" class="btn-secondary" data-film="clear"></button>' +
      '<span class="sl-filmstrip-status" id="sl-filmstrip-status" role="status" aria-live="polite"></span>';
    list.parentElement.insertBefore(bar, list);
    bar.querySelector('[data-film="before"]').addEventListener("click", function () { moveBlock("before"); });
    bar.querySelector('[data-film="after"]').addEventListener("click", function () { moveBlock("after"); });
    bar.querySelector('[data-film="save"]').addEventListener("click", save);
    bar.querySelector('[data-film="undo"]').addEventListener("click", undo);
    bar.querySelector('[data-film="clear"]').addEventListener("click", clearSelection);
    return bar;
  }
  function renderBar() {
    var bar = ensureBar();
    if (!bar) return;
    if (!selected.length) {
      bar.hidden = true;
      return;
    }
    bar.hidden = false;
    bar.querySelector(".sl-filmstrip-count").textContent = t(
      "slides-filmstrip-selected",
      "{n} slides selected",
      { n: selected.length },
    );
    bar.querySelector('[data-film="before"]').textContent = t("slides-filmstrip-move-before", "Move before");
    bar.querySelector('[data-film="after"]').textContent = t("slides-filmstrip-move-after", "Move after");
    bar.querySelector('[data-film="save"]').textContent = t("action-save", "Save order");
    bar.querySelector('[data-film="undo"]').textContent = t("action-undo", "Undo");
    bar.querySelector('[data-film="clear"]').textContent = t("action-clear", "Clear");
  }
  function thumbContainer() {
    var list = host();
    if (!list) return null;
    var first = list.querySelector(".sl-thumb");
    return first && first.parentNode ? first.parentNode : list;
  }
  function marker() {
    var list = thumbContainer();
    if (!list) return null;
    var node = list.querySelector("." + MARKER_CLASS);
    if (node) return node;
    node = document.createElement("div");
    node.className = MARKER_CLASS;
    node.setAttribute("aria-hidden", "true");
    list.appendChild(node);
    return node;
  }
  function hideMarker() {
    var list = host();
    var node = list && list.querySelector("." + MARKER_CLASS);
    if (node && node.parentNode) node.parentNode.removeChild(node);
  }
  function placeMarker(target, after) {
    var list = thumbContainer();
    if (!list) return;
    if (!target || target.parentNode !== list) {
      hideMarker();
      return;
    }
    var node = marker();
    var reference = after ? target.nextSibling : target;
    if (reference && reference !== node) list.insertBefore(node, reference);
    else list.appendChild(node);
  }
  function block() {
    return selected.slice().sort(function (a, b) {
      return thumbs().indexOf(a) - thumbs().indexOf(b);
    });
  }
  function moveBlock(mode) {
    var list = host();
    var blockItems = block();
    if (!list || !blockItems.length) return;
    var all = thumbs();
    var first = all.indexOf(blockItems[0]);
    var last = all.indexOf(blockItems[blockItems.length - 1]);
    var target = null;
    var after = false;
    if (mode === "before") {
      for (var i = first - 1; i >= 0; i -= 1) {
        if (blockItems.indexOf(all[i]) < 0) { target = all[i]; after = false; break; }
      }
    } else {
      for (var j = last + 1; j < all.length; j += 1) {
        if (blockItems.indexOf(all[j]) < 0) { target = all[j]; after = true; break; }
      }
    }
    if (!target) {
      status(t("slides-filmstrip-edge", "The selection is already at the edge of the filmstrip."), "info");
      return;
    }
    if (!previousOrder) previousOrder = identityOrder();
    if (window.GBSlidesThumbWindow && window.GBSlidesThumbWindow.active(list)) {
      var remaining = all.filter(function (node) { return blockItems.indexOf(node) < 0; });
      var at = remaining.indexOf(target);
      if (at < 0) at = remaining.length;
      if (after) at += 1;
      var ordered = remaining.slice();
      ordered.splice.apply(ordered, [at, 0].concat(blockItems));
      window.GBSlidesThumbWindow.setOrder(list, ordered);
    } else {
      var container = thumbContainer() || list;
      var reference = after ? target.nextSibling : target;
      var fragment = document.createDocumentFragment();
      blockItems.forEach(function (item) { fragment.appendChild(item); });
      container.insertBefore(fragment, reference);
    }
    renumber();
    placeMarker(target, after);
    status(t("slides-filmstrip-unsaved", "Order changed — save to apply it to the deck."), "warn");
    window.setTimeout(hideMarker, 900);
  }
  function renumber() {
    thumbs().forEach(function (thumb, index) {
      var label = thumb.querySelector(".sl-thumb-num");
      if (label) {
        label.textContent = String(index + 1);
        return;
      }
      var candidates = thumb.querySelectorAll("div");
      for (var i = 0; i < candidates.length; i += 1) {
        if (/^\s*slide\s+\d+\s*$/i.test(candidates[i].textContent || "")) {
          candidates[i].textContent = t("slides-outline-untitled", "Slide {n}", { n: index + 1 });
          break;
        }
      }
    });
  }
  var orderAttempted = false;
  function save() {
    var list = host();
    if (!list) return Promise.resolve();
    if (savePromise) return savePromise;
    var payload = order();
    if (!previousOrder) previousOrder = identityOrder();
    status(t("slides-saving", "Saving…"), "info");
    var button = document.querySelector("#" + BAR_ID + ' [data-film="save"]');
    if (button) button.disabled = true;
    var retryKeys = orderAttempted ? thumbs().map(function (thumb) { return thumb.dataset.thumbKey; }) : null;
    orderAttempted = true;
    savePromise = window.GBSlidesClose.reorder(deck(), payload, authHeaders(), retryKeys)
      .then(function (body) {
        if (!body || body.success !== true) throw new Error("Order was not saved");
        status(t("slides-filmstrip-saved", "Order saved."), "success");
        previousOrder = null;
        orderAttempted = false;
        if (typeof window.refreshSlideView === "function") window.refreshSlideView();
      })
      .catch(function (error) {
        status(t("slides-save-failed", "Save failed: {error}", { error: error.message }), "error");
      })
      .then(function () {
        savePromise = null;
        if (button) button.disabled = false;
      });
    return savePromise;
  }
  function flush() {
    return savePromise || (previousOrder ? save() : Promise.resolve());
  }
  function undo() {
    if (!previousOrder) {
      status(t("slides-filmstrip-no-undo", "There is no local order to undo."), "info");
      return;
    }
    var byKey = {};
    thumbs().forEach(function (thumb) { byKey[keyOf(thumb)] = thumb; });
    var list = host();
    if (!list) return;
    var ordered = previousOrder.map(function (key) { return byKey[key]; }).filter(Boolean);
    if (window.GBSlidesThumbWindow && window.GBSlidesThumbWindow.active(list)) {
      window.GBSlidesThumbWindow.setOrder(list, ordered);
    } else {
      ordered.forEach(function (node) {
        var container = thumbContainer() || list;
        container.appendChild(node);
      });
    }
    previousOrder = null;
    selected = [];
    renumber();
    resumeFetch();
  }
  function resumeFetch() {
    status(t("slides-filmstrip-local-undo", "Local order restored. Saving the original order…"), "info");
    save();
  }
  function autoScroll(event) {
    var list = host();
    if (!list) return;
    var rect = list.getBoundingClientRect();
    var edge = 40;
    if (event.clientY < rect.top + edge) list.scrollTop -= 18;
    else if (event.clientY > rect.bottom - edge) list.scrollTop += 18;
  }
  function onDragStart(event) {
    var thumb = event.target.closest ? event.target.closest(".sl-thumb") : null;
    if (!thumb || selected.indexOf(thumb) < 0) return;
    drag = thumb;
    if (!previousOrder) previousOrder = identityOrder();
    event.dataTransfer.effectAllowed = "move";
    try { event.dataTransfer.setData("text/plain", keyOf(thumb)); } catch (error) { /* some engines */ }
  }
  function onDragOver(event) {
    var list = host();
    if (!drag || !list) return;
    var target = event.target.closest ? event.target.closest(".sl-thumb") : null;
    event.preventDefault();
    autoScroll(event);
    if (!target || selected.indexOf(target) >= 0) {
      hideMarker();
      return;
    }
    var rect = target.getBoundingClientRect();
    placeMarker(target, event.clientY > rect.top + rect.height / 2);
    if (event.dataTransfer) event.dataTransfer.dropEffect = "move";
  }
  function onDrop(event) {
    var list = host();
    if (!drag || !list) return;
    event.preventDefault();
    var mark = list.querySelector("." + MARKER_CLASS);
    var markNext = mark && mark.nextSibling;
    var blockItems = block();
    if (mark && mark.parentNode) {
      if (window.GBSlidesThumbWindow && window.GBSlidesThumbWindow.active(list)) {
        var next = mark.nextSibling;
        while (next && next.nodeType === 1 &&
               (!next.classList || !next.classList.contains("sl-thumb"))) {
          next = next.nextSibling;
        }
        var reference = next && next.classList && next.classList.contains("sl-thumb") ? next : null;
        window.GBSlidesThumbWindow.moveBefore(list, blockItems, reference);
      } else {
        var container = thumbContainer() || list;
        var fragment = document.createDocumentFragment();
        blockItems.forEach(function (item) { fragment.appendChild(item); });
        container.insertBefore(fragment, markNext);
      }
      hideMarker();
      renumber();
      status(t("slides-filmstrip-unsaved", "Order changed — save to apply it to the deck."), "warn");
    }
    drag = null;
  }
  function onDragEnd() {
    drag = null;
    hideMarker();
  }
  function onPointerDown(event) {
    var thumb = event.target.closest ? event.target.closest(".sl-thumb") : null;
    if (!thumb) return;
    if (event.target.closest("button")) return;
    var additive = event.ctrlKey || event.metaKey;
    var range = event.shiftKey;
    if (additive || range) {
      event.preventDefault();
      event.stopPropagation();
      select(thumb, additive, range);
      return;
    }
    if (selected.length > 1) {
      event.preventDefault();
      event.stopPropagation();
      select(thumb, false, false);
      return;
    }
    select(thumb, false, false);
  }

  function decorate() {
    thumbs().forEach(function (thumb) {
      thumb.setAttribute("draggable", "true");
      thumb.setAttribute("role", "option");
      if (!thumb.hasAttribute("aria-selected")) thumb.setAttribute("aria-selected", "false");
    });
    if (selected.length && !(window.GBSlidesThumbWindow && window.GBSlidesThumbWindow.active(host()))) {
      if (!selected.every(function (node) { return document.body.contains(node); })) {
        clearSelection();
      }
    }
  }

  function bind() {
    if (bound) return;
    var list = host();
    if (!list) return;
    bound = true;
    list.addEventListener("pointerdown", onPointerDown, true);
    list.addEventListener("dragstart", onDragStart);
    list.addEventListener("dragover", onDragOver);
    list.addEventListener("drop", onDrop);
    list.addEventListener("dragend", onDragEnd);
    list.addEventListener("scroll", function () { if (!drag) hideMarker(); });
    document.addEventListener("keydown", function (event) {
      if (!selected.length) return;
      if (event.key === "Escape") {
        clearSelection();
        return;
      }
      if ((event.altKey || event.metaKey) && event.key === "ArrowUp") {
        event.preventDefault();
        moveBlock("before");
      } else if ((event.altKey || event.metaKey) && event.key === "ArrowDown") {
        event.preventDefault();
        moveBlock("after");
      }
    });
    var Observer = window.MutationObserver || window.WebKitMutationObserver;
    if (Observer) new Observer(decorate).observe(list, { childList: true });
    decorate();
  }

  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", function () { window.setTimeout(bind, 0); });
  else window.setTimeout(bind, 0);
  var retry = 0;
  var timer = window.setInterval(function () {
    bind();
    if (bound || retry++ > 40) window.clearInterval(timer);
  }, 250);

  window.GBSlidesFilmstrip = {
    selection: function () { return selected.slice(); },
    order: order,
    save: save,
    flush: flush,
    hasUnsaved: function () { return !!(savePromise || previousOrder); },
    discardPending: function () { previousOrder = null; orderAttempted = false; },
    undo: undo,
    clear: clearSelection,
  };
})(window);
