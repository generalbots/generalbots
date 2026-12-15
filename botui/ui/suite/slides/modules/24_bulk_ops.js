"use strict";
(function () {
  var O = window.GBSlidesOutline;
  var STORE = { hidden: "bulk-hidden", removed: "bulk-removed", order: "bulk-order" };

  function selected(host) {
    var boxes = O.$$("input[data-bulk-index]:checked", host);
    if (!boxes.length) return [];
    // #3883 — resolve every checked box back to the row it was rendered from,
    // so the confirmation text and the action carry the same stable target.
    var byKey = {};
    rowEntries().forEach(function (entry) { byKey[entry.key] = entry; });
    return boxes.map(function (box) {
      var index = parseInt(box.getAttribute("data-bulk-index"), 10);
      var key = box.getAttribute("data-bulk-key") || "";
      var entry = byKey[key];
      if (entry) return entry;
      return { index: index, key: key, thumb: thumbFor({ index: index, key: key }), title: "" };
    });
  }
  // #3806 — a thumbnail is never a direct child of #sidebar-thumbs: the server
  // renders it inside a .sl-thumb-rail wrapper. Resolve the real element (the
  // closest .sl-thumb) and the real container instead of comparing parentNode
  // against the sidebar itself.
  function asThumb(node) {
    if (!node) return null;
    if (typeof node.closest === "function") return node.closest(".sl-thumb");
    return node.classList && node.classList.contains("sl-thumb") ? node : null;
  }
  function thumbFor(target) {
    var index = typeof target === "number" ? target : target && target.index;
    var key = typeof target === "number" ? "" : (target && target.key) || "";
    var found = null;
    O.slides().forEach(function (slide) {
      if (found) return;
      var thumb = asThumb(slide.thumb) || slide.thumb;
      if (!thumb) return;
      // #3883 — two thumbs may share data-index (a re-rendered or duplicated
      // preview); the key identifies the exact slide the checkbox selected.
      if (key && rowKey(thumb, slide.index) === key) found = thumb;
      else if (!key && slide.index === index) found = thumb;
    });
    return found;
  }
  function railOf(host) {
    if (!host) return null;
    var rail = typeof host.querySelector === "function" ? host.querySelector(".sl-thumb-rail") : null;
    if (rail) return rail;
    var first = typeof host.querySelector === "function" ? host.querySelector(".sl-thumb") : null;
    if (first && first.parentNode) return first.parentNode;
    return host;
  }
  function thumbKey(thumb) {
    return thumb.getAttribute("data-thumb-key") || thumb.getAttribute("data-index") || "";
  }
  function windowApi(host) {
    var api = typeof window !== "undefined" ? window.GBSlidesThumbWindow : null;
    if (!api || !host || typeof api.active !== "function" || !api.active(host)) return null;
    return api;
  }
  // #3883 — one row per deck slide. A preview clone made by bulk duplicate
  // carries a "local-…" data-index and has no server slide behind it, and two
  // previews of the same slide must not become two checkboxes; the stable
  // thumb key (server slide id) collapses them.
  function rowKey(thumb, index) {
    return thumbKey(thumb) || "index:" + index;
  }
  function textOf(node) {
    return String((node && node.textContent) || "").replace(/\s+/g, " ").trim();
  }
  function slideTitle(slide) {
    var title = "";
    (slide.elements || []).concat(slide.canvasElements || []).forEach(function (element) {
      if (title || !element) return;
      if ((element.getAttribute("data-type") || "") !== "title") return;
      var node = element.querySelector ? (element.querySelector("h1,h2,h3,p") || element) : element;
      title = textOf(node);
    });
    return title;
  }
  function rowEntries() {
    var seen = {};
    var entries = [];
    O.slides().forEach(function (slide) {
      var thumb = asThumb(slide.thumb) || slide.thumb;
      if (!thumb) return;
      var raw = String(thumb.getAttribute("data-index") || "");
      if (raw.indexOf("local-") === 0) return;
      var key = rowKey(thumb, slide.index);
      if (seen[key]) return;
      seen[key] = true;
      entries.push({ index: slide.index, key: key, thumb: thumb, title: slideTitle(slide) });
    });
    return entries;
  }
  // A slide title is free text; keep the rail label readable in the panel and
  // in a checkbox name without losing the slide number.
  function shortTitle(title) {
    var text = String(title || "");
    return text.length > 60 ? text.slice(0, 57).replace(/\s+$/, "") + "…" : text;
  }
  function rowLabel(entry) {
    var number = entry.index + 1;
    if (!entry.title) return O.t("slides-outline-untitled", "Slide {n}", { n: number });
    return O.t("slides-outline-titled", "Slide {n} — {title}", { n: number, title: shortTitle(entry.title) });
  }
  function rowParams(entry) {
    var params = { n: entry.index + 1 };
    if (entry.title) params.title = shortTitle(entry.title);
    return JSON.stringify(params);
  }
  function label(entries) {
    return entries.map(rowLabel);
  }
  function snapshot() {
    return O.slides().map(function (slide) { return asThumb(slide.thumb) || slide.thumb; }).filter(Boolean);
  }
  function persistOrder(thumbs) {
    O.save(STORE.order, thumbs.map(thumbKey));
  }
  function restoreOrder(thumbs) {
    var host = O.$("#sidebar-thumbs");
    var ordered = thumbs.filter(Boolean);
    if (!host || !ordered.length) return false;
    // A removed slide is detached and must be appended back when its undo
    // snapshot is restored; a windowed rail keeps its order in the model, so
    // ask it to reorder (DOM appends alone would be overwritten on remount).
    var api = windowApi(host);
    if (api && typeof api.setOrder === "function") {
      // #3806 — when the rail is windowed only its model can restore the
      // order; a rejected setOrder is a real failure, never a DOM append that
      // the next mount would discard.
      if (!api.setOrder(host, ordered)) return false;
      persistOrder(ordered);
      return true;
    }
    var rail = railOf(host) || host;
    ordered.forEach(function (thumb) { rail.appendChild(thumb); });
    persistOrder(ordered);
    return true;
  }
  // #3806 — a restore that cannot reach the deck must fail the history entry
  // instead of being reported as an applied undo/redo.
  // #3806 — the success message names where the block actually landed, not
  // just that "something moved"; positions are 1-based and in deck order.
  function movedPositions(nodes, moving) {
    var positions = [];
    nodes.forEach(function (node, index) {
      if (moving.indexOf(node) >= 0) positions.push(index + 1);
    });
    return positions.join(", ");
  }
  function restoreOrderOrThrow(thumbs) {
    if (restoreOrder(thumbs)) return;
    throw new Error("slides-outline-order-restore-failed");
  }
  function sameOrder(first, second) {
    if (first.length !== second.length) return false;
    for (var i = 0; i < first.length; i += 1) {
      if (first[i] !== second[i]) return false;
    }
    return true;
  }
  function swap(nodes, at) {
    var held = nodes[at];
    nodes[at] = nodes[at + 1];
    nodes[at + 1] = held;
  }
  // #3806 — compute the next order from the immutable list of thumbs. Moving
  // down walks backwards and moving up walks forwards, so an adjacent selected
  // pair is never swapped twice (which used to restore the original order).
  // A selected block that touches the edge keeps its neighbours in place.
  function reordered(nodes, moving, direction) {
    var next = nodes.slice();
    var i;
    if (direction > 0) {
      for (i = next.length - 2; i >= 0; i -= 1) {
        if (moving.indexOf(next[i]) >= 0 && moving.indexOf(next[i + 1]) < 0) swap(next, i);
      }
    } else {
      for (i = 1; i < next.length; i += 1) {
        if (moving.indexOf(next[i]) >= 0 && moving.indexOf(next[i - 1]) < 0) swap(next, i - 1);
      }
    }
    return next;
  }
  // #3883 — the row list is rebuilt after reorder/undo, so the selection is
  // restored by thumb key; an index alone no longer identifies one row.
  function reselect(host, entries) {
    var wanted = {};
    entries.forEach(function (entry) { wanted[entry.key] = true; });
    O.$$("input[data-bulk-key]", host).forEach(function (box) {
      if (wanted[box.getAttribute("data-bulk-key") || ""]) box.checked = true;
    });
  }

  function requireSelection(host) {
    var entries = selected(host);
    if (!entries.length) {
      O.status(O.t("slides-outline-bulk-none", "Select at least one slide first"));
      return null;
    }
    return entries;
  }
  function confirmAction(host, titleKey, title, confirmKey, confirm, verb, action) {
    var entries = requireSelection(host);
    if (!entries) return;
    O.confirm({
      titleKey: titleKey, title: title, confirmKey: confirmKey, confirm: confirm,
      messageKey: "slides-outline-bulk-message",
      message: O.t("slides-outline-bulk-message", "Apply {verb} to the selected slides?", { verb: verb }),
      detail: label(entries)
    }).then(function (ok) { if (ok) action(entries); });
  }

  function move(host, direction) {
    var entries = requireSelection(host);
    if (!entries) return;
    var nodes = snapshot();
    if (!nodes.length || !O.$("#sidebar-thumbs")) {
      O.status(O.t("slides-outline-bulk-empty", "No slides loaded"));
      return;
    }
    var moving = [];
    entries.forEach(function (entry) {
      var thumb = thumbFor(entry);
      // The thumb lives in .sl-thumb-rail (or in the windowed rail model), so
      // only require that this deck owns it — never parentNode === sidebar.
      if (thumb && nodes.indexOf(thumb) >= 0 && moving.indexOf(thumb) < 0) moving.push(thumb);
    });
    if (!moving.length) {
      O.status(O.t("slides-outline-bulk-empty", "No slides loaded"));
      return;
    }
    var before = nodes.slice();
    var after = reordered(nodes, moving, direction);
    // #3806 — never a silent no-op: an unchanged block reports that nothing
    // moved and adds no history entry that would undo to the same state.
    if (sameOrder(before, after)) {
      O.status(O.t("slides-outline-fr-no-changes", "Nothing changed"));
      return;
    }
    if (!restoreOrder(after)) {
      O.status(O.t("slides-outline-bulk-order-failed", "Could not change the slide order"));
      return;
    }
    renderRows(host);
    reselect(host, entries);
    O.pushUndo({
      label: O.t("slides-outline-action-bulk-move", "move slides"),
      // One entry restores the exact previous model order (including local
      // duplicates), and the panel list follows the rail on both directions.
      undo: function () { restoreOrderOrThrow(before); renderRows(host); reselect(host, entries); },
      redo: function () { restoreOrderOrThrow(after); renderRows(host); reselect(host, entries); }
    });
    O.status(O.t("slides-outline-bulk-moved-positions", "Moved to positions {positions}",
      { positions: movedPositions(after, moving) }));
  }

  function duplicate(host) {
    confirmAction(host, "slides-outline-bulk-dup-title", "Duplicate slides",
      "slides-outline-bulk-dup", "Duplicate", "duplicate", function (entries) {
        var before = snapshot();
        var created = [];
        entries.forEach(function (entry) {
          var thumb = thumbFor(entry);
          if (!thumb || !thumb.parentNode) return;
          var clone = thumb.cloneNode(true);
          clone.setAttribute("data-local-duplicate", "true");
          clone.setAttribute("data-index", "local-" + Date.now().toString(36) + "-" + created.length);
          clone.setAttribute("data-slide", String(entry.index));
          thumb.parentNode.insertBefore(clone, thumb.nextSibling);
          created.push(clone);
        });
        restoreOrder(snapshot());
        O.pushUndo({
          label: O.t("slides-outline-action-bulk-dup", "duplicate slides"),
          undo: function () { created.forEach(function (node) { if (node.parentNode) node.parentNode.removeChild(node); }); restoreOrderOrThrow(before); },
          redo: function () { created.forEach(function (node, i) { var source = thumbFor(entries[i]); if (source && source.parentNode) source.parentNode.insertBefore(node, source.nextSibling); }); restoreOrderOrThrow(snapshot()); }
        });
        O.status(O.t("slides-outline-bulk-duplicated", "Slides duplicated locally"));
      });
  }

  function remove(host) {
    confirmAction(host, "slides-outline-bulk-del-title", "Delete slides",
      "slides-outline-bulk-delete", "Delete", "delete", function (entries) {
        var before = snapshot();
        var stored = O.load(STORE.removed, []);
        var removed = [];
        entries.forEach(function (entry) {
          var thumb = thumbFor(entry);
          if (!thumb || !thumb.parentNode) return;
          removed.push({ node: thumb, parent: thumb.parentNode, next: thumb.nextSibling, index: entry.index });
          thumb.parentNode.removeChild(thumb);
          if (stored.indexOf(entry.index) === -1) stored.push(entry.index);
        });
        O.save(STORE.removed, stored);
        O.pushUndo({
          label: O.t("slides-outline-action-bulk-delete", "delete slides"),
          // #3806 — restore the whole before snapshot instead of inserting a
          // node before a sibling that was removed with it; the detached pair
          // then comes back in its original order.
          undo: function () {
            restoreOrderOrThrow(before);
            O.save(STORE.removed, O.load(STORE.removed, []).filter(function (i) { return removed.map(function (r) { return r.index; }).indexOf(i) === -1; }));
            renderRows(host);
            reselect(host, entries);
          },
          redo: function () {
            removed.forEach(function (item) { if (item.node.parentNode) item.node.parentNode.removeChild(item.node); });
            O.save(STORE.removed, stored);
            renderRows(host);
          }
        });
        O.status(O.t("slides-outline-bulk-deleted", "Slides removed locally"));
        renderRows(host);
      });
  }

  function hide(host) {
    confirmAction(host, "slides-outline-bulk-hide-title", "Hide slides",
      "slides-outline-bulk-hide", "Hide", "hide", function (entries) {
        var stored = O.load(STORE.hidden, []);
        entries.forEach(function (entry) {
          var thumb = thumbFor(entry);
          if (thumb) thumb.setAttribute("data-hidden", "true");
          if (stored.indexOf(entry.index) === -1) stored.push(entry.index);
        });
        O.save(STORE.hidden, stored);
        O.pushUndo({
          label: O.t("slides-outline-action-bulk-hide", "hide slides"),
          undo: function () {
            entries.forEach(function (entry) { var thumb = thumbFor(entry); if (thumb) thumb.removeAttribute("data-hidden"); });
            O.save(STORE.hidden, stored.filter(function (i) { return entries.map(function (entry) { return entry.index; }).indexOf(i) === -1; }));
          },
          redo: function () {
            entries.forEach(function (entry) { var thumb = thumbFor(entry); if (thumb) thumb.setAttribute("data-hidden", "true"); });
            O.save(STORE.hidden, stored);
          }
        });
        O.status(O.t("slides-outline-bulk-hidden", "Slides hidden locally"));
      });
  }

  function renderRows(host) {
    host.textContent = "";
    var entries = rowEntries();
    entries.forEach(function (entry) {
      var row = O.el("label", "slides-bulk-row");
      var box = document.createElement("input");
      box.type = "checkbox";
      box.setAttribute("data-bulk-index", String(entry.index));
      box.setAttribute("data-bulk-key", entry.key);
      // #3883 — the checkbox name is the same distinct "number + title" label,
      // so a screen reader never announces two identical targets either.
      box.setAttribute("aria-label", rowLabel(entry));
      box.setAttribute("data-i18n-aria-label", entry.title ? "slides-outline-titled" : "slides-outline-untitled");
      box.setAttribute("data-i18n-params", rowParams(entry));
      row.appendChild(box);
      var text = O.el("span", "", rowLabel(entry), entry.title ? "slides-outline-titled" : "slides-outline-untitled");
      // A locale refresh re-translates [data-i18n] from the catalog; the params
      // travel with the node so "Slide {n}" is never restored literally.
      text.setAttribute("data-i18n-params", rowParams(entry));
      row.appendChild(text);
      if (entry.thumb.getAttribute("data-hidden") === "true") {
        row.appendChild(O.el("span", "slides-bulk-hidden-flag",
          O.t("slides-outline-bulk-is-hidden", "Hidden"), "slides-outline-bulk-is-hidden"));
      }
      host.appendChild(row);
    });
    if (!host.children.length) {
      host.appendChild(O.el("p", "slides-tools-empty", O.t("slides-outline-bulk-empty", "No slides loaded"), "slides-outline-bulk-empty"));
    }
  }

  function open() {
    var panel = O.openPanel("slides-bulk-panel", function () {
      var root = O.el("section", "slides-tools-panel slides-bulk-panel");
      var head = O.el("div", "slides-tools-panel-head");
      head.appendChild(O.el("h2", "", O.t("slides-outline-bulk-title", "Bulk slide actions"), "slides-outline-bulk-title"));
      head.appendChild(O.localBadge());
      var close = O.el("button", "slides-tools-close", O.t("slides-outline-close", "Close"), "slides-outline-close");
      close.type = "button"; close.addEventListener("click", O.closePanels);
      head.appendChild(close);
      root.appendChild(head);

      var toolbar = O.el("div", "slides-tools-toolbar");
      var actions = [
        { key: "slides-outline-bulk-move-up", fallback: "Move up", cls: "", run: function () { move(host, -1); } },
        { key: "slides-outline-bulk-move-down", fallback: "Move down", cls: "", run: function () { move(host, 1); } },
        { key: "slides-outline-bulk-duplicate", fallback: "Duplicate", cls: "", run: function () { duplicate(host); } },
        { key: "slides-outline-bulk-delete", fallback: "Delete", cls: "danger", run: function () { remove(host); } },
        { key: "slides-outline-bulk-hide", fallback: "Hide", cls: "", run: function () { hide(host); } }
      ];
      actions.forEach(function (spec) {
        var button = O.el("button", "slides-tools-btn " + spec.cls, O.t(spec.key, spec.fallback), spec.key);
        button.type = "button"; button.addEventListener("click", spec.run);
        toolbar.appendChild(button);
      });
      var undo = O.el("button", "slides-tools-btn slides-tools-undo", O.t("action-undo", "Undo"), "action-undo");
      undo.type = "button"; undo.addEventListener("click", O.undo);
      toolbar.appendChild(undo);
      root.appendChild(toolbar);
      var host = O.el("div", "slides-bulk-list");
      host.setAttribute("role", "group");
      host.setAttribute("data-i18n-aria-label", "slides-outline-bulk-title");
      root.appendChild(host);
      return root;
    });
    renderRows(panel.querySelector(".slides-bulk-list"));
    O.updateUndoUI();
    return panel;
  }

  function restore() {
    var hidden = O.load(STORE.hidden, []);
    O.slides().forEach(function (slide) {
      if (slide.thumb && hidden.indexOf(slide.index) !== -1) slide.thumb.setAttribute("data-hidden", "true");
    });
  }

  // #3883 — a delayed translation arrives with a localeChanged event; relabel
  // the open panel from the new catalog and keep the checked targets.
  if (typeof window.addEventListener === "function") {
    window.addEventListener("localeChanged", function () {
      var host = O.$("#slides-bulk-panel .slides-bulk-list");
      if (!host) return;
      var entries = selected(host);
      renderRows(host);
      reselect(host, entries);
    });
  }

  window.GBSlidesBulk = { open: open, restore: restore };
})();
