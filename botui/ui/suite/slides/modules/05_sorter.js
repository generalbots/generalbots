"use strict";
(function () {
  var dragItem = null;

  function panel() {
    return document.getElementById("slide-sorter-panel");
  }

  function gridOf(root) {
    if (!root) return null;
    if (root.classList && root.classList.contains("sl-sorter-grid")) return root;
    return root.querySelector ? root.querySelector(".sl-sorter-grid") : null;
  }

  function windowApi() {
    return window.GBSlidesThumbWindow || null;
  }

  function items(root) {
    var grid = gridOf(root);
    var api = windowApi();
    if (grid && api && typeof api.nodes === "function") {
      return api.nodes(grid, ".sl-sorter-item");
    }
    return Array.prototype.slice.call(root.querySelectorAll(".sl-sorter-item"));
  }

  function nextItem(node) {
    var cursor = node ? node.nextSibling : null;
    while (cursor) {
      if (cursor.nodeType === 1 && cursor.classList && cursor.classList.contains("sl-sorter-item")) {
        return cursor;
      }
      cursor = cursor.nextSibling;
    }
    return null;
  }

  function attachWindow(root, reconcile) {
    var grid = gridOf(root);
    var api = windowApi();
    if (!grid || !api) return;
    var state = typeof api.stateOf === "function" ? api.stateOf(grid) : null;
    if (state && reconcile && typeof api.reconcile === "function") {
      api.reconcile(grid, { selector: ".sl-sorter-item", threshold: 100, overscan: 2, itemHeight: 160 });
    } else if (!state && typeof api.ensure === "function") {
      api.ensure(grid, { selector: ".sl-sorter-item", threshold: 100, overscan: 2, itemHeight: 160 });
    }
  }

  function syncLabels(root) {
    items(root).forEach(function (item, index) {
      var label = item.querySelector(".sl-sorter-order");
      if (label) label.textContent = String(index + 1);
      item.dataset.position = String(index);
    });
  }

  function move(item, delta) {
    var root = item.closest ? item.closest("#slide-sorter-panel") : null;
    if (!root) return;
    var list = items(root);
    var from = list.indexOf(item);
    var to = from + delta;
    if (from < 0 || to < 0 || to >= list.length) return;
    var grid = gridOf(root);
    var api = windowApi();
    if (grid && api && api.active && api.active(grid)) {
      var ordered = list.slice();
      ordered.splice(from, 1);
      ordered.splice(to, 0, item);
      api.setOrder(grid, ordered);
    } else {
      var after = delta > 0 ? list[to].nextSibling : list[to];
      item.parentNode.insertBefore(item, after);
    }
    syncLabels(root);
  }

  function authHeaders() {
    if (window.GBShared && window.GBShared.auth) return window.GBShared.auth.headers({ "Content-Type": "application/json" });
    var token =
      (typeof getGBAccessToken === "function" && getGBAccessToken()) ||
      window.localStorage.getItem("gb-access-token") ||
      window.sessionStorage.getItem("gb-access-token") ||
      "";
    var headers = { "Content-Type": "application/json" };
    if (token) headers.Authorization = "Bearer " + token;
    return headers;
  }

  function save(button) {
    var root = panel();
    if (!root) return;
    var deck =
      (window.getSlidesPresentationId && window.getSlidesPresentationId()) ||
      root.dataset.presentationId ||
      "current";
    var order = items(root).map(function (item) {
      return parseInt(item.dataset.index, 10);
    });
    var status = root.querySelector("#slide-sorter-status");
    if (button) button.disabled = true;
    if (status) status.textContent = (window.gbT ? window.gbT("slides-saving", "Saving…") : "Saving…");
    fetch("/api/slides/slide/reorder", {
      method: "POST",
      headers: authHeaders(),
      body: JSON.stringify({ presentation_id: deck, slide_order: order }),
    })
      .then(function (response) {
        if (!response.ok) throw new Error("HTTP " + response.status);
        return response.json();
      })
      .then(function () {
        if (window.refreshSlideView) window.refreshSlideView();
        var host = document.getElementById("slides-modal-container");
        if (host) host.innerHTML = "";
      })
      .catch(function (error) {
        if (button) button.disabled = false;
        if (status) {
        status.textContent = window.gbT
          ? window.gbT("slides-save-failed", "Save failed: {error}", { error: error.message })
          : "Save failed: " + error.message;
      }
      });
  }

  document.addEventListener("click", function (event) {
    var target = event.target;
    if (!target || !target.closest) return;
    if (target.closest("#slide-sorter-save")) {
      event.preventDefault();
      save(target.closest("#slide-sorter-save"));
      return;
    }
    var item = target.closest(".sl-sorter-item");
    if (!item || !item.closest("#slide-sorter-panel")) return;
    if (target.closest(".sl-sorter-up")) {
      event.preventDefault();
      move(item, -1);
    } else if (target.closest(".sl-sorter-down")) {
      event.preventDefault();
      move(item, 1);
    }
  });

  document.addEventListener("dragstart", function (event) {
    var item = event.target.closest ? event.target.closest(".sl-sorter-item") : null;
    if (!item || !item.closest("#slide-sorter-panel")) return;
    dragItem = item;
    item.style.opacity = "0.5";
    if (event.dataTransfer) {
      event.dataTransfer.effectAllowed = "move";
      event.dataTransfer.setData("text/plain", item.dataset.index || "");
    }
  });

  document.addEventListener("dragover", function (event) {
    if (!dragItem) return;
    var root = dragItem.closest("#slide-sorter-panel");
    if (!root) return;
    var target = event.target.closest ? event.target.closest(".sl-sorter-item") : null;
    if (!target || target === dragItem) return;
    event.preventDefault();
    var grid = gridOf(root);
    var api = windowApi();
    if (grid && api && api.active && api.active(grid)) {
      var rect = typeof target.getBoundingClientRect === "function" ? target.getBoundingClientRect() : null;
      var after = rect ? event.clientY > rect.top + rect.height / 2 : true;
      api.moveBefore(grid, [dragItem], after ? nextItem(target) : target);
    } else {
      var targetRect = target.getBoundingClientRect();
      var targetAfter = event.clientY > targetRect.top + targetRect.height / 2;
      target.parentNode.insertBefore(dragItem, targetAfter ? target.nextSibling : target);
    }
    syncLabels(root);
  });

  document.addEventListener("drop", function (event) {
    if (!dragItem) return;
    event.preventDefault();
  });

  document.addEventListener("dragend", function () {
    if (dragItem) dragItem.style.opacity = "";
    dragItem = null;
    var root = panel();
    if (root) syncLabels(root);
  });

  document.addEventListener("htmx:afterSwap", function () {
    var root = panel();
    if (root) {
      attachWindow(root, true);
      syncLabels(root);
    }
  });

  var attempts = 0;
  var timer = window.setInterval(function () {
    var root = panel();
    if (root) {
      attachWindow(root, false);
      syncLabels(root);
    }
    attempts += 1;
    if (attempts > 40) window.clearInterval(timer);
  }, 250);
})();
