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
  var bound = false;

  function t(key, fallback, params) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
  }

  function root() {
    var app = document.getElementById("slides-app");
    return app && document.body.contains(app) ? app : document;
  }

  function host() {
    return document.getElementById("sidebar-thumbs");
  }

  function thumbs() {
    var list = host();
    return list ? Array.prototype.slice.call(list.querySelectorAll(".sl-thumb")) : [];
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

  function marker() {
    var list = host();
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
    var list = host();
    if (!list) return;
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
    var reference = after ? target.nextSibling : target;
    blockItems.forEach(function (item) { list.insertBefore(item, reference); });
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

  function save() {
    var list = host();
    if (!list) return;
    var payload = order();
    if (!previousOrder) previousOrder = identityOrder();
    status(t("slides-saving", "Saving…"), "info");
    var button = document.querySelector("#" + BAR_ID + ' [data-film="save"]');
    if (button) button.disabled = true;
    fetch("/api/slides/slide/reorder", {
      method: "POST",
      headers: authHeaders(),
      credentials: "same-origin",
      body: JSON.stringify({ presentation_id: deck(), slide_order: payload }),
    })
      .then(function (response) {
        if (!response.ok) throw new Error("HTTP " + response.status);
        return response.json();
      })
      .then(function () {
        status(t("slides-filmstrip-saved", "Order saved."), "success");
        previousOrder = null;
        if (typeof window.refreshSlideView === "function") window.refreshSlideView();
      })
      .catch(function (error) {
        status(t("slides-save-failed", "Save failed: {error}", { error: error.message }), "error");
      })
      .then(function () {
        if (button) button.disabled = false;
      });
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
    previousOrder.forEach(function (key) {
      if (byKey[key]) list.appendChild(byKey[key]);
    });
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
      blockItems.forEach(function (item) { list.insertBefore(item, markNext); });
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
    if (selected.length && !selected.every(function (node) { return document.body.contains(node); })) {
      clearSelection();
    }
  }

  function ensureChatButton() {
    if (document.getElementById("slPresentChatBtn")) return;
    var bar = root().querySelector(".slides-toolbar-row-main");
    if (!bar) return;
    var btn = document.createElement("button");
    btn.type = "button";
    btn.className = "btn-icon";
    btn.id = "slPresentChatBtn";
    btn.setAttribute("data-i18n-title", "slides-present-chat");
    btn.setAttribute("data-i18n-aria-label", "slides-present-chat");
    btn.title = t("slides-present-chat", "Help present this slide");
    btn.setAttribute("aria-label", btn.title);
    btn.innerHTML = '<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="M21 15a2 2 0 0 1-2 2H8l-5 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"></path></svg>';
    btn.addEventListener("click", function () { openPresentChat(false); });
    bar.appendChild(btn);
    var notes = document.createElement("button");
    notes.type = "button";
    notes.className = "btn-icon";
    notes.id = "slPresentNotesChatBtn";
    notes.setAttribute("data-i18n-title", "slides-present-notes-chat");
    notes.setAttribute("data-i18n-aria-label", "slides-present-notes-chat");
    notes.title = t("slides-present-notes-chat", "Help present with speaker notes");
    notes.setAttribute("aria-label", notes.title);
    notes.innerHTML = '<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="M4 4h16v12H8l-4 4z"></path><path d="M8 8h8M8 12h5"></path></svg>';
    notes.addEventListener("click", function () { openPresentChat(true); });
    bar.appendChild(notes);
  }

  function currentSlide() {
    var thumb = host() && host().querySelector(".sl-thumb.active");
    if (thumb) return keyOf(thumb);
    var canvas = document.getElementById("slide-canvas");
    return canvas ? (canvas.getAttribute("data-slide-id") || "0") : "0";
  }

  function openPanel(title, question, extraLabel) {
    window.GBEntityChat.open({
      app: "slides",
      title: title,
      context: {
        label: t("slides-present-context", "Deck {deck} · revision {rev} · slide {slide} · private draft", {
          deck: String(deck()).slice(0, 8),
          rev: (window.__SLIDES_REVISION__ || "draft"),
          slide: currentSlide(),
        }) + (extraLabel ? " · " + extraLabel : ""),
      },
      question: question,
      placeholder: t("slides-present-placeholder", "Ask about this slide"),
      resolve: function () {
        return document.getElementById("slide-canvas")
          ? { allowed: true }
          : { allowed: false, message: t("slides-present-lost", "The deck changed, so the draft was not created.") };
      },
    });
  }

  function openPresentChat(withNotes) {
    if (!window.GBEntityChat || typeof window.GBEntityChat.open !== "function") return;
    var question = t("slides-present-question", "Help me present this slide: what should I emphasise and what question might the audience ask?");
    if (!withNotes) {
      openPanel(t("slides-present-chat", "Help present this slide"), question, "");
      return;
    }
    // #3505 — speaker notes are private and are included only by this explicit
    // action; the deck revision and slide id stay the permitted reference.
    var index = parseInt(currentSlide(), 10);
    fetch("/api/slides/presenter/notes?presentation_id=" + encodeURIComponent(deck()) +
      "&slide_index=" + (isNaN(index) ? 0 : index), { credentials: "same-origin" })
      .then(function (response) { return response.ok ? response.json() : null; })
      .then(function (data) {
        var notes = data && data.notes ? String(data.notes).trim() : "";
        var extended = notes
          ? question + "\n\n" + t("slides-present-notes-included", "Speaker notes (included explicitly, private draft): {notes}", { notes: notes })
          : question;
        openPanel(t("slides-present-notes-chat", "Help present with speaker notes"), extended,
          notes ? t("slides-present-notes-label", "speaker notes included") : t("slides-present-notes-empty", "no speaker notes"));
      })
      .catch(function () {
        openPanel(t("slides-present-notes-chat", "Help present with speaker notes"), question,
          t("slides-present-notes-empty", "no speaker notes"));
      });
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
    if (Observer) new Observer(function () { decorate(); ensureChatButton(); }).observe(list, { childList: true });
    decorate();
    ensureChatButton();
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
    undo: undo,
    clear: clearSelection,
  };
})(window);
