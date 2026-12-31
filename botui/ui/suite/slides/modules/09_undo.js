"use strict";
(function () {
  var undoStack = [];
  var redoStack = [];
  var MAX = 100;
  var applying = false;
  // Per-author undo (#3210): a peer's newer edit is never reverted.
  function me() {
    try {
      if (window.GBCollab && window.GBCollab.getUser) {
        var user = window.GBCollab.getUser();
        if (user && user.id) return String(user.id);
      }
    } catch (error) {
      if (window.gbLogError) window.gbLogError(error, "slides-undo:me");
    }
    return "local";
  }

  function popMine(stack) {
    var who = me();
    for (var i = stack.length - 1; i >= 0; i--) {
      if (!stack[i].author || stack[i].author === who) return stack.splice(i, 1)[0];
    }
    return null;
  }

  function norm(value) {
    if (value === null || value === undefined) return "";
    var text = String(value).trim();
    if (/^rgba?\(/i.test(text) || /^#[0-9a-f]{3,8}$/i.test(text)) return rgbToHex(text).toLowerCase();
    return text;
  }

  function sameStyle(actual, expected) {
    var keys = Object.keys(expected || {});
    for (var i = 0; i < keys.length; i++) {
      if (norm((actual || {})[keys[i]]) !== norm(expected[keys[i]])) return false;
    }
    return true;
  }

  /** True while the element still shows exactly what this author last set. */
  function stillMine(action, expected) {
    var el = findElement(action.elementId);
    if (!el) return false;
    return sameStyle(readStyle(el, Object.keys(expected || {})), expected);
  }

  function slidesEngine() {
    var engine = window.GBUndoEngine;
    if (!engine || typeof engine.configure !== "function" || typeof engine.enqueue !== "function") return null;
    var who = me();
    if (who !== "local" && typeof engine.actor === "function" && engine.actor() === "local") {
      engine.setActor(who);
    }
    engine.configure({
      actor: who,
      app: "slides",
      persist: function (key, value) {
        // #3210 — the buffered write carries the deck/slide the edit was made
        // in, so a replay after a deck switch cannot land on the visible one.
        var target = null;
        var style = null;
        try { target = JSON.parse(String(key)); } catch (_) { target = null; }
        try { style = JSON.parse(value); } catch (_) { return null; }
        if (!target || !target.element) return null;
        return fetch("/api/slides/element/update", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({
            presentation_id: target.deck || getDeckId(),
            slide_index: parseInt(target.slide, 10) || 0,
            element_id: target.element,
            style: style
          })
        }).then(function (r) { return r.ok ? true : Promise.reject(new Error("slides persist " + r.status)); });
      }
    });
    return engine;
  }

  function queueStyle(action, elementId, style) {
    var engine = slidesEngine();
    if (!engine) return;
    engine.enqueue(JSON.stringify({
      deck: action.deck || getDeckId(),
      slide: targetSlide(action),
      element: elementId
    }), JSON.stringify(style || {}));
    engine.setOnline(false);
  }

  function getDeckId() {
    var scope = window.SlidesAnchors;
    if (scope && typeof scope.deckId === "function") return scope.deckId();
    return (window.getSlidesPresentationId && window.getSlidesPresentationId()) || "current";
  }
  function getSlideIndex() {
    var scope = window.SlidesAnchors;
    if (scope && typeof scope.slideIndex === "function") return scope.slideIndex();
    var canvas = (window.SlideCanvas && window.SlideCanvas.activeCanvas && window.SlideCanvas.activeCanvas()) ||
      document.getElementById("slide-canvas");
    return canvas ? parseInt(canvas.dataset.slideId, 10) || 0 : 0;
  }

  // #3210 (slides) — one history per deck (anchor/element ids are deck-local).
  function bindDeck() {
    var anchors = window.SlidesAnchors;
    if (!anchors || typeof anchors.ensure !== "function") return false;
    if (!anchors.ensure()) return false;
    undoStack = [];
    redoStack = [];
    return true;
  }

  function t(key, fallback) {
    return typeof gbT === "function" ? gbT(key, fallback) : fallback;
  }
  function toast(message, kind) {
    if (!(window.GBToasts && window.GBToasts.show)) return;
    window.GBToasts.show(t("slides-title", "Slides"), message, kind || "warning");
  }
  function anchors() {
    var found = window.SlidesAnchors;
    return found && typeof found.keyFor === "function" ? found : null;
  }

  /** The element's stable anchor: its id bound to the slide it belongs to. */
  function bindAnchor(elementId, slide) {
    return anchors() ? anchors().keyFor(elementId, slide) : null;
  }

  /** The slide the entry belongs to today (see SlidesAnchors.targetSlide). */
  function targetSlide(action) {
    var scope = anchors();
    if (scope && typeof scope.targetSlide === "function") return scope.targetSlide(action);
    return typeof action.slideIndex === "number" ? action.slideIndex : getSlideIndex();
  }

  /** Why an entry cannot be reverted here: null when it can, otherwise the reason. */
  function blockedReason(action) {
    if (action.deck && action.deck !== getDeckId()) return "foreign";
    var scope = anchors();
    return scope && typeof scope.blockedReason === "function"
      ? scope.blockedReason(action, findElement)
      : null;
  }

  // Nothing was spent: the step stays on the stack for when its slide (or
  // deck) is open again — never retarget the visible slide.
  function refuse(action, stack, reason) {
    stack.push(action);
    if (reason === "orphaned") toast(t("collab-undo-element-gone", "That element is gone from the slide — nothing was undone."));
    else if (reason === "foreign") toast(t("collab-undo-other-deck", "That change belongs to another deck — open it to undo."));
    else toast(t("collab-undo-other-slide", "That change is on another slide — open it to undo."));
    updateButtons();
    return false;
  }

  function findElement(id) {
    if (!id) return null;
    if (window.SlideCanvas && typeof window.SlideCanvas.elementById === "function") {
      return window.SlideCanvas.elementById(id);
    }
    var escaped = window.CSS && typeof window.CSS.escape === "function"
      ? window.CSS.escape(String(id))
      : String(id).replace(/\\/g, "\\\\").replace(/"/g, '\\"');
    return document.querySelector('#slide-canvas [data-id="' + escaped + '"]');
  }
  function updateButtons() {
    var u = document.getElementById("slidesUndoBtn");
    var r = document.getElementById("slidesRedoBtn");
    if (u) {
      u.disabled = undoStack.length === 0 || applying;
      u.setAttribute("aria-disabled", u.disabled ? "true" : "false");
    }
    if (r) {
      r.disabled = redoStack.length === 0 || applying;
      r.setAttribute("aria-disabled", r.disabled ? "true" : "false");
    }
  }
  function push(action) {
    if (applying || !action) return null;
    if (!action.author) action.author = me();
    if (action.author !== me()) return null;
    // History belongs to the deck that is open now; a switch drops the old one.
    bindDeck();
    if (!action.deck) action.deck = getDeckId();
    undoStack.push(action);
    if (undoStack.length > MAX) undoStack.shift();
    redoStack.length = 0;
    updateButtons();
    return action;
  }

  function applyLocalStyle(el, style) {
    if (!el || !style) return;
    if (Object.prototype.hasOwnProperty.call(style, "font_weight")) el.style.fontWeight = style.font_weight || "";
    if (Object.prototype.hasOwnProperty.call(style, "font_style")) el.style.fontStyle = style.font_style || "";
    if (Object.prototype.hasOwnProperty.call(style, "text_align")) el.style.textAlign = style.text_align || "";
    if (Object.prototype.hasOwnProperty.call(style, "color")) el.style.color = style.color || "";
    if (Object.prototype.hasOwnProperty.call(style, "fill")) el.style.background = style.fill || "";
    if (Object.prototype.hasOwnProperty.call(style, "font_size")) {
      el.style.fontSize = (style.font_size === null || style.font_size === undefined || style.font_size === "") ? "" : (style.font_size + "px");
    }
    if (Object.prototype.hasOwnProperty.call(style, "font_family")) {
      el.style.fontFamily = style.font_family || "";
    }
    if (Object.prototype.hasOwnProperty.call(style, "line_height")) {
      el.style.lineHeight = (style.line_height === null || style.line_height === undefined || style.line_height === "") ? "" : String(style.line_height);
    }
    if (Object.prototype.hasOwnProperty.call(style, "border_radius")) {
      el.style.borderRadius = (style.border_radius === null || style.border_radius === undefined || style.border_radius === "") ? "" : (style.border_radius + "px");
    }
    if (Object.prototype.hasOwnProperty.call(style, "rtl")) {
      el.style.direction = style.rtl ? "rtl" : "ltr";
      if (el.setAttribute) el.setAttribute("dir", style.rtl ? "rtl" : "ltr");
    }
    if (Object.prototype.hasOwnProperty.call(style, "bullet")) {
      if (el.dataset) el.dataset.bullet = style.bullet || "";
      if (el.querySelectorAll) {
        var paragraphs = el.querySelectorAll(".sl-paragraph, p");
        for (var i = 0; i < paragraphs.length; i += 1) {
          var glyph = style.bullet === "auto" ? "•" : style.bullet;
          if (glyph) paragraphs[i].setAttribute("data-bullet", glyph);
          else paragraphs[i].removeAttribute("data-bullet");
          var existingMarker = paragraphs[i].querySelector ? paragraphs[i].querySelector(".sl-bullet") : null;
          if (glyph) {
            if (!existingMarker && document.createElement) {
              existingMarker = document.createElement("span");
              existingMarker.className = "sl-bullet";
              existingMarker.setAttribute("aria-hidden", "true");
              existingMarker.textContent = glyph;
              existingMarker.style.position = "absolute";
              existingMarker.style.left = "0";
              paragraphs[i].style.position = "relative";
              paragraphs[i].style.paddingLeft = "1.2em";
              paragraphs[i].insertBefore(existingMarker, paragraphs[i].firstChild);
            } else if (existingMarker) {
              existingMarker.textContent = glyph;
            }
          } else if (existingMarker && existingMarker.parentNode) {
            existingMarker.parentNode.removeChild(existingMarker);
            paragraphs[i].style.paddingLeft = "";
          }
        }
      }
    }
  }
  function readStyle(el, keys) {
    var out = {};
    keys.forEach(function (k) {
      if (k === "font_weight") out.font_weight = el.style.fontWeight || "normal";
      else if (k === "font_style") out.font_style = el.style.fontStyle || "normal";
      else if (k === "text_align") out.text_align = el.style.textAlign || "left";
      else if (k === "color") out.color = el.style.color || "";
      else if (k === "fill") out.fill = el.style.background || "";
      else if (k === "font_size") {
        var v = parseFloat(el.style.fontSize);
        out.font_size = isFinite(v) ? v : null;
      } else if (k === "font_family") {
        out.font_family = el.style.fontFamily || "";
      } else if (k === "line_height") {
        var lh = parseFloat(el.style.lineHeight);
        out.line_height = isFinite(lh) ? lh : null;
      } else if (k === "border_radius") {
        var br = parseFloat(el.style.borderRadius);
        out.border_radius = isFinite(br) ? br : null;
      } else if (k === "rtl") {
        out.rtl = el.style.direction === "rtl" || (el.getAttribute && el.getAttribute("dir") === "rtl");
      } else if (k === "bullet") {
        out.bullet = (el.dataset && el.dataset.bullet) || "";
      }
    });
    return out;
  }
  // The inverse is written to the deck and slide the entry was recorded in.
  function persistStyle(action, el, style) {
    if (!el) return Promise.resolve();
    return fetch("/api/slides/element/update", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        presentation_id: action.deck || getDeckId(),
        slide_index: targetSlide(action),
        element_id: el.dataset.id,
        style: style
      })
    }).then(function (response) {
      if (!response.ok) throw new Error("slides persist " + response.status);
    }).catch(function (err) {
      console.warn("[slides-undo] failed to persist style update", err);
      queueStyle(action, el.dataset.id, style);
      toast(t("collab-offline-queued", "Offline — the change will sync when you reconnect"));
    });
  }

  function rgbToHex(rgb) {
    if (!rgb) return "";
    var m = String(rgb).match(/rgba?\((\d+),\s*(\d+),\s*(\d+)/i);
    if (!m) return String(rgb);
    function h(n){ n = Math.max(0, Math.min(255, parseInt(n,10)||0)); return ("0"+n.toString(16)).slice(-2); }
    return "#" + h(m[1]) + h(m[2]) + h(m[3]);
  }

  // The element snapshot a delete-undo replays (09b_undo_payload.js).
  function buildAddPayload(el, slideIndex) {
    var builder = window.SlidesUndoPayload;
    if (!builder || typeof builder.build !== "function") return null;
    return builder.build(el, slideIndex, getDeckId());
  }

  function applyStyleAction(action, style, expected) {
    var el = findElement(action.elementId);
    if (!el) return false;
    // Guard: another author already changed this element — keep their value.
    if (expected && !stillMine(action, expected)) {
      notifySkipped();
      return false;
    }
    applyLocalStyle(el, style);
    if (window.GBSlidesToolbar && window.GBSlidesToolbar.sync) window.GBSlidesToolbar.sync(); // #3877
    persistStyle(action, el, style);
    return true;
  }

  function notifySkipped() {
    toast(t("collab-undo-skipped", "A collaborator changed this element — nothing was undone."));
  }

  // Redo of a delete: the element is removed again, in the entry's own slide.
  function applyDeleteAction(action) {
    var el = findElement(action.elementId);
    if (!el) return true;                 // already gone: that is the intended state
    var parent = el.parentNode;
    var nextSibling = el.nextSibling;
    var wasSelected = !!(window.SlideCanvas && window.SlideCanvas.selectedId === action.elementId);
    applying = true;
    try {
      if (wasSelected) {
        window.SlideCanvas.deselectAll();
      }
      el.remove();
    } finally { applying = false; }
    fetch("/api/slides/element/delete", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        presentation_id: action.deck || getDeckId(),
        slide_index: targetSlide(action),
        element_id: action.elementId
      })
    }).then(function (response) {
      if (!response.ok) throw new Error("HTTP " + response.status);
    }).catch(function (err) {
      console.warn("[slides-undo] failed to persist delete", err);
      if (parent && parent.isConnected !== false && (!parent.contains || !parent.contains(el))) {
        var reference = nextSibling && nextSibling.parentNode === parent ? nextSibling : null;
        try { parent.insertBefore(el, reference); } catch (_) { parent.appendChild(el); }
        if (wasSelected && window.SlideCanvas && !window.SlideCanvas.selectedId &&
            typeof window.SlideCanvas.selectElement === "function") {
          window.SlideCanvas.selectElement(el);
        }
      }
      toast(t("slides-undo-delete-failed", "Could not save deletion"));
    });
    return true;
  }

  // #4188 — a persisted chart/table edit is a whole-element change. The
  // snapshot restores both content (chart_data/table_data) and rendered DOM.
  function applyElementAction(action, element) {
    if (!element) return false;
    var deck = action.deck || getDeckId();
    var slide = targetSlide(action);
    var live = findElement(action.elementId);
    if (live && window.SlidesUndoPayload && typeof window.SlidesUndoPayload.applyToElement === "function") {
      try { window.SlidesUndoPayload.applyToElement(live, element); } catch (error) { /* refresh is authoritative */ }
    }
    // Undo/redo replays a stored snapshot. Its text_run selection was captured
    // at the original edit revision; preflight it against the current revision
    // so the server accepts the redo after the undo advanced the model.
    var replay = JSON.parse(JSON.stringify(element));
    if (replay && replay.content && replay.content.text_run &&
        typeof replay.content.text_run === "object" &&
        window.GBSlidesFormattedRangeUi &&
        typeof window.GBSlidesFormattedRangeUi.currentRevision === "function") {
      var replayRevision = window.GBSlidesFormattedRangeUi.currentRevision();
      if (typeof replayRevision === "number" && isFinite(replayRevision) && replayRevision >= 0) {
        replay.content.text_run.expected_revision = replayRevision;
      }
    }
    fetch("/api/slides/element/update", {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        "X-CSRF-Token": (typeof slidesCsrfHeaders === "function"
          ? (slidesCsrfHeaders({})["X-CSRF-Token"] || "")
          : ((String(document.cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/) || [])[1] || ""))
      },
      credentials: "same-origin",
      body: JSON.stringify({ presentation_id: deck, slide_index: slide, element: replay })
    }).then(function (response) {
      if (!response.ok) throw new Error("slides element persist " + response.status);
      return typeof response.json === "function" ? response.json().catch(function () { return null; }) : null;
    }).then(function (body) {
      if (body && window.GBSlidesFormattedRangeUi &&
          typeof window.GBSlidesFormattedRangeUi.rememberRevision === "function") {
        window.GBSlidesFormattedRangeUi.rememberRevision(body);
      }
      if (typeof window.refreshSlideView === "function") window.refreshSlideView(slide);
    }).catch(function (err) {
      console.warn("[slides-undo] failed to persist element update", err);
      toast(t("collab-offline-queued", "Offline — the change will sync when you reconnect"));
    });
    return true;
  }

  // #4847 — geometry-only undo for canvas drag/group drag. It restores the
  // live DOM immediately and persists partial x/y updates (or one atomic
  // group translation) so existing animations/style/content stay untouched.
  function applyMoveAction(action, side) {
    var changes = action.changes || [];
    if (!changes.length) return false;
    var slide = targetSlide(action);
    var deck = action.deck || getDeckId();
    changes.forEach(function (change) {
      var pos = change[side];
      var el = findElement(change.elementId);
      if (!el || !el.style || !pos) return;
      if (pos.x !== undefined && pos.x !== null) el.style.left = pos.x + "px";
      if (pos.y !== undefined && pos.y !== null) el.style.top = pos.y + "px";
      if (pos.width !== undefined && pos.width !== null && pos.width > 0) el.style.width = pos.width + "px";
      if (pos.height !== undefined && pos.height !== null && pos.height > 0) el.style.height = pos.height + "px";
      if (window.SlideCanvas && typeof window.SlideCanvas.syncHandles === "function") {
        window.SlideCanvas.syncHandles(el);
      }
    });
    if (window.GBSlidesOMServer && typeof window.GBSlidesOMServer.syncPositions === "function") {
      window.GBSlidesOMServer.syncPositions(slide, changes, side);
    }
    var server = window.GBSlidesOMServer;
    var persist = null;
    if (action.groupId && action.delta && server && typeof server.persistGroupMove === "function") {
      var dx = side === "before" ? -(action.delta.x || 0) : (action.delta.x || 0);
      var dy = side === "before" ? -(action.delta.y || 0) : (action.delta.y || 0);
      if (dx || dy) persist = server.persistGroupMove(action.groupId, dx, dy, slide);
    } else if (server && typeof server.persistPositions === "function") {
      persist = server.persistPositions(changes, side, slide);
    } else {
      changes.forEach(function (change) {
        var pos = change[side];
        if (!pos) return;
        persist = fetch("/api/slides/element/update", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          credentials: "same-origin",
          body: JSON.stringify({
            presentation_id: deck,
            slide_index: slide,
            element_id: change.elementId,
            x: pos.x, y: pos.y,
            width: pos.width, height: pos.height
          })
        }).then(function (response) {
          if (!response.ok) throw new Error("HTTP " + response.status);
        });
      });
    }
    if (persist && typeof persist.catch === "function") {
      persist.catch(function (err) {
        console.warn("[slides-undo] failed to persist geometry update", err);
        toast(t("collab-offline-queued", "Offline — the change will sync when you reconnect"));
      });
    }
    return true;
  }

  function refreshRestoredSlide(action, slide) {
    if (window.htmx && action.deck === getDeckId()) {
      window.htmx.ajax('GET', '/suite/slides/fragments/presentation-view?id=' + encodeURIComponent(getDeckId()) + '&slide=' + encodeURIComponent(slide),
        { target: '#slides-content', swap: 'innerHTML' });
    }
  }

  // Undo of a delete: restore the payload on the anchor's slide, never twice.
  // #4186 — refresh only after POST /element/add succeeds so the GET cannot
  // race the restore and paint a canvas still missing the element.
  function applyRestoreAction(action) {
    if (findElement(action.elementId)) return true;
    var slide = targetSlide(action);
    var payload = {};
    Object.keys(action.payload || {}).forEach(function (key) { payload[key] = action.payload[key]; });
    payload.presentation_id = action.deck || getDeckId();
    payload.slide_index = slide;
    fetch("/api/slides/element/add", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(payload)
    }).then(function (response) {
      if (!response || response.ok === false) {
        throw new Error("HTTP " + (response && response.status || "error"));
      }
      return response.json ? response.json().catch(function () { return null; }) : null;
    }).then(function (body) {
      if (body && body.success === false) throw new Error(body.message || "Restore refused");
      refreshRestoredSlide(action, slide);
    }).catch(function (err) {
      console.warn("[slides-undo] failed to restore element", err);
      toast(t("slides-undo-restore-failed", "Could not restore element"));
    });
    return true;
  }

  function doUndo() {
    if (applying) return false;
    bindDeck();
    var action = popMine(undoStack);
    if (!action) { updateButtons(); return false; }
    var away = blockedReason(action);
    if (away) return refuse(action, undoStack, away);
    applying = true;
    var applied = false;
    try {
      if (action.type === "style") applied = applyStyleAction(action, action.before, action.after);
      else if (action.type === "element") applied = applyElementAction(action, action.before);
      else if (action.type === "move") applied = applyMoveAction(action, "before");
      else if (action.type === "delete") applied = applyRestoreAction(action);
    } finally {
      applying = false;
    }
    if (applied) redoStack.push(action);
    updateButtons();
    return applied;
  }
  function doRedo() {
    if (applying) return false;
    bindDeck();
    var action = popMine(redoStack);
    if (!action) { updateButtons(); return false; }
    var away = blockedReason(action);
    if (away) return refuse(action, redoStack, away);
    applying = true;
    var applied = false;
    try {
      if (action.type === "style") applied = applyStyleAction(action, action.after, action.before);
      else if (action.type === "element") applied = applyElementAction(action, action.after);
      else if (action.type === "move") applied = applyMoveAction(action, "after");
      else if (action.type === "delete") applied = applyDeleteAction(action);
    } finally {
      applying = false;
    }
    if (applied) undoStack.push(action);
    updateButtons();
    return applied;
  }

  window.SlidesUndo = {
    push: push,
    undo: doUndo,
    redo: doRedo,
    updateButtons: updateButtons,
    isApplying: function () { return applying; },
    // Stack depths (#3210): a refused step is kept, a dropped one is not.
    depth: function () { return { undo: undoStack.length, redo: redoStack.length }; },
    // #3607 — peek the next own action; a refusal puts it back on the stack.
    peekAction: function (direction) {
      var stack = direction === "redo" ? redoStack : undoStack;
      for (var i = stack.length - 1; i >= 0; i--) {
        if (!stack[i].author || stack[i].author === me()) return stack[i];
      }
      return null;
    },
    restoreAction: function (direction, action) {
      if (action) (direction === "redo" ? redoStack : undoStack).push(action);
    },
    recordStyleChange: function (elementId, before, after) {
      if (!elementId || !before || !after) return null;
      var keys = Object.keys(after);
      if (!keys.length) return null;
      var cleanBefore = {}, cleanAfter = {}, changed = false;
      keys.forEach(function (k) {
        if (JSON.stringify(before[k]) !== JSON.stringify(after[k])) {
          cleanBefore[k] = before[k];
          cleanAfter[k] = after[k];
          changed = true;
        }
      });
      if (!changed) return null;
      // Bind the deck first: a switch rebinds the anchor registry, and the
      // entry must be recorded against the registry of its own deck.
      bindDeck();
      var slide = getSlideIndex();
      var anchor = bindAnchor(elementId, slide);
      return push({
        type: "style", elementId: elementId,
        deck: getDeckId(), slideIndex: slide, anchor: anchor,
        before: cleanBefore, after: cleanAfter
      });
    },
    // #4478 — a rejected write rolls back the local style, so the optimistic
    // entry must not stay as an Undo step for a change that never persisted.
    discard: function (action) {
      if (!action) return false;
      var index = undoStack.indexOf(action);
      var stack = undoStack;
      if (index < 0) {
        index = redoStack.indexOf(action);
        stack = redoStack;
      }
      if (index < 0) return false;
      stack.splice(index, 1);
      updateButtons();
      return true;
    },
    recordMove: function (action, slideIndex) {
      if (!action || !Array.isArray(action.changes) || !action.changes.length) return null;
      bindDeck();
      var index = typeof slideIndex === "number" ? slideIndex : getSlideIndex();
      var first = action.changes[0];
      var anchor = bindAnchor(first.elementId, index);
      var changes = action.changes.map(function (change) {
        return {
          elementId: change.elementId,
          before: JSON.parse(JSON.stringify(change.before)),
          after: JSON.parse(JSON.stringify(change.after))
        };
      });
      return push({
        type: "move", elementId: first.elementId,
        deck: getDeckId(), slideIndex: index, anchor: anchor,
        groupId: action.groupId == null ? null : String(action.groupId),
        delta: action.delta ? { x: action.delta.x || 0, y: action.delta.y || 0 } : null,
        changes: changes
      });
    },
    recordElementChange: function (elementId, before, after, slideIndex) {
      if (!elementId || !before || !after) return null;
      if (JSON.stringify(before) === JSON.stringify(after)) return null;
      bindDeck();
      var index = typeof slideIndex === "number" ? slideIndex : getSlideIndex();
      var anchor = bindAnchor(elementId, index);
      return push({
        type: "element", elementId: elementId,
        deck: getDeckId(), slideIndex: index, anchor: anchor,
        before: JSON.parse(JSON.stringify(before)),
        after: JSON.parse(JSON.stringify(after))
      });
    },
    recordDelete: function (elementId, element, slideIndex) {
      if (!elementId || !element) return;
      bindDeck();
      var index = typeof slideIndex === "number" ? slideIndex : getSlideIndex();
      var payload = buildAddPayload(element, index);
      if (!payload) return;                     // no snapshot, no honest restore
      var anchor = bindAnchor(elementId, index);
      push({
        type: "delete", elementId: elementId,
        deck: getDeckId(), slideIndex: index, anchor: anchor,
        payload: payload, outerHTML: element.outerHTML
      });
    }
  };

  function bind() {
    var u = document.getElementById("slidesUndoBtn");
    var r = document.getElementById("slidesRedoBtn");
    if (u) u.addEventListener("click", function (e) { e.preventDefault(); doUndo(); });
    if (r) r.addEventListener("click", function (e) { e.preventDefault(); doRedo(); });
    if (!window.__slidesUndoKeysBound) {
      window.__slidesUndoKeysBound = true; // #3878 — one event, one history step.
      var onKeyDown = function (e) {
        var target = e.target;
        if (target && target.nodeType === 1 && (target.isContentEditable || (target.closest && target.closest("input,textarea,select,[contenteditable='true']")))) return;
        var key = (e.key || "").toLowerCase();
        if ((e.ctrlKey || e.metaKey) && !e.altKey && key === "z") {
          e.preventDefault();
          if (e.shiftKey) doRedo(); else doUndo();
        } else if ((e.ctrlKey || e.metaKey) && !e.altKey && key === "y") {
          e.preventDefault();
          doRedo();
        }
      };
      document.addEventListener("keydown", onKeyDown); // #3878 — document bubbles once
    }
    updateButtons();
  }

  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", bind);
  else bind();
  // A fragment swap can open another deck or another slide: rebind the history
  // before the buttons are repainted.
  document.body.addEventListener("htmx:afterSwap", function () {
    setTimeout(function () { bindDeck(); updateButtons(); }, 0);
  });
})();
