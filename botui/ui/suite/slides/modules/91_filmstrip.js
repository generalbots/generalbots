"use strict";
// #3505/#4199 — filmstrip navigation vs bulk selection/reorder. A plain click
// only changes the current slide; bulk selection and reorder state stay
// separate, and the action bar overlays the rail without moving hit targets.
(function (window) {
  var BAR_ID = "sl-filmstrip-bar", LIVE_ID = "sl-filmstrip-live", MARKER_CLASS = "sl-drop-marker";
  var DRAG_THRESHOLD = 6;
  var selected = [], anchor = null, drag = null, pointer = null, suppressClick = false;
  var previousOrder = null, previousOrderDeck = "", orderVersion = 0;
  var savePromise = null, saveSeq = 0, bound = false, currentKey = "", lastDeck = "";

  function t(key, fallback, params) {
    var text = typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
    text = text == null ? (fallback == null ? key : fallback) : String(text);
    if (params && typeof params === "object") {
      Object.keys(params).forEach(function (name) {
        text = text.split("{" + name + "}").join(String(params[name]));
        text = text.split("{$" + name + "}").join(String(params[name]));
      });
    }
    return text;
  }
  function host() { return document.getElementById("sidebar-thumbs"); }
  function parentOf(node) { return node ? (node.parentElement || node.parentNode) : null; }
  function thumbs() {
    var list = host();
    if (!list) return [];
    if (window.GBSlidesThumbWindow && typeof window.GBSlidesThumbWindow.nodes === "function") {
      return window.GBSlidesThumbWindow.nodes(list, ".sl-thumb");
    }
    return Array.prototype.slice.call(list.querySelectorAll(".sl-thumb"));
  }
  function keyOf(thumb) {
    if (!thumb) return "";
    return String(thumb.getAttribute("data-thumb-key") || thumb.getAttribute("data-slide") || thumb.getAttribute("data-index") || "");
  }
  function slideIdOf(thumb) {
    if (!thumb) return "";
    var raw = thumb.getAttribute("data-slide");
    if (raw === null || raw === "") raw = thumb.getAttribute("data-index");
    return raw === null ? "" : String(raw);
  }
  function indexOf(thumb) { return parseInt(thumb && thumb.getAttribute("data-index"), 10); }
  function order() { return thumbs().map(indexOf).filter(function (n) { return !isNaN(n); }); }
  function identityOrder() { return thumbs().map(keyOf); }
  function sameOrder(a, b) {
    if (a.length !== b.length) return false;
    for (var i = 0; i < a.length; i += 1) if (a[i] !== b[i]) return false;
    return true;
  }
  function authHeaders() {
    if (window.GBShared && window.GBShared.auth) return window.GBShared.auth.headers({ "Content-Type": "application/json" });
    return { "Content-Type": "application/json" };
  }
  function deck() {
    return (typeof window.getSlidesPresentationId === "function" && window.getSlidesPresentationId()) ||
      window.__SLIDES_PRESENTATION_ID || "current";
  }
  function sameDeck() {
    return !previousOrder || !previousOrderDeck || previousOrderDeck === deck();
  }
  function noteOrderChange(before) {
    if (!previousOrder) {
      previousOrder = before;
      previousOrderDeck = deck();
    }
    orderVersion += 1;
  }
  function resetLocalOrder() {
    previousOrder = null;
    previousOrderDeck = "";
    orderVersion += 1;
  }
  function status(text, tone) {
    var node = document.getElementById("sl-filmstrip-status");
    if (!node) return;
    node.textContent = text || "";
    node.setAttribute("data-tone", tone || "info");
  }
  function ensureLive() {
    var node = document.getElementById(LIVE_ID);
    if (node) return node;
    var parent = parentOf(host());
    if (!parent || typeof document.createElement !== "function") return null;
    node = document.createElement("span");
    node.id = LIVE_ID;
    node.className = "sl-filmstrip-live sl-visually-hidden";
    node.setAttribute("role", "status");
    node.setAttribute("aria-live", "polite");
    parent.appendChild(node);
    return node;
  }
  function announceMessage(text) { var node = ensureLive(); if (node) node.textContent = text || ""; }
  function positionOf(thumb) {
    var list = thumbs(), index = list.indexOf(thumb);
    if (index < 0 && thumb) {
      var key = keyOf(thumb);
      for (var i = 0; i < list.length; i += 1) if (keyOf(list[i]) === key) { index = i; break; }
    }
    return { index: index, total: list.length };
  }
  function announcePosition(thumb) {
    var at = positionOf(thumb);
    if (at.index < 0) return;
    announceMessage(t("slides-outline-untitled", "Slide {n}", { n: at.index + 1 }) + " / " + at.total);
  }
  function mark(thumb, on) {
    if (!thumb || !thumb.classList) return;
    if (on) thumb.classList.add("is-selected"); else thumb.classList.remove("is-selected");
    if (thumb.setAttribute) thumb.setAttribute("aria-selected", on ? "true" : "false");
  }
  function markCurrent(thumb) {
    if (!thumb) return null;
    var list = thumbs(), key = keyOf(thumb), match = null;
    list.forEach(function (node) {
      var on = node === thumb || (key && keyOf(node) === key);
      if (on) match = node;
      if (node.classList) { if (on) node.classList.add("active"); else node.classList.remove("active"); }
      if (node.setAttribute) {
        if (on) node.setAttribute("aria-current", "true"); else node.removeAttribute("aria-current");
        node.setAttribute("tabindex", on ? "0" : "-1");
      }
    });
    if (match) currentKey = keyOf(match);
    return match || thumb;
  }
  function setCurrent(value) {
    var list = thumbs(), thumb = null, key = "";
    if (value && typeof value === "object") { thumb = value; key = keyOf(value); } else key = String(value || "");
    if (!thumb && key) for (var i = 0; i < list.length; i += 1) if (keyOf(list[i]) === key) { thumb = list[i]; break; }
    if (!thumb && value && typeof value === "object") {
      var slide = slideIdOf(value);
      for (var j = 0; j < list.length; j += 1) if (slide !== "" && slideIdOf(list[j]) === slide) { thumb = list[j]; break; }
    }
    if (thumb) return markCurrent(thumb);
    list.forEach(function (node) {
      if (node.classList) node.classList.remove("active");
      if (node.setAttribute) { node.removeAttribute("aria-current"); node.setAttribute("tabindex", "-1"); }
    });
    currentKey = "";
    return null;
  }
  function syncCurrentFromCanvas() {
    var list = thumbs();
    if (!list.length) return;
    if (currentKey) for (var i = 0; i < list.length; i += 1) if (keyOf(list[i]) === currentKey) { markCurrent(list[i]); return; }
    var root = host();
    var active = root && root.querySelector ? (root.querySelector(".sl-thumb.active") || root.querySelector('.sl-thumb[aria-current="true"]')) : null;
    if (active && list.indexOf(active) >= 0) { markCurrent(active); return; }
    var canvas = document.getElementById("slide-canvas");
    var slide = canvas && canvas.getAttribute ? canvas.getAttribute("data-slide-id") : null;
    if (slide === null || slide === undefined || slide === "") {
      var view = document.querySelector ? document.querySelector("#slides-view") : null;
      slide = view && view.getAttribute ? view.getAttribute("data-current-slide") : null;
    }
    if (slide === null || slide === undefined || slide === "") return;
    for (var j = 0; j < list.length; j += 1) if (slideIdOf(list[j]) === String(slide)) { markCurrent(list[j]); return; }
  }
  function currentThumb() {
    var list = thumbs();
    if (currentKey) for (var i = 0; i < list.length; i += 1) if (keyOf(list[i]) === currentKey) return list[i];
    var root = host(), active = root && root.querySelector ? root.querySelector(".sl-thumb.active") : null;
    if (active) return active;
    syncCurrentFromCanvas();
    return null;
  }
  function clearSelection() {
    selected = []; anchor = null;
    thumbs().forEach(function (thumb) { mark(thumb, false); });
    renderBar();
  }
  function reconcileSelection() {
    var list = thumbs();
    if (!list.length) {
      selected = [];
      anchor = null;
      return;
    }
    var byKey = {};
    list.forEach(function (node) {
      var key = keyOf(node);
      if (key && !byKey[key]) byKey[key] = node;
    });
    var next = [], seen = {};
    selected.forEach(function (node) {
      var key = keyOf(node);
      var live = (key && byKey[key]) || (list.indexOf(node) >= 0 ? node : null);
      if (!live) return;
      var liveKey = keyOf(live);
      if (seen[liveKey]) return;
      seen[liveKey] = true;
      next.push(live);
    });
    selected = next;
    if (anchor) {
      var anchorKey = keyOf(anchor);
      anchor = (anchorKey && byKey[anchorKey]) || (list.indexOf(anchor) >= 0 ? anchor : null);
    }
    if (!selected.length) anchor = null;
  }
  function selectRange(thumb, fromThumb) {
    var list = thumbs(), from = list.indexOf(fromThumb), to = list.indexOf(thumb);
    if (from < 0 || to < 0) return false;
    selected = [];
    for (var i = Math.min(from, to); i <= Math.max(from, to); i += 1) selected.push(list[i]);
    list.forEach(function (node) { mark(node, selected.indexOf(node) >= 0); });
    renderBar();
    announceMessage(t("slides-filmstrip-selected", "{n} slides selected", { n: selected.length }));
    return true;
  }
  function select(thumb, additive, range) {
    if (!thumb) return;
    var list = thumbs();
    if (range) {
      var from = anchor || currentThumb() || thumb;
      anchor = from;
      if (from !== thumb && selectRange(thumb, from)) return;
    }
    if (additive) {
      var at = selected.indexOf(thumb);
      if (at >= 0) selected.splice(at, 1); else selected.push(thumb);
    } else {
      selected = [thumb];
    }
    anchor = thumb;
    list.forEach(function (node) { mark(node, selected.indexOf(node) >= 0); });
    renderBar();
  }
  function ensureBar() {
    var list = host(), parent = parentOf(list);
    if (!list || !parent) return null;
    if (parent.classList) parent.classList.add("sl-filmstrip-host");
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
    parent.appendChild(bar);
    bar.querySelector('[data-film="before"]').addEventListener("click", function () { moveBlock("before"); });
    bar.querySelector('[data-film="after"]').addEventListener("click", function () { moveBlock("after"); });
    bar.querySelector('[data-film="save"]').addEventListener("click", save);
    bar.querySelector('[data-film="undo"]').addEventListener("click", undo);
    bar.querySelector('[data-film="clear"]').addEventListener("click", clearSelection);
    return bar;
  }
  function renderBar() {
    var list = host(), parent = parentOf(list), bar = ensureBar();
    if (!bar) return;
    var visible = selected.length > 1 || !!previousOrder || !!drag;
    if (!visible) {
      bar.hidden = true;
      if (parent && parent.classList) parent.classList.remove("sl-filmstrip-open");
      return;
    }
    bar.hidden = false;
    if (parent && parent.classList) parent.classList.add("sl-filmstrip-open");
    bar.querySelector(".sl-filmstrip-count").textContent = selected.length
      ? t("slides-filmstrip-selected", "{n} slides selected", { n: selected.length }) : "";
    var before = bar.querySelector('[data-film="before"]');
    var after = bar.querySelector('[data-film="after"]');
    var saveButton = bar.querySelector('[data-film="save"]');
    var undoButton = bar.querySelector('[data-film="undo"]');
    var clearButton = bar.querySelector('[data-film="clear"]');
    before.textContent = t("slides-filmstrip-move-before", "Move before");
    after.textContent = t("slides-filmstrip-move-after", "Move after");
    saveButton.textContent = t("slides-filmstrip-save-order", "Save order");
    saveButton.setAttribute("aria-label", saveButton.textContent);
    saveButton.disabled = !previousOrder || !!savePromise;
    undoButton.textContent = t("action-undo", "Undo");
    undoButton.disabled = !previousOrder || !!savePromise;
    clearButton.textContent = t("action-clear", "Clear");
    clearButton.disabled = !selected.length;
    before.disabled = !selected.length;
    after.disabled = !selected.length;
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
    var list = host(), node = list && list.querySelector("." + MARKER_CLASS);
    if (node && node.parentNode) node.parentNode.removeChild(node);
  }
  function placeMarker(target, after) {
    var list = thumbContainer();
    if (!list) return;
    if (!target || target.parentNode !== list) { hideMarker(); return; }
    var node = marker(), reference = after ? target.nextSibling : target;
    if (reference && reference !== node) list.insertBefore(node, reference); else list.appendChild(node);
  }
  function block() {
    var all = thumbs();
    return selected.slice().sort(function (a, b) { return all.indexOf(a) - all.indexOf(b); });
  }
  function applyOrder(nodes) {
    var list = host();
    if (!list) return false;
    if (window.GBSlidesThumbWindow && window.GBSlidesThumbWindow.active(list)) {
      return window.GBSlidesThumbWindow.setOrder(list, nodes) !== false;
    }
    var container = thumbContainer() || list;
    nodes.forEach(function (node) { container.appendChild(node); });
    return true;
  }
  function moveBlock(mode) {
    reconcileSelection();
    var list = host(), blockItems = block();
    if (!list || !blockItems.length) return;
    var all = thumbs(), first = all.indexOf(blockItems[0]), last = all.indexOf(blockItems[blockItems.length - 1]);
    var target = null, after = false;
    if (mode === "before") {
      for (var i = first - 1; i >= 0; i -= 1) if (blockItems.indexOf(all[i]) < 0) { target = all[i]; after = false; break; }
    } else {
      for (var j = last + 1; j < all.length; j += 1) if (blockItems.indexOf(all[j]) < 0) { target = all[j]; after = true; break; }
    }
    if (!target) {
      status(t("slides-filmstrip-edge", "The selection is already at the edge of the filmstrip."), "info");
      return;
    }
    var before = identityOrder();
    var remaining = all.filter(function (node) { return blockItems.indexOf(node) < 0; });
    var at = remaining.indexOf(target);
    if (at < 0) at = remaining.length;
    if (after) at += 1;
    var ordered = remaining.slice();
    ordered.splice.apply(ordered, [at, 0].concat(blockItems));
    if (!applyOrder(ordered)) return;
    if (!sameOrder(before, identityOrder())) {
      noteOrderChange(before);
      status(t("slides-filmstrip-unsaved", "Order changed — save to apply it to the deck."), "warn");
    }
    renumber();
    placeMarker(target, after);
    renderBar();
    window.setTimeout(hideMarker, 900);
  }
  function renumber() {
    thumbs().forEach(function (thumb, index) {
      var label = thumb.querySelector(".sl-thumb-num");
      if (label) { label.textContent = String(index + 1); return; }
      var candidates = thumb.querySelectorAll("div");
      for (var i = 0; i < candidates.length; i += 1) {
        if (/^\s*slide\s+\d+\s*$/i.test(candidates[i].textContent || "")) {
          candidates[i].textContent = t("slides-outline-untitled", "Slide {n}", { n: index + 1 });
          break;
        }
      }
    });
  }
  function save() {
    var list = host();
    if (!list) return Promise.resolve(false);
    if (savePromise) return savePromise;
    if (previousOrder && !sameDeck()) resetLocalOrder();
    if (!previousOrder) { renderBar(); return Promise.resolve(false); }
    var payload = order().slice(), token = ++saveSeq, deckId = deck();
    var sentKeys = identityOrder(), version = orderVersion;
    var fetchFn = typeof window.fetch === "function" ? window.fetch.bind(window)
      : (typeof fetch === "function" ? fetch : null);
    if (!fetchFn) {
      status(t("slides-save-failed", "Save failed: {error}", { error: "unavailable" }), "error");
      return Promise.resolve(false);
    }
    status(t("slides-saving", "Saving…"), "info");
    renderBar();
    var button = document.querySelector("#" + BAR_ID + ' [data-film="save"]');
    if (button) button.disabled = true;
    savePromise = Promise.resolve(fetchFn("/api/slides/slide/reorder", {
      method: "POST", headers: authHeaders(), credentials: "same-origin",
      body: JSON.stringify({ presentation_id: deckId, slide_order: payload }),
    })).then(function (response) {
      if (!response.ok) throw new Error("HTTP " + response.status);
      return response.json();
    }).then(function () {
      if (token !== saveSeq || deck() !== deckId) return false;
      // The saved payload maps each original slide index to its new server
      // index. Remap the thumb attributes immediately so a save that raced a
      // newer local move still targets the deck's current indices.
      thumbs().forEach(function (thumb) {
        var mapped = payload.indexOf(indexOf(thumb));
        if (mapped < 0) return;
        thumb.setAttribute("data-index", String(mapped));
        thumb.setAttribute("data-slide", String(mapped));
      });
      var changedDuringSave = version !== orderVersion || !sameOrder(sentKeys, identityOrder());
      var active = currentThumb();
      var activeIndex = active ? parseInt(active.getAttribute("data-index"), 10) : NaN;
      if (changedDuringSave) {
        status(t("slides-filmstrip-unsaved", "Order changed — save to apply it to the deck."), "warn");
        renderBar();
      } else {
        status(t("slides-filmstrip-saved", "Order saved."), "success");
        resetLocalOrder();
        renderBar();
      }
      if (typeof window.refreshSlideView === "function") {
        if (isFinite(activeIndex) && activeIndex >= 0) {
          window.refreshSlideView(activeIndex, changedDuringSave ? { skipRail: true } : { fullRail: true });
        } else if (!changedDuringSave) {
          window.refreshSlideView(undefined, { fullRail: true });
        }
      }
      return !changedDuringSave;
    }).catch(function (error) {
      if (token !== saveSeq) return false;
      if (deck() !== deckId) return false;
      status(t("slides-save-failed", "Save failed: {error}", { error: error.message }), "error");
      return false;
    }).then(function (result) {
      if (token === saveSeq) savePromise = null;
      renderBar();
      return result;
    });
    return savePromise;
  }
  function flush() {
    if (savePromise) return savePromise;
    if (previousOrder && !sameDeck()) resetLocalOrder();
    return previousOrder ? save() : Promise.resolve(false);
  }
  function undo() {
    if (savePromise) return;
    if (!previousOrder) {
      status(t("slides-filmstrip-no-undo", "There is no local order to undo."), "info");
      return;
    }
    if (!sameDeck()) {
      resetLocalOrder();
      renderBar();
      status(t("slides-filmstrip-no-undo", "There is no local order to undo."), "info");
      return;
    }
    var byKey = {};
    thumbs().forEach(function (thumb) { byKey[keyOf(thumb)] = thumb; });
    var ordered = [], used = {};
    previousOrder.forEach(function (key) {
      if (used[key] || !byKey[key]) return;
      used[key] = true;
      ordered.push(byKey[key]);
    });
    thumbs().forEach(function (thumb) {
      var key = keyOf(thumb);
      if (used[key]) return;
      used[key] = true;
      ordered.push(thumb);
    });
    if (!ordered.length || !applyOrder(ordered)) return;
    hideMarker();
    resetLocalOrder();
    renumber();
    renderBar();
    status(t("slides-outline-undone", "Undone"), "info");
  }
  function autoScroll(event) {
    var list = host();
    if (!list || typeof list.getBoundingClientRect !== "function") return;
    var rect = list.getBoundingClientRect();
    if (!rect || (!rect.top && !rect.bottom)) return;
    var edge = 40;
    if (event.clientY < rect.top + edge) list.scrollTop -= 18;
    else if (event.clientY > rect.bottom - edge) list.scrollTop += 18;
  }
  function onDragStart(event) {
    var target = event.target;
    if (!target || !target.closest || target.closest("button")) return;
    var thumb = target.closest(".sl-thumb");
    if (!thumb) return;
    suppressClick = true;
    var autoSelected = false;
    if (selected.indexOf(thumb) < 0) {
      selected.forEach(function (node) { mark(node, false); });
      selected = [thumb]; anchor = thumb; mark(thumb, true); autoSelected = true;
    }
    drag = { thumb: thumb, before: identityOrder(), autoSelected: autoSelected, dropped: false, dropTarget: null, dropAfter: false };
    if (event.dataTransfer) {
      event.dataTransfer.effectAllowed = "move";
      try { event.dataTransfer.setData("text/plain", keyOf(thumb)); } catch (error) { /* some engines */ }
    }
    renderBar();
  }
  function onDragOver(event) {
    var list = host();
    if (!drag || !list) return;
    var target = event.target && event.target.closest ? event.target.closest(".sl-thumb") : null;
    event.preventDefault();
    autoScroll(event);
    if (!target || selected.indexOf(target) >= 0) {
      drag.dropTarget = null;
      drag.dropAfter = false;
      hideMarker();
      return;
    }
    var rect = typeof target.getBoundingClientRect === "function" ? target.getBoundingClientRect() : null;
    var after = rect ? event.clientY > rect.top + rect.height / 2 : true;
    drag.dropTarget = target;
    drag.dropAfter = after;
    placeMarker(target, after);
    if (event.dataTransfer) event.dataTransfer.dropEffect = "move";
  }
  function onDrop(event) {
    var list = host();
    if (!drag || !list) return;
    event.preventDefault();
    drag.dropped = true;
    var markNode = list.querySelector("." + MARKER_CLASS);
    var blockItems = block(), before = drag.before || identityOrder(), changed = false;
    var all = thumbs();
    var hasTarget = !!(drag.dropTarget && all.indexOf(drag.dropTarget) >= 0 &&
      blockItems.indexOf(drag.dropTarget) < 0);
    if (hasTarget) {
      var reference = drag.dropTarget;
      if (drag.dropAfter) {
        reference = null;
        var targetAt = all.indexOf(drag.dropTarget);
        for (var k = targetAt + 1; k < all.length; k += 1) {
          if (blockItems.indexOf(all[k]) < 0) { reference = all[k]; break; }
        }
      }
      if (window.GBSlidesThumbWindow && window.GBSlidesThumbWindow.active(list)) {
        if (window.GBSlidesThumbWindow.moveBefore(list, blockItems, reference) !== false) {
          changed = !sameOrder(before, identityOrder());
        }
      } else {
        var container = thumbContainer() || list;
        var refNode = reference && reference.parentNode === container ? reference : null;
        blockItems.forEach(function (item) { container.insertBefore(item, refNode); });
        changed = !sameOrder(before, identityOrder());
      }
    } else if (markNode && markNode.parentNode && blockItems.length) {
      var markNext = markNode.nextSibling;
      if (window.GBSlidesThumbWindow && window.GBSlidesThumbWindow.active(list)) {
        var next = markNode.nextSibling;
        while (next && next.nodeType === 1 && (!next.classList || !next.classList.contains("sl-thumb"))) next = next.nextSibling;
        var markerRef = next && next.classList && next.classList.contains("sl-thumb") ? next : null;
        if (window.GBSlidesThumbWindow.moveBefore(list, blockItems, markerRef) !== false) changed = !sameOrder(before, identityOrder());
      } else {
        var markerContainer = thumbContainer() || list;
        blockItems.forEach(function (item) { markerContainer.insertBefore(item, markNext); });
        changed = !sameOrder(before, identityOrder());
      }
    }
    hideMarker();
    if (changed) {
      noteOrderChange(before);
      renumber();
      status(t("slides-filmstrip-unsaved", "Order changed — save to apply it to the deck."), "warn");
    } else if (drag.autoSelected) {
      mark(drag.thumb, false);
      selected = selected.filter(function (node) { return node !== drag.thumb; });
      if (anchor === drag.thumb) anchor = null;
    }
    drag = null;
    renderBar();
  }
  function onDragEnd() {
    if (drag && !drag.dropped && drag.autoSelected) {
      mark(drag.thumb, false);
      selected = selected.filter(function (node) { return node !== drag.thumb; });
      if (anchor === drag.thumb) anchor = null;
    }
    drag = null;
    hideMarker();
    renderBar();
  }
  function focusIndex(index) {
    var list = host(), all = thumbs(), node = all[index];
    if (!node) return null;
    var W = window.GBSlidesThumbWindow;
    if (W && W.active(list) && typeof W.scrollToIndex === "function") {
      try { W.scrollToIndex(list, index); } catch (error) { /* geometry only */ }
    }
    if (typeof node.focus === "function") node.focus();
    if (typeof node.scrollIntoView === "function") {
      try { node.scrollIntoView({ block: "nearest" }); } catch (error) { /* optional */ }
    }
    return node;
  }
  function keyTargetIndex(at, key, total) {
    if (key === "ArrowUp" || key === "ArrowLeft") return Math.max(0, at - 1);
    if (key === "ArrowDown" || key === "ArrowRight") return Math.min(total - 1, at + 1);
    if (key === "Home") return 0;
    if (key === "End") return total - 1;
    return at;
  }
  function onKeyDown(event) {
    var target = event.target;
    if (!target || !target.closest ||
        target.closest("button,a,input,textarea,select,[contenteditable=true]")) return;
    var thumb = target.closest(".sl-thumb");
    if (!thumb) return;
    var list = thumbs(), at = list.indexOf(thumb);
    if (at < 0) return;
    var key = event.key, mod = !!(event.ctrlKey || event.metaKey);
    if (key === "Escape") {
      if (selected.length || anchor) { event.preventDefault(); clearSelection(); announceMessage(""); }
      return;
    }
    if (mod && (key === " " || key === "Enter")) {
      event.preventDefault();
      select(thumb, true, false);
      announceMessage(t("slides-filmstrip-selected", "{n} slides selected", { n: selected.length }));
      return;
    }
    var moveKey = key === "ArrowUp" || key === "ArrowDown" || key === "ArrowLeft" ||
      key === "ArrowRight" || key === "Home" || key === "End";
    if (!moveKey) {
      if (key === "Enter" || key === " ") {
        event.preventDefault();
        focusIndex(at);
        if (typeof window.gbSlidesNavigateThumb === "function") window.gbSlidesNavigateThumb(thumb);
      }
      return;
    }
    // Alt/Meta+ArrowUp/Down belongs to the block reorder shortcut, not to
    // slide navigation. Let it bubble to the document move handler.
    if (event.altKey || event.metaKey) return;
    var to = keyTargetIndex(at, key, list.length);
    if (to < 0 || to >= list.length) return;
    event.preventDefault();
    if (to === at) return;
    if (event.shiftKey) {
      anchor = anchor || currentThumb() || thumb;
      var rangeThumb = focusIndex(to) || list[to];
      select(rangeThumb, false, true);
      return;
    }
    var nextThumb = focusIndex(to) || list[to];
    if (typeof window.gbSlidesNavigateThumb === "function") window.gbSlidesNavigateThumb(nextThumb);
    else markCurrent(nextThumb);
    announcePosition(nextThumb);
  }
  function onPointerMove(event) {
    if (!pointer || pointer.modifier) return;
    var dx = (event.clientX || 0) - pointer.x, dy = (event.clientY || 0) - pointer.y;
    if (dx * dx + dy * dy > DRAG_THRESHOLD * DRAG_THRESHOLD) { pointer.moved = true; suppressClick = true; }
  }
  function onPointerUp() {
    if (!pointer) return;
    if (pointer.moved) suppressClick = true;
    pointer = null;
  }
  function onPointerCancel() { pointer = null; }
  function onPointerDown(event) {
    if (event.button !== undefined && event.button !== 0 && event.pointerType !== "touch") return;
    var target = event.target;
    if (!target || !target.closest || target.closest("button, .sl-thumb-actions")) return;
    var thumb = target.closest(".sl-thumb"), list = host();
    if (!thumb || !list || (thumbs().indexOf(thumb) < 0 && !list.contains(thumb))) return;
    suppressClick = false;
    pointer = { thumb: thumb, x: event.clientX || 0, y: event.clientY || 0, moved: false, modifier: false };
    var additive = !!(event.ctrlKey || event.metaKey), range = !!event.shiftKey;
    if (additive || range) {
      pointer.modifier = true;
      if (event.preventDefault) event.preventDefault();
      if (event.stopPropagation) event.stopPropagation();
      select(thumb, additive, range);
      if (typeof thumb.focus === "function") thumb.focus();
    } else if (typeof thumb.focus === "function" && event.pointerType !== "touch") {
      thumb.focus();
    }
  }
  function decorate() {
    var list = host();
    if (!list) return;
    var nowDeck = deck();
    if (!lastDeck) {
      lastDeck = nowDeck;
    } else if (nowDeck !== lastDeck) {
      lastDeck = nowDeck;
      selected = [];
      anchor = null;
      drag = null;
      pointer = null;
      suppressClick = false;
      currentKey = "";
      previousOrder = null;
      previousOrderDeck = "";
      orderVersion += 1;
      hideMarker();
    } else if (previousOrder && previousOrderDeck && previousOrderDeck !== nowDeck) {
      previousOrder = null;
      previousOrderDeck = "";
      orderVersion += 1;
    }
    var all = thumbs();
    reconcileSelection();
    all.forEach(function (thumb, index) {
      thumb.setAttribute("draggable", "true");
      thumb.setAttribute("role", "option");
      mark(thumb, selected.indexOf(thumb) >= 0);
      var isCurrent = !!(thumb.classList && thumb.classList.contains("active"));
      if (thumb.getAttribute("aria-current") === "true" || (currentKey && keyOf(thumb) === currentKey)) isCurrent = true;
      thumb.setAttribute("tabindex", isCurrent ? "0" : "-1");
      var kids = thumb.children || [], actions = thumb.querySelector ? thumb.querySelector(".sl-thumb-actions") : null;
      if (!actions) {
        for (var i = 0; i < kids.length; i += 1) {
          var kid = kids[i];
          if (kid && kid.querySelector && kid.querySelector("button")) {
            actions = kid;
            if (kid.classList) kid.classList.add("sl-thumb-actions");
            break;
          }
        }
      }
      if (actions && actions.querySelectorAll) {
        Array.prototype.forEach.call(actions.querySelectorAll("button"), function (button) {
          var label = button.getAttribute("aria-label") || button.getAttribute("title") || "";
          if (label) button.setAttribute("aria-label", label);
          if (!button.getAttribute("type")) button.setAttribute("type", "button");
        });
      }
      var labelNode = thumb.querySelector ? thumb.querySelector(".sl-thumb-num") : null;
      if (!labelNode) {
        for (var j = 0; j < kids.length; j += 1) {
          var node = kids[j];
          if (!node || node === actions || (node.classList && node.classList.contains("sl-thumb-preview"))) continue;
          if (/^\s*slide\s+\d+\s*$/i.test(node.textContent || "")) { labelNode = node; break; }
        }
        if (labelNode && labelNode.classList && !labelNode.classList.contains("sl-thumb-num")) {
          labelNode.classList.add("sl-thumb-label");
        }
      }
      if (!thumb.getAttribute("aria-label")) {
        var text = labelNode ? (labelNode.textContent || "").trim() : "";
        thumb.setAttribute("aria-label", text || t("slides-outline-untitled", "Slide {n}", { n: index + 1 }));
      }
    });
    syncCurrentFromCanvas();
    if (!all.some(function (thumb) { return thumb.getAttribute("tabindex") === "0"; }) && all.length) {
      all[0].setAttribute("tabindex", "0");
      if (all[0].classList) all[0].classList.add("active");
      if (all[0].setAttribute) all[0].setAttribute("aria-current", "true");
      currentKey = keyOf(all[0]);
    }
    renderBar();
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
    list.addEventListener("keydown", onKeyDown);
    list.addEventListener("scroll", function () { if (!drag) hideMarker(); });
    document.addEventListener("pointermove", onPointerMove);
    document.addEventListener("pointerup", onPointerUp);
    document.addEventListener("pointercancel", onPointerCancel);
    document.addEventListener("keydown", function (event) {
      if (!selected.length && !anchor) return;
      var target = event.target;
      if (target && target.closest && target.closest("input,textarea,select,[contenteditable=true]")) return;
      if (event.key === "Escape") { clearSelection(); return; }
      if ((event.altKey || event.metaKey) && event.key === "ArrowUp") { event.preventDefault(); moveBlock("before"); }
      else if ((event.altKey || event.metaKey) && event.key === "ArrowDown") { event.preventDefault(); moveBlock("after"); }
    });
    document.addEventListener("htmx:afterSwap", function (event) {
      var target = event && event.detail && event.detail.target;
      if (!target) return;
      var hostEl = target.id === "sidebar-thumbs" ? target : (target.closest ? target.closest("#sidebar-thumbs") : null);
      var contentEl = target.id === "slides-content" ? target : (target.closest ? target.closest("#slides-content") : null);
      if (hostEl) decorate();
      if (contentEl) syncCurrentFromCanvas();
    });
    var Observer = window.MutationObserver || window.WebKitMutationObserver;
    if (Observer) new Observer(function () { decorate(); }).observe(list, { childList: true, subtree: true });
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
    current: function () { return currentKey; },
    setCurrent: setCurrent,
    announce: announcePosition,
    announceMessage: announceMessage,
    consumeClickSuppression: function () { var suppressed = suppressClick; suppressClick = false; return suppressed; },
    isDragging: function () { return !!drag; },
    isOrderDirty: function () { return !!previousOrder; },
    order: order,
    save: save,
    flush: flush,
    undo: undo,
    clear: clearSelection,
    refresh: decorate,
  };
})(window);
