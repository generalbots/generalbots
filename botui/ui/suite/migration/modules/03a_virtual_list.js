"use strict";

/* Windowed list shared by migration panels (#3134, #4454).
 *
 * Fixed-height lists pass rowHeight. Lists whose rows wrap pass
 * measureRows: true so offsets are rebuilt from the rendered row heights and
 * recomputed when the container resizes. Repaints keep focus on the same
 * stable row id and control key. */

(function (namespace) {
  var M = namespace;
  var DEFAULT_ROW_HEIGHT = 32;
  var OVERSCAN = 4;

  function defaultKey(row, index) {
    if (row && typeof row === "object") {
      var value = M.pick(row, ["id", "key", "address", "name"], null);
      if (value !== null && value !== undefined && value !== "") return String(value);
    }
    return "row-" + index;
  }

  function captureFocus(root) {
    var active = document.activeElement;
    if (!active || !root || !root.contains(active)) return null;
    var rowNode = typeof active.closest === "function" ? active.closest("[data-row-id]") : null;
    if (!rowNode) return null;
    var control = active.getAttribute("data-focus-key");
    if (!control && active !== rowNode) control = active.tagName.toLowerCase();
    return {
      rowId: rowNode.getAttribute("data-row-id"),
      control: control || ""
    };
  }

  function virtualList(container, options) {
    if (!container) return null;
    var priorFocus = captureFocus(container);
    if (typeof container._migCleanup === "function") container._migCleanup();
    else if (container._migPaint) container.removeEventListener("scroll", container._migPaint);
    container._migPaint = null;
    container.innerHTML = "";

    var rows = options.rows || [];
    if (!rows.length) {
      container.appendChild(M.el("div", "gb-mig-empty", M.t(options.emptyKey, options.emptyText)));
      return null;
    }

    var renderRow = options.renderRow;
    var estimatedHeight = typeof options.rowHeight === "number"
      ? options.rowHeight
      : (options.estimateRowHeight || DEFAULT_ROW_HEIGHT);
    var measured = options.measureRows === true;
    var rowKey = typeof options.rowKey === "function" ? options.rowKey : defaultKey;
    var keys = rows.map(function (row, index) {
      return String(rowKey(row, index));
    });
    var heights = Object.create(null);
    var offsets = [0];
    var totalHeight = 0;

    var spacer = M.el("div", "gb-mig-vspacer");
    var win = M.el("div", "gb-mig-vwin");
    spacer.appendChild(win);
    container.appendChild(spacer);

    function heightAt(index) {
      if (!measured) return estimatedHeight;
      var cached = heights[keys[index]];
      return typeof cached === "number" && cached > 0 ? cached : estimatedHeight;
    }

    function recomputeOffsets() {
      offsets = [0];
      for (var i = 0; i < rows.length; i += 1) {
        offsets.push(offsets[i] + heightAt(i));
      }
      totalHeight = offsets[offsets.length - 1];
      spacer.style.height = totalHeight + "px";
    }

    function indexAt(scroll) {
      var low = 0;
      var high = rows.length;
      while (low < high) {
        var mid = Math.floor((low + high) / 2);
        if (offsets[mid + 1] <= scroll) low = mid + 1;
        else high = mid;
      }
      return Math.min(low, rows.length - 1);
    }

    function restoreFocus(state) {
      if (!state || !state.rowId) return;
      var candidates = win.querySelectorAll("[data-row-id]");
      var rowNode = null;
      for (var i = 0; i < candidates.length; i += 1) {
        if (candidates[i].getAttribute("data-row-id") === state.rowId) {
          rowNode = candidates[i];
          break;
        }
      }
      if (!rowNode) return;
      var target = rowNode;
      if (state.control) {
        var controls = rowNode.querySelectorAll("[data-focus-key]");
        for (var j = 0; j < controls.length; j += 1) {
          if (controls[j].getAttribute("data-focus-key") === state.control) {
            target = controls[j];
            break;
          }
        }
      }
      if (typeof target.focus === "function") target.focus({ preventScroll: true });
    }

    function measureRows(start, count) {
      var children = win.children;
      var changed = false;
      for (var i = 0; i < children.length && i < count; i += 1) {
        var node = children[i];
        var rect = typeof node.getBoundingClientRect === "function"
          ? node.getBoundingClientRect()
          : null;
        var height = rect ? Math.ceil(rect.height) : 0;
        if (height > 0) {
          var key = keys[start + i];
          if (heights[key] !== height) {
            heights[key] = height;
            changed = true;
          }
        }
      }
      if (changed) recomputeOffsets();
    }

    function paint() {
      var focus = captureFocus(win);
      var viewport = container.clientHeight || 380;
      var scrollTop = Math.max(0, container.scrollTop || 0);
      var first = indexAt(scrollTop);
      var last = indexAt(scrollTop + viewport);
      var start = Math.max(0, first - OVERSCAN);
      var end = Math.min(rows.length, Math.max(last + 1, first + 1) + OVERSCAN);
      var fragment = document.createDocumentFragment();
      for (var index = start; index < end; index += 1) {
        var rowNode = renderRow(rows[index], index);
        if (rowNode && typeof rowNode.getAttribute === "function" && !rowNode.getAttribute("data-row-id")) {
          rowNode.setAttribute("data-row-id", keys[index]);
        }
        fragment.appendChild(rowNode);
      }
      win.textContent = "";
      win.appendChild(fragment);
      if (measured) measureRows(start, end - start);
      win.style.transform = "translateY(" + offsets[start] + "px)";
      restoreFocus(focus);
    }

    var lastWidth = container.clientWidth;
    function handleResize() {
      var width = container.clientWidth;
      if (width !== lastWidth) {
        lastWidth = width;
        if (measured) heights = Object.create(null);
      }
      recomputeOffsets();
      paint();
    }

    var observer = null;
    if (typeof ResizeObserver === "function") {
      observer = new ResizeObserver(function () { handleResize(); });
      observer.observe(container);
    }
    window.addEventListener("resize", handleResize);

    function cleanup() {
      container.removeEventListener("scroll", paint);
      window.removeEventListener("resize", handleResize);
      if (observer) observer.disconnect();
      if (container._migCleanup === cleanup) container._migCleanup = null;
      if (container._migPaint === paint) container._migPaint = null;
    }

    container._migPaint = paint;
    container._migCleanup = cleanup;
    container.addEventListener("scroll", paint, { passive: true });
    recomputeOffsets();
    paint();
    if (priorFocus) restoreFocus(priorFocus);
    return paint;
  }

  M.virtualList = virtualList;
})(window.GBMigration = window.GBMigration || {});
