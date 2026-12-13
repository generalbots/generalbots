"use strict";

/*
 * Sticky Notes arrangement (#3543).
 * Dragging snaps a note to the board grid, to the board edges and to another
 * note's edges or centre. A snap guide is drawn while the note is aligned.
 */
(function () {
  if (!window.GBNotes) return;

  var GRID = 20;
  var THRESHOLD = 6;

  function t(key, fallback) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
  }

  function clamp(value) {
    return Math.max(0, value);
  }

  function closest(start, size, targets) {
    var best = { delta: null, at: null, value: start };
    function consider(position, line) {
      var delta = line - position;
      if (Math.abs(delta) > THRESHOLD) return;
      if (best.delta === null || Math.abs(delta) < Math.abs(best.delta)) {
        best = { delta: delta, at: line, value: start + delta };
      }
    }
    consider(start, Math.round(start / GRID) * GRID);
    (targets || []).forEach(function (target) {
      consider(start, target.start);
      consider(start + size / 2, target.start + target.size / 2);
      consider(start + size, target.start + target.size);
    });
    return best;
  }

  function snapFor(x, y, width, height, targets, board) {
    var horizontal = (targets || []).map(function (box) {
      return { start: box.x, size: box.w };
    });
    var vertical = (targets || []).map(function (box) {
      return { start: box.y, size: box.h };
    });
    if (board) {
      horizontal.push({ start: 0, size: board.width || 0 });
      vertical.push({ start: 0, size: board.height || 0 });
    }
    var snappedX = closest(x, width, horizontal);
    var snappedY = closest(y, height, vertical);
    return {
      x: clamp(snappedX.value),
      y: clamp(snappedY.value),
      guideX: snappedX.delta === null ? null : snappedX.at,
      guideY: snappedY.delta === null ? null : snappedY.at,
    };
  }

  function targetBoxes(board, dragged) {
    var origin = board.getBoundingClientRect();
    var boxes = [];
    Array.from(board.querySelectorAll(".note-card")).forEach(function (card) {
      if (card === dragged) return;
      var rect = card.getBoundingClientRect();
      if (!rect || !rect.width || !rect.height) return;
      boxes.push({
        x: rect.left - origin.left + (board.scrollLeft || 0),
        y: rect.top - origin.top + (board.scrollTop || 0),
        w: rect.width,
        h: rect.height,
      });
    });
    return boxes;
  }

  function makeGuide(board, axis) {
    if (typeof document.createElement !== "function" || typeof board.appendChild !== "function") return null;
    var node = document.createElement("div");
    node.className = "notes-snap-guide notes-snap-guide-" + axis;
    node.setAttribute("aria-hidden", "true");
    board.appendChild(node);
    return node;
  }

  function placeGuide(node, axis, at) {
    if (!node || !node.style) return;
    if (axis === "v") node.style.left = at + "px";
    else node.style.top = at + "px";
    node.hidden = at === null;
  }

  function removeGuide(node) {
    if (node && node.parentNode && typeof node.parentNode.removeChild === "function") {
      node.parentNode.removeChild(node);
    }
  }

  function attach(board) {
    if (!board || typeof board.querySelectorAll !== "function") return;
    Array.from(board.querySelectorAll(".note-card")).forEach(function (card) {
      if (card.querySelector("textarea[readonly]")) return;
      card.addEventListener("pointerdown", function (event) {
        startDrag(board, card, event);
      });
    });
  }

  function startDrag(board, card, event) {
    var target = event.target;
    if (target && typeof target.closest === "function" &&
        (target.closest("textarea") || target.closest("button"))) return;
    if (event.preventDefault) event.preventDefault();
    var key = card.getAttribute("data-key");
    var rect = card.getBoundingClientRect();
    var origin = board.getBoundingClientRect();
    var width = rect.width || 220;
    var height = rect.height || 120;
    var originX = clamp(rect.left - origin.left + (board.scrollLeft || 0));
    var originY = clamp(rect.top - origin.top + (board.scrollTop || 0));
    var startX = event.clientX;
    var startY = event.clientY;
    var lastX = originX;
    var lastY = originY;
    var guideV = makeGuide(board, "v");
    var guideH = makeGuide(board, "h");

    board.style.position = "relative";
    board.style.minHeight = "600px";
    card.style.position = "absolute";
    card.style.left = originX + "px";
    card.style.top = originY + "px";
    card.style.width = width + "px";
    card.style.zIndex = "var(--z-dropdown)";
    card.style.cursor = "grabbing";
    try { card.setPointerCapture(event.pointerId); } catch (err) {
      window.gbLogError ? gbLogError(err, "notes-arrange") : console.error("notes-arrange", err);
    }

    function onMove(moveEvent) {
      var rawX = clamp(originX + (moveEvent.clientX - startX));
      var rawY = clamp(originY + (moveEvent.clientY - startY));
      var box = board.getBoundingClientRect();
      var result = snapFor(rawX, rawY, width, height, targetBoxes(board, card), {
        width: box.width,
        height: box.height,
      });
      lastX = result.x;
      lastY = result.y;
      card.style.left = lastX + "px";
      card.style.top = lastY + "px";
      placeGuide(guideV, "v", result.guideX);
      placeGuide(guideH, "h", result.guideY);
    }

    function cleanup() {
      card.removeEventListener("pointermove", onMove);
      card.removeEventListener("pointerup", onUp);
      card.removeEventListener("pointercancel", onUp);
      removeGuide(guideV);
      removeGuide(guideH);
      card.style.cursor = "grab";
    }

    function onUp() {
      cleanup();
      if (Math.abs(lastX - originX) < 1 && Math.abs(lastY - originY) < 1) return;
      if (!window.GBNotes.move(key, lastX, lastY)) return;
      window.GBNotes.recordUndo({
        kind: "move",
        key: String(key),
        before: { x: originX, y: originY },
        after: { x: lastX, y: lastY },
      });
    }

    card.addEventListener("pointermove", onMove);
    card.addEventListener("pointerup", onUp);
    card.addEventListener("pointercancel", onUp);
  }

  window.GBNotesArrange = {
    attach: attach,
    snapFor: snapFor,
    grid: GRID,
    threshold: THRESHOLD,
    label: function () { return t("notes-arrange", "Arrange"); },
  };

  var initial = document.getElementById("notesBoard");
  if (initial) attach(initial);
})();
