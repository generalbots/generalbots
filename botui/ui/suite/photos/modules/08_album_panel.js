"use strict";

/* #4010 — album and review panels.
 *
 * Rendering only: every operation goes through `GBPhotosAlbums`, which owns
 * the persisted membership, and `GBPhotosSelection`, which owns the selected
 * references. The Save button is the only path that persists an album, so a
 * review can always be cancelled without touching the store or Drive. */
(function (window) {
  var root = document.currentScript?.parentElement?.querySelector(".gb-photos") ||
    document.querySelector(".gb-photos");
  if (!root || root.gbPhotosAlbumPanel) return;

  function t(key, fallback, params) {
    var raw = window.gbT ? window.gbT(key, fallback, params) : fallback;
    if (!params) return raw;
    return String(raw).replace(/\{\s*\$?(\w+)\s*\}/g, function (all, name) {
      return Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : "";
    });
  }

  function el(id) { return root.querySelector("#" + id); }
  function model() { return window.GBPhotosAlbums; }
  function selection() { return window.GBPhotosSelection; }

  function countLabel(count) {
    return count === 1
      ? t("photos-selection-count-one", "{ $count } photo selected", { count: count })
      : t("photos-selection-count-many", "{ $count } photos selected", { count: count });
  }

  function button(label, className, handler) {
    var node = document.createElement("button");
    node.type = "button";
    node.className = className || "photos-retry";
    node.textContent = label;
    node.addEventListener("click", handler);
    return node;
  }

  function paintStatus() {
    var panel = model();
    if (!panel) return;
    var info = panel.statusInfo();
    ["photosAlbumStatus", "photosReviewStatus"].forEach(function (id) {
      var node = el(id);
      if (!node) return;
      node.textContent = info.key ? t(info.key, info.fallback, info.params) : "";
      node.classList.toggle("is-error", !!info.error);
    });
  }

  function renderList() {
    var grid = el("photosAlbumsGrid");
    var panel = model();
    if (!grid || !panel) return;
    var albums = panel.list();
    grid.innerHTML = "";
    if (!albums.length) {
      var empty = document.createElement("p");
      empty.className = "photos-empty";
      empty.textContent = t("photos-albums-empty", "Saved albums appear here.");
      grid.appendChild(empty);
      return;
    }
    albums.forEach(function (album) {
      var card = document.createElement("div");
      card.className = "photos-album-card";
      card.setAttribute("data-album-id", album.id);
      var input = document.createElement("input");
      input.type = "text";
      input.className = "photos-album-card-name";
      input.value = album.name;
      input.setAttribute("aria-label", t("photos-album-name-label", "Album name"));
      var count = document.createElement("span");
      count.className = "photos-album-card-count";
      count.textContent = countLabel(album.members.length);
      var row = document.createElement("div");
      row.className = "photos-album-card-actions";
      row.appendChild(button(t("photos-album-open", "Open"), "photos-retry", function () { panel.open(album.id); }));
      row.appendChild(button(t("photos-album-rename", "Rename"), "photos-retry", function () {
        panel.renameAlbum(album.id, input.value);
      }));
      card.appendChild(input);
      card.appendChild(count);
      card.appendChild(row);
      grid.appendChild(card);
    });
  }

  function renderDetail() {
    var detail = el("photosAlbumDetail");
    var panel = model();
    if (!detail || !panel) return;
    detail.innerHTML = "";
    var album = panel.active();
    if (!album) {
      detail.hidden = true;
      return;
    }
    detail.hidden = false;
    var missing = panel.missing(album.id);
    var head = document.createElement("div");
    head.className = "photos-album-detail-head";
    var title = document.createElement("strong");
    title.textContent = album.name;
    head.appendChild(title);
    head.appendChild(button(t("photos-album-close", "Close"), "photos-retry", function () { panel.close(); }));
    detail.appendChild(head);

    var list = document.createElement("ul");
    list.className = "photos-album-members";
    if (!album.members.length) {
      var empty = document.createElement("li");
      empty.className = "photos-album-member";
      empty.textContent = t("photos-album-empty", "This album has no photos yet.");
      list.appendChild(empty);
    }
    album.members.forEach(function (member) {
      var row = document.createElement("li");
      row.className = "photos-album-member";
      row.setAttribute("data-member-id", member.id);
      var name = document.createElement("span");
      name.textContent = member.name;
      row.appendChild(name);
      if (missing.indexOf(member.id) !== -1) {
        row.classList.add("is-missing");
        var notice = document.createElement("span");
        notice.className = "photos-album-missing";
        notice.textContent = t("photos-album-missing", "{ $name } is no longer in your Drive.", { name: member.name });
        row.appendChild(notice);
      } else {
        row.appendChild(button(t("photos-album-preview", "Preview"), "photos-retry", function () {
          if (root.gbPhotosLightbox && typeof root.gbPhotosLightbox.open === "function") {
            root.gbPhotosLightbox.open({ path: member.path, name: member.name, trigger: row });
          }
        }));
      }
      row.appendChild(button(t("photos-album-member-remove", "Remove"), "photos-retry", function () {
        panel.removeMember(album.id, member.id);
      }));
      list.appendChild(row);
    });
    detail.appendChild(list);

    if (panel.hasUndo(album.id)) {
      detail.appendChild(button(t("photos-album-undo", "Undo"), "photos-retry photos-undo", function () { panel.undo(); }));
    }
  }

  function reviewOpen() {
    var panel = el("photosReviewPanel");
    return !!panel && !panel.hidden;
  }

  function renderReview() {
    var list = el("photosSelectionList");
    var summary = el("photosSelectionSummary");
    var save = el("photosAlbumSave");
    var refs = selection() ? selection().list() : [];
    if (summary) summary.textContent = countLabel(refs.length);
    if (save) {
      save.disabled = refs.length === 0;
      save.setAttribute("aria-disabled", refs.length === 0 ? "true" : "false");
    }
    if (!list) return;
    list.innerHTML = "";
    refs.forEach(function (ref) {
      var row = document.createElement("li");
      row.className = "photos-review-item";
      row.setAttribute("data-member-id", ref.id);
      var name = document.createElement("span");
      name.textContent = ref.name;
      row.appendChild(name);
      var remove = button(t("photos-album-member-remove", "Remove"), "photos-retry photos-review-remove", function () {
        if (selection()) selection().remove(ref.id);
      });
      remove.setAttribute("aria-label", t("photos-selection-remove", "Remove { $name } from the selection",
        { name: ref.name }));
      row.appendChild(remove);
      list.appendChild(row);
    });
  }

  function openReview() {
    var panel = el("photosReviewPanel");
    if (!panel) return false;
    panel.hidden = false;
    renderReview();
    var input = el("photosAlbumName");
    if (input && typeof input.focus === "function") input.focus();
    return true;
  }

  function hideReview() {
    var panel = el("photosReviewPanel");
    if (panel) panel.hidden = true;
  }

  function saveFromReview() {
    var panel = model();
    var input = el("photosAlbumName");
    if (!panel) return false;
    var album = panel.createAlbum(input ? input.value : "", selection() ? selection().list() : []);
    if (!album) return false;
    if (selection()) selection().clear();
    if (input) input.value = "";
    hideReview();
    return true;
  }

  function bind() {
    if (bind.bound) return;
    bind.bound = true;
    var save = el("photosAlbumSave");
    if (save) save.addEventListener("click", saveFromReview);
    var close = el("photosReviewClose");
    if (close) close.addEventListener("click", hideReview);
    var panel = el("photosReviewPanel");
    if (panel) panel.addEventListener("keydown", function (event) {
      if (event.key === "Escape") {
        event.preventDefault();
        hideReview();
      }
    });
    if (selection()) {
      var unsubscribeSelection = selection().onChange(function () { if (reviewOpen()) renderReview(); });
      if (window.GBPhotosMedia) window.GBPhotosMedia.bindDispose(root, unsubscribeSelection);
    }
    if (model()) {
      var unsubscribeAlbums = model().onChange(function () {
        renderList();
        renderDetail();
        paintStatus();
        if (reviewOpen()) renderReview();
      });
      if (window.GBPhotosMedia) window.GBPhotosMedia.bindDispose(root, unsubscribeAlbums);
    }
  }

  function init() {
    bind();
    renderList();
    renderDetail();
    paintStatus();
  }

  root.gbPhotosAlbumPanel = {
    init: init,
    renderList: renderList,
    renderDetail: renderDetail,
    renderReview: renderReview,
    openReview: openReview,
    hideReview: hideReview,
    saveFromReview: saveFromReview,
    isReviewOpen: reviewOpen,
  };
})(window);
