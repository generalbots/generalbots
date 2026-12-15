"use strict";

/*
 * Mail row focus and swipe (#3481, #3821).
 *
 * A left swipe on a conversation arms Archive while the finger is moving and
 * runs the same command on release, so touch has a shortcut without a hidden
 * menu. Rows are delegated from the list container: a swap of #mail-list
 * needs no rebinding and cannot leave a stale handler on a removed node.
 *
 * One gesture belongs to one owning list and one pointer. Anything that could
 * turn the gesture into something else — a second finger, a vertical scroll,
 * the horizontal direction reversing past the threshold, pointercancel or the
 * list being replaced — cancels it and clears the reveal. An action is only
 * dispatched once, from a completed swipe whose final coordinates still pass
 * the threshold and whose row is still the one that was armed.
 *
 * The conversation is captured when the finger goes down. A swap that removes
 * the row, moves it out of #mail-list or rewrites it in place for another
 * thread cancels the gesture, so the release can never archive whichever
 * conversation happens to occupy that position afterwards.
 */
(function (window, document) {
  if (window.GBMailSwipe) return;

  var THRESHOLD = 60;
  var VERTICAL_LIMIT = 40;
  var gesture = null;
  var pointers = {};
  var suppressed = false;

  function triage() {
    return window.GBMailTriage || null;
  }

  function rows() {
    return Array.prototype.slice.call(document.querySelectorAll("#mail-list .mail-item"));
  }

  function currentList() {
    return document.getElementById("mail-list");
  }

  function rowId(row) {
    if (!row || !row.getAttribute) return "";
    return row.getAttribute("data-thread-id") || row.getAttribute("data-message-id") || "";
  }

  function pointerCount() {
    return Object.keys(pointers).length;
  }

  function clearReveal(target) {
    if (target && target.row && target.row.classList) {
      target.row.classList.remove("mail-swipe-armed");
    }
  }

  function cancel(target) {
    if (!target) return;
    target.cancelled = true;
    target.armed = false;
    clearReveal(target);
  }

  function reset() {
    if (gesture) clearReveal(gesture);
    gesture = null;
  }

  function release(pointerId) {
    delete pointers[pointerId];
    if (!pointerCount()) suppressed = false;
  }

  function alive(target) {
    if (!target || !target.row || target.cancelled) return false;
    if (target.list !== currentList()) return false;
    var row = target.row;
    if (!row.parentNode || row.isConnected === false) return false;
    var insideList = target.list.contains
      ? target.list.contains(row)
      : row.parentNode === target.list;
    if (!insideList) return false;
    // A morph/re-render may keep the same node but point it at another
    // conversation. The gesture belongs to the id captured on pointerdown.
    return rowId(row) === target.threadId;
  }

  function onControl(target) {
    if (!target || !target.closest) return false;
    return !!target.closest(
      ".mail-item-checkbox, button, a, input, select, textarea, [role='button'], [contenteditable='true']"
    );
  }

  function onPointerDown(event) {
    if (event.pointerType === "mouse") return;
    var id = event.pointerId;
    if (id == null) return;
    if (pointers[id]) return;
    pointers[id] = true;

    // A second finger never confirms the first finger's gesture. Keep the
    // gesture suppressed until every finger has lifted.
    if (pointerCount() > 1) {
      suppressed = true;
      cancel(gesture);
      return;
    }
    if (suppressed) return;
    if (gesture) {
      cancel(gesture);
      reset();
      return;
    }
    if (onControl(event.target)) return;

    var row = event.target && event.target.closest ? event.target.closest(".mail-item") : null;
    if (!row) return;
    var list = event.currentTarget || currentList();
    if (!list) return;

    gesture = {
      id: id,
      x: event.clientX,
      y: event.clientY,
      row: row,
      list: list,
      threadId: rowId(row),
      armed: false,
      cancelled: false,
    };
    if (typeof row.setPointerCapture === "function") {
      try {
        row.setPointerCapture(id);
      } catch (error) {
        // Some pointers cannot be captured; the list listeners still see them.
      }
    }
  }

  function onPointerMove(event) {
    if (!gesture || event.pointerId !== gesture.id || gesture.cancelled) return;
    if (!alive(gesture)) {
      cancel(gesture);
      return;
    }

    var dx = event.clientX - gesture.x;
    var dy = Math.abs(event.clientY - gesture.y);

    // Vertical travel means the user is scrolling, not swiping.
    if (dy > VERTICAL_LIMIT) {
      cancel(gesture);
      return;
    }

    // Back past the threshold after arming is a direction reversal: never
    // re-arm or dispatch later in the same gesture.
    if (dx >= -THRESHOLD) {
      if (gesture.armed) cancel(gesture);
      else clearReveal(gesture);
      return;
    }

    if (-dx <= 1.5 * dy) {
      cancel(gesture);
      return;
    }

    gesture.armed = true;
    gesture.row.classList.add("mail-swipe-armed");
  }

  function onPointerUp(event) {
    var id = event.pointerId;
    var target = gesture;
    if (!target || id !== target.id) {
      release(id);
      return;
    }

    // If another finger is still down, the gesture is no longer single-pointer.
    if (pointerCount() > 1) {
      cancel(target);
      reset();
      release(id);
      return;
    }

    var dx = event.clientX - target.x;
    var dy = Math.abs(event.clientY - target.y);
    var releaseRow = event.target && event.target.closest
      ? event.target.closest(".mail-item")
      : target.row;
    var completed =
      alive(target) &&
      target.armed &&
      target.row.classList.contains("mail-swipe-armed") &&
      dx <= -THRESHOLD &&
      dy <= VERTICAL_LIMIT &&
      -dx > 1.5 * dy &&
      (!releaseRow || releaseRow === target.row);

    var api = triage();
    var row = target.row;
    var scope = completed && api ? api.scopeOf(row) : null;
    // Dispatch the conversation captured on pointerdown, never a re-read of
    // the row attributes: a row can be rewritten for another thread mid-gesture.
    var threadId = completed && api ? target.threadId : "";

    // Reset before dispatch so a second pointerup can never repeat the action.
    reset();
    release(id);

    if (completed && api && threadId) {
      api.archiveIds([threadId], scope);
    }
  }

  function onPointerCancel(event) {
    if (gesture && (event.pointerId == null || event.pointerId === gesture.id)) {
      cancel(gesture);
      reset();
    }
    release(event.pointerId);
  }

  function onLostCapture(event) {
    if (gesture && event.pointerId === gesture.id) {
      cancel(gesture);
      reset();
    }
    // Lost capture means this list will not see that pointer's up event, so
    // drop it here; a stale id would make every later gesture look multitouch.
    release(event.pointerId);
  }

  function bindRows() {
    var api = triage();
    if (!api) return;
    rows().forEach(function (row) {
      row.dataset.mailTriageBound = "1";
      if (row.dataset.mailFocusBound) return;
      row.dataset.mailFocusBound = "1";
      row.addEventListener("focus", function () {
        rows().forEach(function (other) {
          if (other !== row) other.classList.remove("mail-focused");
        });
        row.classList.add("mail-focused");
      });
    });
  }

  function bind() {
    var list = document.getElementById("mail-list");
    if (!list || list.dataset.mailSwipeBound) return;
    list.dataset.mailSwipeBound = "1";
    list.addEventListener("pointerdown", onPointerDown);
    list.addEventListener("pointermove", onPointerMove);
    list.addEventListener("pointerup", onPointerUp);
    list.addEventListener("pointercancel", onPointerCancel);
    list.addEventListener("lostpointercapture", onLostCapture);
  }

  function swapTouchesList(target) {
    var list = currentList();
    if (!list) return true;
    if (!target) return false;
    if (target === list || target.id === "mail-list") return true;
    if (target.contains && target.contains(list)) return true;
    if (list.contains && list.contains(target)) return true;
    return false;
  }

  document.addEventListener("htmx:afterSwap", function (event) {
    var target = event.detail && event.detail.target;
    // A swap inside or above #mail-list can remove or rewrite the armed row,
    // and a swap of a parent replaces the list node the gesture belonged to.
    // Either way the gesture and its pointer bookkeeping are stale.
    if (!swapTouchesList(target) && (!gesture || alive(gesture))) return;
    reset();
    pointers = {};
    suppressed = false;
    bind();
    bindRows();
  });
  document.addEventListener("DOMContentLoaded", function () {
    bind();
    bindRows();
    var api = triage();
    if (api) api.state.onRowsBound = bindRows;
  });
  if (document.readyState !== "loading") {
    bind();
    bindRows();
  }

  window.GBMailSwipe = { bind: bind, bindRows: bindRows };
})(window, document);
