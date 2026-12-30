"use strict";
(function (window) {
  var NS = (window.DocsTables = window.DocsTables || {});
  var UI = (window.DocsTablesUI = window.DocsTablesUI || {});
  var framePending = false;

  function modalVisible(node) {
    if (!node || node.hidden) return false;
    if (node.getAttribute && node.getAttribute("aria-hidden") === "true") return false;
    var style = window.getComputedStyle ? window.getComputedStyle(node) : null;
    if (style && (style.display === "none" || style.visibility === "hidden")) return false;
    var rect = rectOf(node);
    if (rect && rect.width === 0 && rect.height === 0) return false;
    return true;
  }

  function modalOpen() {
    if (!document.querySelectorAll) return false;
    try {
      var nodes = document.querySelectorAll(
        ".gb-dtbl-backdrop, .docs-modal, .gb-forms-backdrop, .gb-layout-backdrop, .gb-model-backdrop, [aria-modal='true']"
      );
      for (var i = 0; i < nodes.length; i++) {
        if (modalVisible(nodes[i])) return true;
      }
      return false;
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
    var visual = window.visualViewport;
    var viewportW = (visual && Number(visual.width)) || Number(window.innerWidth) || Number(document.documentElement && document.documentElement.clientWidth) || 1200;
    var viewportH = (visual && Number(visual.height)) || Number(window.innerHeight) || Number(document.documentElement && document.documentElement.clientHeight) || 800;
    var editor = document.getElementById("docs-content");
    var area = rectOf(editor);
    var safeTop = 8;
    var safeBottom = viewportH - 8;
    if (area && area.height > 0 && area.bottom > 0 && area.top < viewportH) {
      safeTop = Math.max(safeTop, Math.min(viewportH - 8, area.top + 4));
      safeBottom = Math.min(safeBottom, Math.max(safeTop, area.bottom - 4));
    }
    if (safeBottom - safeTop < 52) {
      safeTop = 8;
      safeBottom = viewportH - 8;
    }
    var boundsLeft = 8;
    var boundsRight = Math.max(8, viewportW - 8);
    if (area && area.width > 0 && area.right > 0 && area.left < viewportW) {
      var areaLeft = Math.max(8, area.left + 4);
      var areaRight = Math.min(viewportW - 8, area.right - 4);
      if (areaRight - areaLeft >= 120) {
        boundsLeft = areaLeft;
        boundsRight = areaRight;
      }
    }
    var maxWidth = Math.max(80, Math.min(boundsRight - boundsLeft, viewportW - 16));
    toolbar.style.maxWidth = maxWidth + "px";
    var toolbarRect = rectOf(toolbar);
    var width = Math.min(maxWidth, (toolbarRect && toolbarRect.width) || Number(toolbar.offsetWidth) || Math.min(640, maxWidth));
    var height = (toolbarRect && toolbarRect.height) || Number(toolbar.offsetHeight) || 52;
    if (safeBottom - safeTop < height) {
      safeTop = 8;
      safeBottom = Math.max(8, viewportH - 8);
    }
    var tableRect = rectOf(table);
    var cur = NS.cellFromSelection ? NS.cellFromSelection() : null;
    var cellRect = cur && rectOf(cur.cell);
    var target = cellRect || tableRect;
    if (!target) return;
    var left = Math.max(boundsLeft, Math.min(target.left, Math.max(boundsLeft, boundsRight - width)));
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
    // A long table can extend past both viewport edges. As a last resort pin
    // the toolbar to the editor viewport edge that does not cover the active
    // cell instead of dropping it on top of the focused cell (#4203/#4206).
    candidates.push({ top: safeTop, placement: "above" });
    candidates.push({ top: safeBottom - height, placement: "below" });
    for (var i = 0; i < candidates.length; i++) {
      var candidate = candidates[i];
      if (candidate.top < safeTop || candidate.top + height > safeBottom) continue;
      var box = { left: left, right: left + width, top: candidate.top, bottom: candidate.top + height };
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
    top = Math.max(safeTop, Math.min(top, Math.max(safeTop, safeBottom - height)));
    if (cellRect) {
      var finalBox = { left: left, right: left + width, top: top, bottom: top + height };
      if (overlaps(finalBox, cellRect) && safeBottom - safeTop >= height) {
        var edgeTop = (cellRect.top - safeTop) >= (safeBottom - cellRect.bottom);
        var alternate = edgeTop ? safeTop : safeBottom - height;
        var alternateBox = { left: left, right: left + width, top: alternate, bottom: alternate + height };
        if (!overlaps(alternateBox, cellRect)) {
          top = alternate;
          placement = edgeTop ? "above" : "below";
        }
      }
    }
    toolbar.style.left = Math.round(left) + "px";
    toolbar.style.top = Math.round(top) + "px";
    toolbar.setAttribute("data-docs-tbl-placement", placement);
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
    window.addEventListener("orientationchange", scheduleRefresh);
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
  function toolbarButtons(toolbar) {
    if (!toolbar || !toolbar.querySelectorAll) return [];
    return Array.prototype.slice.call(toolbar.querySelectorAll("button"));
  }
  function focusEditor() {
    var article = NS.getArticle ? NS.getArticle() : null;
    if (!article || typeof article.focus !== "function") return;
    try { article.focus({ preventScroll: true }); } catch (error) { article.focus(); }
  }
  UI.onToolbarKeyDown = function (event) {
    if (!event || event.defaultPrevented) return;
    var toolbar = document.getElementById ? document.getElementById("gb-docs-tbl-toolbar") : null;
    if (!toolbar) return;
    var key = String(event.key || "");
    var source = closestFrom(event.target, "button", toolbar);
    if (!source) return;
    if (key === "Escape") {
      if (event.preventDefault) event.preventDefault();
      if (event.stopPropagation) event.stopPropagation();
      focusEditor();
      if (typeof UI.restoreSelection === "function") UI.restoreSelection();
      return;
    }
    if (event.ctrlKey || event.metaKey || event.altKey) return;
    var group = closestFrom(source, ".gb-dtbl-group", toolbar);
    var items = enabledButtons(toolbar);
    var index = items.indexOf(source);
    if (key === "ArrowRight" || key === "ArrowLeft") {
      if (!items.length) return;
      if (event.preventDefault) event.preventDefault();
      var step = key === "ArrowRight" ? 1 : -1;
      var nextIndex = index < 0 ? 0 : (index + step + items.length) % items.length;
      focusButton(items[nextIndex]);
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
