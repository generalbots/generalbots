"use strict";
(function (window) {
  var NS = (window.DocsTables = window.DocsTables || {});
  var UI = (window.DocsTablesUI = window.DocsTablesUI || {});
  var framePending = false;

  function modalOpen() {
    if (!document.querySelector) return false;
    try {
      return !!document.querySelector(
        ".gb-dtbl-backdrop, .docs-modal, .gb-forms-backdrop, .gb-layout-backdrop, .gb-model-backdrop, [aria-modal='true']"
      );
    } catch (error) { return false; }
  }
  UI.modalOpen = modalOpen;

  function rectOf(node) {
    if (!node || typeof node.getBoundingClientRect !== "function") return null;
    try { return node.getBoundingClientRect() || null; } catch (error) { return null; }
  }
  function overlaps(a, b) {
    if (!a || !b) return false;
    return a.left < b.right && a.right > b.left && a.top < b.bottom && a.bottom > b.top;
  }
  function position(table) {
    var toolbar = document.getElementById ? document.getElementById("gb-docs-tbl-toolbar") : null;
    if (!toolbar || !toolbar.classList.contains("gb-dtbl-open")) return;
    if (!table || typeof table.getBoundingClientRect !== "function") return;
    var viewportW = Number(window.innerWidth) || Number(document.documentElement && document.documentElement.clientWidth) || 1200;
    var viewportH = Number(window.innerHeight) || Number(document.documentElement && document.documentElement.clientHeight) || 800;
    var toolbarRect = rectOf(toolbar);
    var width = (toolbarRect && toolbarRect.width) || Number(toolbar.offsetWidth) || 640;
    var height = (toolbarRect && toolbarRect.height) || Number(toolbar.offsetHeight) || 52;
    var editor = document.getElementById("docs-content");
    var area = rectOf(editor);
    var safeTop = 8;
    var safeBottom = viewportH - 8;
    if (area && area.height > 0 && area.top >= 0) {
      safeTop = Math.max(safeTop, area.top + 4);
      safeBottom = Math.min(safeBottom, area.bottom - 4);
    }
    if (safeBottom - safeTop < height) {
      safeTop = 8;
      safeBottom = viewportH - 8;
    }
    var tableRect = rectOf(table);
    var cur = NS.cellFromSelection ? NS.cellFromSelection() : null;
    var cellRect = cur && rectOf(cur.cell);
    var target = cellRect || tableRect;
    if (!target) return;
    var header = table.querySelector ? table.querySelector("thead") : null;
    var headerRect = rectOf(header);
    var gap = 8;
    var top = null;
    var placement = "below";
    var candidates = [];
    if (tableRect) {
      candidates.push({ top: tableRect.top - height - gap, placement: "above" });
      candidates.push({ top: tableRect.bottom + gap, placement: "below" });
    }
    if (cellRect) {
      candidates.push({ top: cellRect.top - height - gap, placement: "above" });
      candidates.push({ top: cellRect.bottom + gap, placement: "below" });
    }
    for (var i = 0; i < candidates.length; i++) {
      var candidate = candidates[i];
      if (candidate.top < safeTop || candidate.top + height > safeBottom) continue;
      var leftGuess = Math.max(8, Math.min(target.left, viewportW - width - 8));
      var box = { left: leftGuess, right: leftGuess + width, top: candidate.top, bottom: candidate.top + height };
      if (cellRect && overlaps(box, cellRect)) continue;
      if (headerRect && overlaps(box, headerRect)) continue;
      top = candidate.top;
      placement = candidate.placement;
      break;
    }
    if (top === null) {
      var spaceAbove = target.top - safeTop;
      var spaceBelow = safeBottom - target.bottom;
      if (spaceAbove >= spaceBelow) {
        top = Math.max(safeTop, target.top - height - gap);
        placement = "above";
      } else {
        top = Math.min(safeBottom - height, target.bottom + gap);
        placement = "below";
      }
    }
    var left = Math.max(8, Math.min(target.left, Math.max(8, viewportW - width - 8)));
    top = Math.max(safeTop, Math.min(top, Math.max(safeTop, safeBottom - height)));
    toolbar.style.left = Math.round(left) + "px";
    toolbar.style.top = Math.round(top) + "px";
    toolbar.setAttribute("data-docs-tbl-placement", placement);
    toolbar.style.maxWidth = Math.max(200, viewportW - 16) + "px";
  }
  UI.position = position;

  function scheduleRefresh() {
    var toolbar = document.getElementById ? document.getElementById("gb-docs-tbl-toolbar") : null;
    if (framePending || !toolbar) return;
    framePending = true;
    var run = function () {
      framePending = false;
      if (typeof UI.refresh === "function") UI.refresh();
    };
    if (typeof window.requestAnimationFrame === "function") window.requestAnimationFrame(run);
    else if (typeof window.setTimeout === "function") window.setTimeout(run, 0);
    else run();
  }
  UI.scheduleRefresh = scheduleRefresh;

  UI.bindPlacement = function () {
    if (!document.addEventListener) return;
    document.addEventListener("scroll", scheduleRefresh, true);
    window.addEventListener("resize", scheduleRefresh);
    if (window.visualViewport && window.visualViewport.addEventListener) {
      window.visualViewport.addEventListener("resize", scheduleRefresh);
      window.visualViewport.addEventListener("scroll", scheduleRefresh);
    }
    if (window.MutationObserver && document.body) {
      try {
        new window.MutationObserver(scheduleRefresh).observe(document.body, { childList: true, subtree: true });
      } catch (error) {   }
    }
  };

  function closestFrom(node, selector, root) {
    var cursor = node;
    while (cursor && cursor !== root && cursor.nodeType === 1) {
      if (cursor.matches ? cursor.matches(selector) : (cursor.getAttribute && cursor.getAttribute("data-docs-table-action"))) {
        return cursor;
      }
      cursor = cursor.parentNode;
    }
    return null;
  }
  function enabledButtons(group) {
    if (!group || !group.querySelectorAll) return [];
    return Array.prototype.slice.call(group.querySelectorAll("button")).filter(function (node) {
      return !node.disabled && node.getAttribute("aria-disabled") !== "true" && !node.hidden;
    });
  }
  function focusButton(node) {
    if (!node) return;
    var toolbar = document.getElementById ? document.getElementById("gb-docs-tbl-toolbar") : null;
    if (toolbar && toolbar.querySelectorAll) {
      Array.prototype.slice.call(toolbar.querySelectorAll("button")).forEach(function (item) {
        item.setAttribute("tabindex", item === node ? "0" : "-1");
      });
    }
    if (typeof node.focus === "function") node.focus();
  }
  UI.onToolbarKeyDown = function (event) {
    if (!event) return;
    var toolbar = document.getElementById ? document.getElementById("gb-docs-tbl-toolbar") : null;
    if (!toolbar) return;
    var key = String(event.key || "");
    var source = closestFrom(event.target, "button", toolbar);
    if (!source) return;
    if (key === "Escape") {
      if (event.preventDefault) event.preventDefault();
      if (event.stopPropagation) event.stopPropagation();
      if (typeof UI.restoreSelection === "function") UI.restoreSelection();
      return;
    }
    var group = closestFrom(source, ".gb-dtbl-group", toolbar);
    var items = enabledButtons(group);
    var index = items.indexOf(source);
    if (key === "ArrowRight" || key === "ArrowLeft") {
      if (!items.length) return;
      if (event.preventDefault) event.preventDefault();
      var step = key === "ArrowRight" ? 1 : -1;
      focusButton(items[(index + step + items.length) % items.length]);
      return;
    }
    if (key === "ArrowDown" || key === "ArrowUp") {
      var groups = Array.prototype.slice.call(toolbar.querySelectorAll(".gb-dtbl-group")).filter(function (g) {
        return enabledButtons(g).length > 0;
      });
      var groupIndex = groups.indexOf(group);
      if (groups.length < 2 || groupIndex < 0) return;
      if (event.preventDefault) event.preventDefault();
      var nextGroup = groups[(groupIndex + (key === "ArrowDown" ? 1 : -1) + groups.length) % groups.length];
      focusButton(enabledButtons(nextGroup)[0]);
      return;
    }
    if (key === "Home" || key === "End") {
      if (!items.length) return;
      if (event.preventDefault) event.preventDefault();
      focusButton(key === "Home" ? items[0] : items[items.length - 1]);
    }
  };
})(window);
