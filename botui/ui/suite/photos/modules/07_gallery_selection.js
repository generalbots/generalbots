"use strict";

/* #4010 — gallery selection UI.
 *
 * Owns Select mode, the per-tile checkbox, the selection bar, the range
 * shortcut and the announcements. The selection itself lives in
 * `05_selection.js`; the album panel lives in `06_albums.js`. Tiles are
 * decorated here so the checkbox stays a separate control from the tile
 * button (a checkbox inside a button is invalid HTML and unreachable). */
(function (window) {
  var root = document.currentScript?.parentElement?.querySelector(".gb-photos") ||
    document.querySelector(".gb-photos");
  if (!root || root.gbPhotosGallery) return;

  var selecting = false;
  var checks = new Map();
  var cells = new Map();
  var bound = false;

  function t(key, fallback, params) {
    var raw = window.gbT ? window.gbT(key, fallback, params) : fallback;
    if (!params) return raw;
    return String(raw).replace(/\{\s*\$?(\w+)\s*\}/g, function (all, name) {
      return Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : "";
    });
  }

  function el(id) { return root.querySelector("#" + id); }
  function selection() { return window.GBPhotosSelection; }

  function idOf(file) {
    if (!file) return "";
    return String(file.path || file.id || "");
  }

  function allImages() {
    return root.gbPhotos && typeof root.gbPhotos.images === "function" ? root.gbPhotos.images() : [];
  }

  function visibleImages() {
    var images = allImages();
    var rendered = root.gbPhotos && typeof root.gbPhotos.rendered === "function"
      ? Number(root.gbPhotos.rendered()) : images.length;
    if (!rendered || rendered < 0) return images.slice();
    return images.slice(0, rendered);
  }

  function countLabel(count) {
    if (!count) return t("photos-selection-empty", "No photos selected.");
    return count === 1
      ? t("photos-selection-count-one", "{ $count } photo selected", { count: count })
      : t("photos-selection-count-many", "{ $count } photos selected", { count: count });
  }

  function announce(kind, detail) {
    var node = el("photosSelectionStatus");
    if (!node) return;
    var count = detail && typeof detail.count === "number" ? detail.count : (selection() ? selection().size() : 0);
    if (kind === "added" && detail && detail.ref) {
      node.textContent = t("photos-selection-added", "{ $name } selected. { $count } photos selected.",
        { name: detail.ref.name, count: count });
    } else if (kind === "removed" && detail && detail.ref) {
      node.textContent = t("photos-selection-removed", "{ $name } cleared. { $count } photos selected.",
        { name: detail.ref.name, count: count });
    } else if (kind === "cleared") {
      node.textContent = t("photos-selection-empty", "No photos selected.");
    }
  }

  function sync() {
    var count = selection() ? selection().size() : 0;
    var bar = el("photosSelectionBar");
    if (bar) bar.hidden = !selecting;
    var toggle = el("photosSelectToggle");
    if (toggle) {
      toggle.setAttribute("aria-pressed", selecting ? "true" : "false");
      toggle.classList.toggle("is-active", selecting);
    }
    var label = el("photosSelectionCount");
    if (label) label.textContent = countLabel(count);
    var review = el("photosSelectionReview");
    if (review) {
      review.disabled = count === 0;
      review.setAttribute("aria-disabled", count === 0 ? "true" : "false");
    }
    var clear = el("photosSelectionClear");
    if (clear) {
      clear.disabled = count === 0;
      clear.setAttribute("aria-disabled", count === 0 ? "true" : "false");
    }
    checks.forEach(function (input, id) {
      var on = !!(selection() && selection().has(id));
      input.checked = on;
      input.hidden = !selecting;
      if (input.parentNode) input.parentNode.hidden = !selecting;
      input.setAttribute("aria-checked", on ? "true" : "false");
      var cell = cells.get(id);
      if (cell) cell.classList.toggle("is-selected", on);
    });
  }

  function decorate(cell, tile, file) {
    var id = idOf(file);
    if (!cell || !tile || !id || cell.dataset.gbPhotosSelect === "1") return;
    cell.dataset.gbPhotosSelect = "1";
    cell.setAttribute("data-photo-id", id);
    var wrap = document.createElement("label");
    wrap.className = "photo-select-wrap";
    wrap.hidden = !selecting;
    var input = document.createElement("input");
    input.type = "checkbox";
    input.className = "photo-select-check";
    input.setAttribute("data-photo-id", id);
    input.setAttribute("aria-label", t("photos-select-photo", "Select { $name }", { name: file.name || id }));
    input.setAttribute("aria-keyshortcuts", "Shift+Space");
    input.checked = !!(selection() && selection().has(id));
    input.hidden = !selecting;
    input.addEventListener("click", function (event) {
      if (event && typeof event.stopPropagation === "function") event.stopPropagation();
    });
    input.addEventListener("change", function () {
      if (!selection()) return;
      if (input.checked) selection().add(file);
      else selection().remove(id);
    });
    input.addEventListener("keydown", function (event) {
      if (event && event.key === " " && event.shiftKey) {
        event.preventDefault();
        rangeTo(id);
      }
    });
    tile.addEventListener("keydown", function (event) {
      if (!selecting || !event || event.key !== " " || !event.shiftKey) return;
      event.preventDefault();
      rangeTo(id);
    });
    wrap.appendChild(input);
    cell.appendChild(wrap);
    checks.set(id, input);
    cells.set(id, cell);
  }

  function rangeTo(targetId) {
    if (!selection() || !targetId) return 0;
    var added = selection().range(allImages(), targetId);
    if (added) sync();
    return added;
  }

  function handleTileClick(event, file) {
    if (!selecting) return false;
    if (event && event.shiftKey) {
      rangeTo(idOf(file));
      return true;
    }
    if (selection()) selection().toggle(file);
    return true;
  }

  function setSelecting(value) {
    selecting = !!value;
    sync();
    if (!selecting) {
      var status = el("photosSelectionStatus");
      if (status) status.textContent = "";
    }
    return selecting;
  }

  function cancel() {
    if (selection()) selection().clear();
    setSelecting(false);
    var input = el("photosSelectToggle");
    if (input && typeof input.focus === "function") input.focus();
  }

  function selectVisible() {
    if (selection()) selection().addAll(visibleImages());
    setSelecting(true);
  }

  function selectAll() {
    if (selection()) selection().addAll(allImages());
    setSelecting(true);
  }

  function clearSelection() {
    if (selection()) selection().clear();
    sync();
  }

  function review() {
    setSelecting(true);
    if (root.gbPhotosAlbumPanel && typeof root.gbPhotosAlbumPanel.openReview === "function") {
      root.gbPhotosAlbumPanel.openReview();
    }
  }

  function resetChecks() { checks.clear(); cells.clear(); }

  function bind() {
    if (bound) return;
    bound = true;
    var toggle = el("photosSelectToggle");
    if (toggle) toggle.addEventListener("click", function () { setSelecting(!selecting); });
    var visible = el("photosSelectVisible");
    if (visible) visible.addEventListener("click", selectVisible);
    var all = el("photosSelectAll");
    if (all) all.addEventListener("click", selectAll);
    var clear = el("photosSelectionClear");
    if (clear) clear.addEventListener("click", clearSelection);
    var reviewButton = el("photosSelectionReview");
    if (reviewButton) reviewButton.addEventListener("click", review);
    var cancelButton = el("photosSelectCancel");
    if (cancelButton) cancelButton.addEventListener("click", cancel);
    if (selection()) {
      var unsubscribe = selection().onChange(function (detail) {
        sync();
        if (detail) announce(detail.kind, detail);
      });
      if (window.GBPhotosMedia) window.GBPhotosMedia.bindDispose(root, unsubscribe);
    }
    if (window.GBPhotosAlbums && typeof window.GBPhotosAlbums.init === "function") {
      window.GBPhotosAlbums.init();
    }
    if (root.gbPhotosAlbumPanel && typeof root.gbPhotosAlbumPanel.init === "function") {
      root.gbPhotosAlbumPanel.init();
    }
  }

  function init() {
    bind();
    sync();
  }

  root.gbPhotosGallery = {
    init: init,
    sync: sync,
    resetChecks: resetChecks,
    decorate: decorate,
    handleTileClick: handleTileClick,
    range: rangeTo,
    setSelecting: setSelecting,
    isSelecting: function () { return selecting; },
    selectVisible: selectVisible,
    selectAll: selectAll,
    clear: clearSelection,
    cancel: cancel,
    review: review,
  };
})(window);
