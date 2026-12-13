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
  var PAD = 16;
  var GAP = 12;
  var CARD_W = 220;
  var CARD_H = 140;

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

  function arrange() {
    if (window.GBNotesView) window.GBNotesView.setList(false);
    var board = document.getElementById("notesBoard");
    if (!board) return false;
    var rect = board.getBoundingClientRect();
    var width = board.clientWidth || rect.width || 0;
    if (!width) return false;
    var origin = board.getBoundingClientRect();
    var cards = {};
    Array.from(board.querySelectorAll(".note-card")).forEach(function (card) {
      cards[card.getAttribute("data-key")] = card;
    });
    var items = window.GBNotes.list().filter(function (note) {
      return !window.GBNotes.canEdit || window.GBNotes.canEdit(note);
    });
    if (!items.length) return false;
    var before = items.map(function (note) {
      var key = window.GBNotes.keyOf(note);
      var card = cards[key];
      var box = card ? card.getBoundingClientRect() : null;
      return {
        key: key,
        x: typeof note.x === "number" ? note.x : (box ? clamp(box.left - origin.left + (board.scrollLeft || 0)) : PAD),
        y: typeof note.y === "number" ? note.y : (box ? clamp(box.top - origin.top + (board.scrollTop || 0)) : PAD),
      };
    });
    var columns = Math.max(1, Math.floor((width - PAD * 2 + GAP) / (CARD_W + GAP)));
    var after = [];
    items.forEach(function (note, index) {
      var key = window.GBNotes.keyOf(note);
      var x = PAD + (index % columns) * (CARD_W + GAP);
      var y = PAD + Math.floor(index / columns) * (CARD_H + GAP);
      if (window.GBNotes.move(key, x, y)) after.push({ key: key, x: x, y: y });
    });
    if (!after.length) return false;
    window.GBNotes.recordUndo({ kind: "layout", before: before, after: after });
    window.GBNotes.render();
    return true;
  }

  function bindArrange() {
    var button = document.getElementById("notesArrange");
    if (button) button.addEventListener("click", arrange);
  }

  function attach(board) {
    if (!board || typeof board.querySelectorAll !== "function") return;
    if (window.GBNotesView && window.GBNotesView.isList()) return;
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

  // ---- compact arrangement, list view, hide/recover and keyboard moves ----
  function arrange(board) {
    var notes = window.GBNotes.list ? window.GBNotes.list() : [];
    var cols = 3;
    var cellW = 240;
    var cellH = 168;
    notes.forEach(function (note, index) {
      var key = window.GBNotes.keyOf ? window.GBNotes.keyOf(note) : note.id;
      var x = (index % cols) * cellW + 8;
      var y = Math.floor(index / cols) * cellH + 8;
      window.GBNotes.move(key, x, y);
    });
  }

  function bindControls(board) {
    if (!board || board.dataset.notesControls === "1") return;
    board.dataset.notesControls = "1";
    var arrangeBtn = document.getElementById("notesArrange");
    if (arrangeBtn) arrangeBtn.addEventListener("click", function () { arrange(board); });
    var listBtn = document.getElementById("notesListView");
    if (listBtn) {
      listBtn.addEventListener("click", function () {
        var on = !board.classList.contains("is-list-view");
        board.classList.toggle("is-list-view", on);
        listBtn.setAttribute("aria-pressed", on ? "true" : "false");
      });
    }
    var hideBtn = document.getElementById("notesHideBoard");
    var hiddenNote = document.getElementById("notesHiddenNote");
    function paintHidden(hidden) {
      board.hidden = hidden;
      if (hideBtn) hideBtn.textContent = hidden
        ? t("notes-show-board", "Show board")
        : t("notes-hide-board", "Hide board");
      if (hiddenNote) {
        hiddenNote.hidden = !hidden;
        hiddenNote.textContent = hidden
          ? t("notes-board-hidden", "The board is hidden. Your notes are still saved.")
          : "";
      }
    }
    var hidden = false;
    try { hidden = window.localStorage.getItem("gb-sticky-notes-hidden") === "1"; } catch (_) { hidden = false; }
    paintHidden(hidden);
    if (hideBtn) hideBtn.addEventListener("click", function () {
      paintHidden(!board.hidden);
      try { window.localStorage.setItem("gb-sticky-notes-hidden", board.hidden ? "1" : "0"); } catch (_) { /* storage disabled */ }
    });
    board.addEventListener("keydown", function (event) {
      if (!event.altKey) return;
      var textarea = event.target.closest ? event.target.closest("textarea[data-key]") : null;
      if (!textarea) return;
      var card = textarea.closest(".note-card");
      var key = card ? card.getAttribute("data-key") : "";
      if (!card || !key) return;
      var note = (window.GBNotes.list ? window.GBNotes.list() : []).filter(function (item) {
        return String(window.GBNotes.keyOf ? window.GBNotes.keyOf(item) : item.id) === String(key);
      })[0];
      if (!note) return;
      var step = event.shiftKey ? 1 : 20;
      var x = Number(note.x) || 0;
      var y = Number(note.y) || 0;
      if (event.key === "ArrowLeft") x -= step;
      else if (event.key === "ArrowRight") x += step;
      else if (event.key === "ArrowUp") y -= step;
      else if (event.key === "ArrowDown") y += step;
      else return;
      event.preventDefault();
      window.GBNotes.move(key, Math.max(0, x), Math.max(0, y));
    });
    board.addEventListener("focusin", function (event) {
      var card = event.target.closest ? event.target.closest(".note-card") : null;
      if (card) card.style.zIndex = "var(--z-dropdown)";
    });
    board.addEventListener("focusout", function (event) {
      var card = event.target.closest ? event.target.closest(".note-card") : null;
      if (card) card.style.zIndex = "";
    });
  }

  bindControls(initial);
  if (window.MutationObserver) {
    var observer = new MutationObserver(function () { bindControls(document.getElementById("notesBoard")); });
    var host = document.getElementById("gb-notes");
    if (host) observer.observe(host, { childList: true });
  }
})();
